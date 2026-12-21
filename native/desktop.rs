#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
use climit::*;
use serde_json::{json, Value as V};
use std::{path::PathBuf, sync::Mutex};
use tauri::{
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_notification::NotificationExt;
const SMOKE_SAMPLE: i32 = 32;
fn cli() -> PathBuf {
    std::env::current_exe()
        .unwrap()
        .with_file_name(if cfg!(windows) {
            "climit.exe"
        } else {
            "climit"
        })
}
#[path = "desktop/tray.rs"]
mod indicator;
#[path = "desktop/source.rs"]
mod source;
#[cfg(target_os = "macos")]
#[path = "desktop/tooltip.rs"]
mod tooltip;
#[path = "desktop/updates.rs"]
mod updates;
use bridge::Request;
type Point = tauri::PhysicalPosition<f64>;

#[derive(Clone, Copy)]
struct Anchor {
    point: Point,
    // macOS tray events use the status item's backing scale, which can differ
    // from the panel's scale before a move. Windows uses physical units.
    scale: f64,
}
impl Anchor {
    fn new(tray: &tauri::tray::TrayIcon, point: Point) -> Self {
        #[cfg(target_os = "macos")]
        let scale = tray
            .with_inner_tray_icon(|inner| {
                let button = inner
                    .ns_status_item()?
                    .button(objc2::MainThreadMarker::new()?)?;
                Some(button.window()?.backingScaleFactor())
            })
            .ok()
            .flatten()
            .unwrap_or(1.);
        #[cfg(not(target_os = "macos"))]
        let scale = {
            let _ = tray;
            1.
        };
        Self { point, scale }
    }
    fn lookup(self) -> (f64, f64) {
        (self.point.x / self.scale, self.point.y / self.scale)
    }
}
#[test]
fn tray_coordinates_use_the_clicked_screen_scale() {
    for scale in [1., 2.] {
        let a = Anchor {
            point: Point::new(-920. * scale, 12. * scale),
            scale,
        };
        assert_eq!(a.lookup(), (-920., 12.));
    }
}

#[derive(Default)]
struct Cache {
    data: Mutex<V>,
    changed: std::sync::Condvar,
    actions: Mutex<()>,
    picking: std::sync::atomic::AtomicBool,
    mode: Mutex<String>,
    refresh: [Mutex<()>; PRODUCTS.len()],
    drawing: Mutex<()>,
    anchor: Mutex<Option<Anchor>>,
    blurred: Mutex<Option<std::time::Instant>>,
    dropped: Mutex<Option<String>>,
}
fn draw(app: &AppHandle) {
    let cache = app.state::<Cache>();
    let _guard = cache.drawing.lock().unwrap();
    let v = overview(&cache.data.lock().unwrap());
    let Some(tray) = app.tray_by_id("limits") else {
        return;
    };
    let mode = app.state::<Cache>().mode.lock().unwrap().clone();
    indicator::apply(&tray, indicator::reading(&v, &mode));
}
fn update(app: &AppHandle, force: bool) {
    std::thread::scope(|scope| {
        for name in PRODUCTS {
            scope.spawn(move || update_client(app, name, force));
        }
    });
}
fn update_client(app: &AppHandle, name: &str, force: bool) {
    let state = app.state::<Cache>();
    let index = PRODUCTS.iter().position(|k| *k == name).unwrap();
    let _guard = state.refresh[index].lock().unwrap();
    let selected = source::selected(&state);
    let res = source::request(
        selected.as_deref(),
        Request::Snapshot {
            name: name.into(),
            force,
        },
    );
    let s = res.unwrap_or_else(
        |e| json!({"error":e.to_string(),"state":"unknown","bridge_error":selected.is_some()}),
    );
    // Native tray calls can wait on the main thread. Release the data mutex
    // before contacting it so the webview can always read the latest values.
    let (previous, current) = {
        let mut data = state.data.lock().unwrap();
        if data["wsl"].as_str() != selected.as_deref() {
            return;
        }
        let previous = std::mem::replace(&mut data[name], s);
        state.changed.notify_one();
        (previous, compact(&data[name]))
    };
    let s = &current;
    if s["notify"] == true {
        if let Some(groups) = s["groups"].as_array() {
            for g in groups {
                let old = previous["groups"]
                    .as_array()
                    .and_then(|a| a.iter().find(|old| old["id"] == g["id"]))
                    .unwrap_or(&V::Null);
                notify(app, g["name"].as_str().unwrap_or(name), g, old);
            }
        } else {
            notify(app, name, s, &previous);
        }
    }
    draw(app);
}
// One timer for all pools. A refresh or settings change replaces the deadline.
fn watch_limits(app: AppHandle) {
    let cache = app.state::<Cache>();
    let mut data = cache.data.lock().unwrap();
    loop {
        let deadline = PRODUCTS
            .iter()
            .flat_map(|name| {
                let s = &data[*name];
                std::iter::once(s).chain(s["groups"].as_array().into_iter().flatten())
            })
            .filter_map(|s| s["valid_until"].as_i64().filter(|end| *end > 0))
            .min();
        let Some(end) = deadline else {
            data = cache.changed.wait(data).unwrap();
            continue;
        };
        let time = chrono::Utc::now().timestamp_millis();
        let delay = end.saturating_mul(1000).saturating_sub(time);
        if delay > 0 {
            data = cache
                .changed
                .wait_timeout(
                    data,
                    std::time::Duration::from_millis(delay.min(30000) as u64),
                )
                .unwrap()
                .0;
            continue;
        }
        for name in PRODUCTS {
            if let Some(s) = data.get_mut(name) {
                recheck_snapshot(s, time / 1000);
            }
        }
        drop(data);
        draw(&app);
        if let Some(view) = app.get_webview_window("main") {
            let _ = view.eval("window.climitRefresh?.()");
        }
        data = cache.data.lock().unwrap();
    }
}
fn notify(app: &AppHandle, name: &str, s: &V, old: &V) {
    let Some(label) = indicator::notification(s, old) else {
        return;
    };
    let _ = app
        .notification()
        .builder()
        .title(format!("Climit · {name}"))
        .body(label)
        .show();
}
fn compact(v: &V) -> V {
    let Some(obj) = v.as_object() else {
        return V::Null;
    };
    V::Object(
        obj.iter()
            .filter(|(k, _)| *k != "history")
            .map(|(k, x)| {
                if k == "groups" {
                    (
                        k.clone(),
                        V::Array(x.as_array().into_iter().flatten().map(compact).collect()),
                    )
                } else {
                    (k.clone(), x.clone())
                }
            })
            .collect(),
    )
}
fn overview(data: &V) -> V {
    let mut out = json!({"wsl":data["wsl"]});
    for name in PRODUCTS {
        if !data[name].is_null() {
            out[name] = compact(&data[name]);
        }
    }
    out
}
#[tauri::command]
fn snapshot(app: AppHandle, history: bool) -> V {
    let state = app.state::<Cache>();
    let mut v = {
        let data = state.data.lock().unwrap();
        if history {
            data.clone()
        } else {
            overview(&data)
        }
    };
    if v.is_null() {
        v = json!({})
    }
    v["autostart"] = json!(app.autolaunch().is_enabled().ok());
    v["channel"] = json!(updates::channel());
    v["windows"] = json!(cfg!(windows));
    v["dropped"] = json!(state.dropped.lock().unwrap().take());
    v["version"] = json!(VERSION);
    if std::env::args().any(|a| a == "--smoke-test") {
        v["smoke"] = json!(true);
        v["expected_channel"] =
            json!(std::env::args()
                .find_map(|s| s.strip_prefix("--expect-channel=").map(str::to_owned)));
        v["fixture"] = json!(std::env::var("CLIMIT_SMOKE_FOLDER").ok());
        v["expect_source_error"] = json!(std::env::args().any(|a| a == "--expect-source-error"));
        v["expect_hook_error"] = json!(std::env::args().any(|a| a == "--expect-hook-error"));
    }
    v
}
#[tauri::command]
async fn action(
    app: AppHandle,
    wsl: Option<String>,
    name: String,
    key: String,
    value: V,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<()> {
        match key.as_str() {
            "smoke_error" if std::env::args().any(|a| a == "--smoke-test") => {
                eprintln!("Webview check failed: {value}");
                app.exit(31);
            }
            "smoke"
                if std::env::args().any(|a| a == "--smoke-test")
                    && value.as_f64() == Some(f64::from(SMOKE_SAMPLE)) =>
            {
                // Windows GUI binaries can have no stdout. Echo the sample via exit status.
                app.exit(SMOKE_SAMPLE);
            }
            "hide" => app.get_webview_window("main").unwrap().hide()?,
            "quit" => app.exit(0),
            "mode" => {
                let cache = app.state::<Cache>();
                *cache.mode.lock().unwrap() = value.as_str().unwrap_or("max").into();
                draw(&app);
            }
            "autostart" => {
                if value == true {
                    location::require_permanent(&std::env::current_exe()?)?;
                    app.autolaunch().enable()?
                } else {
                    app.autolaunch().disable()?
                }
            }
            _ => {
                let state = app.state::<Cache>();
                let _action = state.actions.lock().unwrap();
                anyhow::ensure!(
                    source::selected(&state) == wsl,
                    "Source changed. Try again."
                );
                if key == "source" {
                    return source::switch(&app, &value);
                }
                anyhow::ensure!(PRODUCTS.contains(&name.as_str()), "Unknown provider");
                if !matches!(key.as_str(), "retry" | "refresh") {
                    source::request(
                        wsl.as_deref(),
                        Request::Change {
                            name: name.clone(),
                            key: key.clone(),
                            value,
                        },
                    )?;
                }
                if key == "refresh" {
                    update(&app, true)
                } else {
                    update_client(&app, &name, key == "retry")
                }
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn handoff_prompt(
    app: AppHandle,
    wsl: Option<String>,
    action: handoff::prompt::Action,
) -> Result<V, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Cache>();
        let _action = state.actions.lock().unwrap();
        if source::selected(&state) != wsl {
            return Err("Source changed. Reopen Handoff.".into());
        }
        source::request(wsl.as_deref(), Request::Prompt { action }).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn choose_prompt(window: tauri::WebviewWindow) -> Option<PathBuf> {
    #[cfg(any(windows, target_os = "macos"))]
    {
        use std::sync::atomic::Ordering;
        let state = window.state::<Cache>();
        if source::selected(&state).is_some() || state.picking.swap(true, Ordering::Relaxed) {
            return None;
        }
        let path = rfd::FileDialog::new()
            .set_parent(&window)
            .add_filter("Markdown", &["md", "markdown"])
            .pick_file();
        state.picking.store(false, Ordering::Relaxed);
        let _ = window.set_focus();
        path
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = window;
        None
    }
}

#[tauri::command]
async fn records(
    app: AppHandle,
    wsl: Option<String>,
    folder: Option<String>,
    id: Option<String>,
) -> Result<V, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if source::selected(&app.state::<Cache>()) != wsl {
            return Err("Source changed".into());
        }
        source::request(wsl.as_deref(), Request::Records { folder, id }).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn reveal(
    app: AppHandle,
    wsl: Option<String>,
    folder: Option<String>,
    id: Option<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<()> {
        let cache = app.state::<Cache>();
        anyhow::ensure!(source::selected(&cache) == wsl, "Source changed");
        let dir = match (wsl.as_deref(), folder, id) {
            (None, Some(project), Some(id)) => handoff::record_dir(&project, &id)?,
            (None, None, None) => handoff::open_root()?,
            (Some(name), None, None) => {
                let root = source::request(Some(name), Request::HandoffRoot {})?;
                bridge::wsl::explorer_path(
                    name,
                    root.as_str()
                        .ok_or_else(|| anyhow::anyhow!("Missing Linux directory"))?,
                )?
            }
            _ => anyhow::bail!("Invalid handoff selection"),
        };
        anyhow::ensure!(source::selected(&cache) == wsl, "Source changed");
        #[cfg(target_os = "macos")]
        let mut cmd = std::process::Command::new("/usr/bin/open");
        #[cfg(windows)]
        let mut cmd = std::process::Command::new("explorer.exe");
        #[cfg(not(any(windows, target_os = "macos")))]
        let mut cmd = std::process::Command::new("xdg-open");
        let mut child = cmd.arg(dir).spawn()?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn fit(app: AppHandle, height: f64) {
    let w = app.get_webview_window("main").unwrap();
    let anchor = *app.state::<Cache>().anchor.lock().unwrap();
    let monitor = anchor
        .and_then(|a| {
            let (x, y) = a.lookup();
            w.monitor_from_point(x, y).ok().flatten()
        })
        .or_else(|| w.current_monitor().ok().flatten());
    let Some(m) = monitor else { return };
    let area = m.work_area();
    let (x, y) = (area.position.x, area.position.y);
    let scale = m.scale_factor();
    let width = ((340. * scale).round() as i32).min(area.size.width as i32);
    let height =
        ((height.max(120.) * scale).ceil() as i32).min((area.size.height as i32 - 10).max(1));
    if let Some(a) = anchor {
        let pt = a.point;
        let right = x + area.size.width as i32 - width;
        let margin = ((5. * scale) as i32).min((right - x) / 2);
        let left = (pt.x as i32 - width / 2).clamp(x + margin, right - margin);
        let top = if pt.y as i32 > y + area.size.height as i32 / 2 {
            y + area.size.height as i32 - height - 5
        } else {
            y + 5
        };
        #[cfg(target_os = "macos")]
        let _ = w.set_position(tauri::LogicalPosition::new(
            left as f64 / scale,
            top as f64 / scale,
        ));
        #[cfg(not(target_os = "macos"))]
        let _ = w.set_position(tauri::PhysicalPosition::new(left, top));
    }
    #[cfg(target_os = "macos")]
    let _ = w.set_size(tauri::LogicalSize::new(
        width as f64 / scale,
        height as f64 / scale,
    ));
    #[cfg(not(target_os = "macos"))]
    let _ = w.set_size(tauri::PhysicalSize::new(width as u32, height as u32));
}
fn show(app: &AppHandle, page: &str) {
    let w = app.get_webview_window("main").unwrap();
    let state = app.state::<Cache>();
    if state.anchor.lock().unwrap().is_none() {
        if let Some(rect) = app
            .tray_by_id("limits")
            .and_then(|tray| tray.rect().ok().flatten())
        {
            let scale = w.scale_factor().unwrap_or(1.);
            let mut center = rect.position.to_physical::<f64>(scale);
            let size = rect.size.to_physical::<f64>(scale);
            center.x += size.width / 2.;
            center.y += size.height / 2.;
            *state.anchor.lock().unwrap() = app
                .tray_by_id("limits")
                .map(|tray| Anchor::new(&tray, center));
        }
    }
    let _ = w.eval(format!("window.climitOpen?.({})", json!(page)));
    if let Ok(size) = w.inner_size() {
        fit(
            app.clone(),
            size.height as f64 / w.scale_factor().unwrap_or(1.),
        );
    }
    let _ = w.show();
    let _ = w.set_focus();
}
fn clicked(app: &AppHandle, position: Anchor) {
    let w = app.get_webview_window("main").unwrap();
    let cache = app.state::<Cache>();
    *cache.anchor.lock().unwrap() = Some(position);
    // A tray click may send focus lost just before the button-up event.
    let recent = cache
        .blurred
        .lock()
        .unwrap()
        .take()
        .is_some_and(|t| t.elapsed().as_millis() < 180);
    if w.is_visible().unwrap_or(false) || recent {
        let _ = w.hide();
    } else {
        show(app, "home")
    }
}
#[cfg(target_os = "macos")]
fn round_panel(app: &tauri::App) -> tauri::Result<()> {
    use objc2_app_kit::{NSColor, NSWindow};
    let panel = app.get_webview_window("main").unwrap();
    // SAFETY: Tauri owns this NSWindow throughout setup on the main thread.
    let window = unsafe { &*panel.ns_window()?.cast::<NSWindow>() };
    if let Some(view) = window.contentView() {
        view.setWantsLayer(true);
        if let Some(layer) = view.layer() {
            layer.setCornerRadius(20.);
            layer.setMasksToBounds(true);
            window.setOpaque(false);
            window.setBackgroundColor(Some(&NSColor::clearColor()));
            window.setHasShadow(true);
        }
    }
    Ok(())
}
fn main() {
    tauri::Builder::default()
        .manage(Cache::default())
        .manage(updates::Pending::default())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show(app, "home")
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg("--hidden")
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            snapshot,
            action,
            fit,
            records,
            handoff_prompt,
            choose_prompt,
            reveal,
            source::distributions,
            updates::check_update,
            updates::install_update
        ])
        .setup(|app| {
            source::restore(app.handle());
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            #[cfg(target_os = "macos")]
            round_panel(app)?;
            let menu = tauri::menu::MenuBuilder::new(app)
                .text("home", "Open Climit")
                .text("history", "History")
                .text("handoffs", "Handoffs")
                .separator()
                .text("pause", "Pause guard…")
                .text("settings", "Settings…")
                .separator()
                .text("quit", "Quit Climit")
                .build()?;
            let builder = TrayIconBuilder::with_id("limits")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "quit" => app.exit(0),
                    page @ ("home" | "history" | "settings" | "pause" | "handoffs") => {
                        show(app, page)
                    }
                    _ => (),
                })
                .icon_templated(indicator::icon(None, 0, false));
            #[cfg(not(target_os = "macos"))]
            let builder = builder.tooltip("Climit");
            builder
                .on_tray_icon_event(|tray, event| {
                    #[cfg(target_os = "macos")]
                    tooltip::handle(tray, &event);
                    if let TrayIconEvent::Click {
                        position,
                        button,
                        button_state,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        let position = Anchor::new(tray, position);
                        if button == MouseButton::Right {
                            *app.state::<Cache>().anchor.lock().unwrap() = Some(position);
                        } else if button == MouseButton::Left
                            && button_state == MouseButtonState::Up
                        {
                            clicked(app, position);
                        }
                    }
                })
                .build(app)?;
            if !std::env::args().any(|a| a == "--hidden") {
                show(app.handle(), "home")
            }
            let timer = app.handle().clone();
            std::thread::spawn(move || watch_limits(timer));
            for name in PRODUCTS {
                let handle = app.handle().clone();
                std::thread::spawn(move || loop {
                    update_client(&handle, name, false);
                    std::thread::sleep(std::time::Duration::from_secs(30))
                });
            }
            Ok(())
        })
        .on_window_event(|w, e| match e {
            tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. })
                if paths.len() == 1
                    && source::selected(&w.state::<Cache>()).is_none()
                    && paths[0].is_dir() =>
            {
                *w.state::<Cache>().dropped.lock().unwrap() = paths[0].to_str().map(String::from);
                if let Some(view) = w.get_webview_window("main") {
                    let _ = view.eval("window.climitDrop?.()");
                }
            }
            tauri::WindowEvent::Focused(false)
                if !w
                    .state::<Cache>()
                    .picking
                    .load(std::sync::atomic::Ordering::Relaxed) =>
            {
                if w.is_visible().unwrap_or(false) {
                    *w.state::<Cache>().blurred.lock().unwrap() = Some(std::time::Instant::now());
                }
                let _ = w.hide();
            }
            tauri::WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = w.hide();
            }
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("Climit failed to start")
}
