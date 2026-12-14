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

// The updater maps all unsuccessful HTTP statuses to ReleaseNotFound.
// Confirm the public release list before treating that as an empty stable feed.
fn only_prereleases(list: &V) -> bool {
    list.as_array().is_some_and(|items| {
        !items.is_empty()
            && items
                .iter()
                .all(|r| r["prerelease"] == true && r["draft"] == false)
    })
}

fn check_public_releases() -> anyhow::Result<bool> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .timeout_global(Some(Duration::from_secs(5)))
        .max_redirects(0)
        .build()
        .into();
    let mut res = agent
        .get("https://api.github.com/repos/anton-chernokulskyi/climit/releases")
        .header("User-Agent", format!("climit/{VERSION}"))
        .call()?;
    if res.status() != 200 || res.headers().contains_key("link") {
        return Ok(false);
    }
    Ok(only_prereleases(&res.body_mut().read_json()?))
}

#[test]
fn empty_stable_feed_requires_confirmed_prereleases() {
    let beta = json!({"prerelease":true, "draft":false});
    assert!(only_prereleases(&json!([beta])));
    for response in [
        json!([]),
        json!({"message":"Not Found"}),
        json!([{}]),
        json!([{"prerelease":true,"draft":true}]),
        json!([beta,{"prerelease":false,"draft":false}]),
    ] {
        assert!(!only_prereleases(&response));
    }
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
    let found = match updater.check().await {
        Ok(found) => found,
        Err(tauri_plugin_updater::Error::ReleaseNotFound) if VERSION.contains('-') => {
            if matches!(
                tauri::async_runtime::spawn_blocking(check_public_releases).await,
                Ok(Ok(true))
            ) {
                *app.state::<Pending>().0.lock().unwrap() = None;
                return Ok(Some(json!({"status":"prereleases_only"})));
            }
            return Err("Stable update feed unavailable. Try again later.".into());
        }
        Err(_) => return Err("Could not check GitHub Releases. Try again later.".into()),
    };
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
