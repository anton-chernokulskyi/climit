//! Windows-only opt-in. The selected distribution and all cached readings
//! change together. Never silently route an unavailable Linux profile to Windows.
use super::*;
use anyhow::{ensure, Context, Result};
use bridge::{wsl, Request};

fn file(app: &AppHandle) -> Result<PathBuf> {
    Ok(app.path().app_config_dir()?.join("source.json"))
}

pub(super) fn restore(app: &AppHandle) {
    if cfg!(windows) && !std::env::args().any(|a| a == "--smoke-test") {
        match file(app).and_then(|path| read(&path)) {
            Ok(saved) => {
                if let Some(name) = saved["wsl"].as_str() {
                    *app.state::<Cache>().data.lock().unwrap() = json!({"wsl":name});
                }
            }
            Err(e) => eprintln!("Cannot load Climit source selection: {e}"),
        }
    }
}

pub(super) fn selected(state: &Cache) -> Option<String> {
    state.data.lock().unwrap()["wsl"]
        .as_str()
        .map(str::to_owned)
}

pub(super) fn request(source: Option<&str>, op: Request) -> Result<V> {
    match source {
        Some(name) => wsl::call(name, op),
        None => op.local(&cli()),
    }
}

#[tauri::command]
pub(super) async fn distributions() -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(wsl::distributions)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

pub(super) fn switch(app: &AppHandle, target: &V) -> Result<()> {
    ensure!(cfg!(windows), "WSL requires Windows");
    if !target.is_null() {
        let name = target.as_str().context("Select a distribution")?;
        ensure!(
            wsl::distributions()?.iter().any(|d| d == name),
            "Distribution no longer available"
        );
        wsl::call(name, Request::Probe)?;
    }
    let saved = json!({"wsl":target});
    write(&file(app)?, &saved)?;
    let state = app.state::<Cache>();
    *state.data.lock().unwrap() = saved;
    state.dropped.lock().unwrap().take();
    draw(app);
    update(app, false);
    Ok(())
}
