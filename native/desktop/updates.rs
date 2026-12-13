use super::*;
use std::time::Duration;
use tauri_plugin_updater::{Update, UpdaterExt};

#[derive(Default)]
pub(super) struct Pending(Mutex<Option<Update>>);

pub(super) fn channel() -> &'static str {
    if cfg!(target_os = "macos")
        && cli()
            .parent()
            .unwrap()
            .join("../Resources/homebrew")
            .is_file()
    {
        "brew"
    } else if option_env!("CLIMIT_CHANNEL") == Some("direct") {
        "direct"
    } else {
        "source"
    }
}

fn expected_url(version: &str, windows: bool) -> String {
    let file = if windows {
        format!("Climit-{version}-windows-x64-setup.exe")
    } else {
        format!("Climit-{version}-macOS-universal.app.tar.gz")
    };
    format!("https://github.com/anton-chernokulskyi/climit/releases/download/v{version}/{file}")
}

#[tauri::command]
pub(super) async fn check_update(app: AppHandle) -> Result<Option<V>, String> {
    if channel() != "direct" {
        return Err("Use your installation method to update.".into());
    }
    let updater = app
        .updater_builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let found = updater
        .check()
        .await
        .map_err(|_| "Could not check GitHub Releases. Try again later.")?;
    if let Some(u) = &found {
        if u.download_url.as_str() != expected_url(&u.version, cfg!(windows)) {
            return Err("Unexpected release URL.".into());
        }
    }
    let info = found
        .as_ref()
        .map(|u| json!({"version":u.version,"notes":u.body}));
    *app.state::<Pending>().0.lock().unwrap() = found;
    Ok(info)
}

#[tauri::command]
pub(super) async fn install_update(app: AppHandle, version: String) -> Result<(), String> {
    let update = app
        .state::<Pending>()
        .0
        .lock()
        .unwrap()
        .take()
        .filter(|u| u.version == version && channel() == "direct")
        .ok_or("Check for updates again.")?;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|_| {
            "Update failed. Check your connection, signature and installation permissions."
        })?;
    app.restart()
}
