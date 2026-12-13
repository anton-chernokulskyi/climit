#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
use climit::*;
use serde_json::{json, Value as V};
use std::{path::PathBuf, sync::Mutex};
use tauri::{
    image::Image,
    tray::{MouseButtonState, TrayIconBuilder, TrayIconEvent},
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
fn ring(p: f64, level: usize) -> Image<'static> {
    let mut data = Vec::new();
    for y in 0..44 {
        for x in 0..44 {
            let (a, b) = (x as f64 - 21.5, y as f64 - 21.5);
            let active =
                a.atan2(-b).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU < p / 100.;
            let color = if active {
                [
                    [157, 162, 165],
                    [41, 181, 125],
                    [246, 160, 50],
                    [239, 82, 75],
                ][level]
            } else {
                [136, 146, 153]
            };
            data.extend(color);
            data.push(if (14.0..20.5).contains(&a.hypot(b)) {
                if active {
                    255
                } else {
                    150
                }
            } else {
                0
            });
        }
    }
    Image::new_owned(data, 44, 44)
}
#[derive(Default)]
struct Cache {
    data: Mutex<V>,
    mode: Mutex<String>,
    refresh: [Mutex<()>; PRODUCTS.len()],
    drawing: Mutex<()>,
}
fn draw(app: &AppHandle) {
    let cache = app.state::<Cache>();
    let _guard = cache.drawing.lock().unwrap();
    let v = overview(&cache.data.lock().unwrap());
    let Some(tray) = app.tray_by_id("limits") else {
        return;
    };
    let mode = app.state::<Cache>().mode.lock().unwrap().clone();
    let mut labels = vec![];
    let mut level = 0;
    let mut max: Option<f64> = None;
    let mut tip = vec![];
    for name in PRODUCTS {
        let s = &v[name];
        if name == AGY && s["detected"] != true {
            continue;
        }
        let val = s["week"]["used_percentage"].as_f64();
        let label = val.map(|x| format!("{x:.0}%")).unwrap_or("—".into());
        tip.push(format!(
            "{name} · {label} · {}",
            s["state"].as_str().unwrap_or("unknown")
        ));
        if PRODUCTS.contains(&mode.as_str()) && mode != name {
            continue;
        }
        labels.push(label);
        if let Some(p) = val {
            max = Some(max.unwrap_or(0.).max(p))
        }
        level = level.max(match s["state"].as_str() {
            Some("stop" | "pacestop") => 3,
            Some("pace" | "warn" | "handoff") => 2,
            Some("ok") => 1,
            _ => 0,
        });
    }
    let _ = tray.set_icon(Some(ring(max.unwrap_or(0.), level)));
    let _ = tray.set_tooltip(Some(tip.join("\n")));
    let title = match mode.as_str() {
        "icon" => String::new(),
        "both" => labels.join(" · "),
        _ => max
            .map(|p| format!("{:.0}%", if mode == "remaining" { 100. - p } else { p }))
            .unwrap_or("—".into()),
    };
    let _ = tray.set_title(Some(title));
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
    let res = (|| -> anyhow::Result<V> {
        let p = Profile::new(name)?;
        let mut s = p.snapshot("", None, force)?;
        s["detected"] = json!(p.detected());
        s["installed"] = p.installed(&cli());
        Ok(s)
    })();
    let s = res.unwrap_or_else(|e| json!({"error":e.to_string(),"state":"unknown"}));
    // Native tray calls can wait on the main thread. Release the data mutex
    // before contacting it so the webview can always read the latest values.
    let (previous, current) = {
        let mut data = state.data.lock().unwrap();
        let previous = std::mem::replace(&mut data[name], s);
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
fn notify(app: &AppHandle, name: &str, s: &V, old: &V) {
    if s["alert"] == old["alert"] {
        return;
    }
    let label = match s["alert"].as_str() {
        Some("handoff") => "Handoff threshold",
        Some("warn") => "Weekly warning",
        Some("stop") => "Weekly threshold",
        Some("pace" | "pacestop") => "Daily budget",
        _ => return,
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
    let mut out = json!({});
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
    v["autostart"] = json!(app.autolaunch().is_enabled().unwrap_or(false));
    v["version"] = json!(VERSION);
    if std::env::args().any(|a| a == "--smoke-test") {
        v["smoke"] = json!(true);
        v["expect_source_error"] = json!(std::env::args().any(|a| a == "--expect-source-error"));
        v["expect_hook_error"] = json!(std::env::args().any(|a| a == "--expect-hook-error"));
    }
    v
}
#[tauri::command]
async fn action(app: AppHandle, name: String, key: String, value: V) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<()> {
        match key.as_str() {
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
                    app.autolaunch().enable()?
                } else {
                    app.autolaunch().disable()?
                }
            }
            _ => {
                let p = Profile::new(&name)?;
                match key.as_str() {
                    "refresh" => (),
                    "hook" | "status" => {
                        anyhow::ensure!(cli().is_file(), "CLI missing from app folder");
                        p.integrate(&cli(), &key, value == true)?
                    }
                    _ => p.change(&key, value)?,
                }
                if key == "refresh" {
                    update(&app, true)
                } else {
                    update_client(&app, p.name, false)
                }
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}
fn show(app: &AppHandle, pos: Option<tauri::PhysicalPosition<f64>>) {
    let w = app.get_webview_window("main").unwrap();
    if let Some(pt) = pos {
        if let Ok(Some(m)) = w.monitor_from_point(pt.x, pt.y) {
            let area = m.work_area();
            let (x, y) = (area.position.x, area.position.y);
            let width = (376. * m.scale_factor()) as i32;
            let height = (590. * m.scale_factor()) as i32;
            let left =
                (pt.x as i32 - width / 2).clamp(x, (x + area.size.width as i32 - width).max(x));
            let top = if pt.y as i32 > y + area.size.height as i32 / 2 {
                (y + area.size.height as i32 - height - 5).max(y)
            } else {
                y + 5
            };
            let _ = w.set_position(tauri::PhysicalPosition::new(left, top));
        }
    }
    let _ = w.show();
    let _ = w.set_focus();
}
fn main() {
    tauri::Builder::default()
        .manage(Cache::default())
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show(app, None)
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg("--hidden")
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![snapshot, action])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            TrayIconBuilder::with_id("limits")
                .icon(ring(0., 0))
                .tooltip("Climit")
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        position,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show(tray.app_handle(), Some(position))
                    }
                })
                .build(app)?;
            if !std::env::args().any(|a| a == "--hidden") {
                show(app.handle(), None)
            }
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
            tauri::WindowEvent::Focused(false) => {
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
