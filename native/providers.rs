use super::*;

use std::time::Duration;

fn timestamp(v: &V) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(v.as_str()?)
        .ok()
        .map(|d| d.timestamp())
}
pub fn api_usage(v: &V, t: i64) -> Result<V> {
    let window = |v: &V| {
        if v["utilization"].is_number() {
            json!({"used_percentage":v["utilization"],"resets_at":timestamp(&v["resets_at"])})
        } else {
            V::Null
        }
    };
    ensure!(v["seven_day"]["utilization"].is_number(), "No weekly usage");
    let mut models = vec![];
    for m in v["limits"].as_array().into_iter().flatten() {
        let name = &m["scope"]["model"]["display_name"];
        if m["kind"] == "weekly_scoped" && name.is_string() && m["percent"].is_number() {
            models.push(json!({"name":name,"used_percentage":m["percent"],"resets_at":timestamp(&m["resets_at"])}))
        }
    }
    for (k, name) in [("seven_day_opus", "Opus"), ("seven_day_sonnet", "Sonnet")] {
        let mut w = window(&v[k]);
        if !w.is_null() && !models.iter().any(|m| m["name"] == name) {
            w["name"] = json!(name);
            models.push(w)
        }
    }
    Ok(
        json!({"seven_day":window(&v["seven_day"]),"five_hour":window(&v["five_hour"]),"models":models,"source":"api","at":t,"api_at":t}),
    )
}
impl Profile {
    // Only called with a replacement sample already in hand.
    pub(super) fn recoverable_usage(&self) -> Result<V> {
        if let Ok(data) = read(&self.usage) {
            if valid_cache(&data, now()) && (self.name != "codex" || codex::valid(&data, now())) {
                return Ok(data);
            }
        }
        let bytes = fs::read(&self.usage)?;
        let mut backup = tempfile::Builder::new()
            .prefix("usage.json.bad-")
            .tempfile_in(self.usage.parent().unwrap())?;
        backup.write_all(&bytes)?;
        backup.keep()?;
        Ok(json!({}))
    }
    fn credentials(&self) -> Result<V> {
        #[cfg(target_os = "macos")]
        {
            use sha2::{Digest, Sha256};
            let service = if self.root == dirs::home_dir().unwrap().join(".claude") {
                "Claude Code-credentials".to_string()
            } else {
                format!(
                    "Claude Code-credentials-{:.8}",
                    format!(
                        "{:x}",
                        Sha256::digest(self.root.to_string_lossy().as_bytes())
                    )
                )
            };
            use std::process::Stdio;
            let mut cmd = std::process::Command::new("/usr/bin/security");
            cmd.args([
                "find-generic-password",
                "-s",
                &service,
                "-a",
                &env::var("USER").unwrap_or_default(),
                "-w",
            ]);
            if let Ok(bytes) = process::run(cmd, Stdio::null(), 2000, 128 * 1024) {
                return Ok(serde_json::from_slice(&bytes)?);
            }
        }
        read(&self.root.join(".credentials.json"))
    }
    fn claude(&self, t: i64, gate: &Path) -> Result<()> {
        let creds = self.credentials()?;
        let c = &creds["claudeAiOauth"];
        ensure!(
            c["expiresAt"].as_i64().unwrap_or(0) / 1000 > t,
            "Sign in to Claude Code or use its status line"
        );
        let token = c["accessToken"].as_str().context("No Claude login")?;
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::NativeTls)
                    .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                    .build(),
            )
            .timeout_global(Some(Duration::from_secs(5)))
            .max_redirects(0)
            .http_status_as_error(false)
            .build()
            .into();
        let mut res = agent
            .get("https://api.anthropic.com/api/oauth/usage")
            .header("Authorization", format!("Bearer {token}"))
            .header("anthropic-beta", "oauth-2025-04-20")
            .header("User-Agent", format!("climit/{VERSION}"))
            .call()?;
        if res.status() == 429 {
            let retry = res
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok()?.parse::<i64>().ok())
                .unwrap_or(300)
                .clamp(300, 86400);
            write(gate, &json!({"retry":t+retry}))?;
        }
        ensure!(res.status() == 200, "Claude usage HTTP {}", res.status());
        let usage = api_usage(&res.body_mut().read_json()?, t)?;
        let _guard = self.lock("usage.lock")?;
        let current = self.recoverable_usage()?;
        if epoch(&current["at"]).unwrap_or(0) > t {
            return Ok(());
        }
        write(&self.usage, &usage)
    }
    // The full scan has a cooldown. A hook's own rollout never does.
    pub(super) fn refresh(&self, path: Option<&str>, force: bool, t: i64) -> Result<Refresh> {
        let gate = self.dir.join("refresh.json");
        let lock = refresh_lock(&self.dir);
        if self.name == "codex" {
            return self.refresh_codex(path, force, t, &gate, lock);
        }
        let lock = lock?;
        let locked = lock.is_some();
        ensure!(locked || !force, "Refresh busy. Retry shortly");
        let meta = read(&gate)?;
        let recent = |v: &V, delay| epoch(v).is_some_and(|n| (-5..delay).contains(&(t - n)));
        if self.name == AGY {
            if !locked {
                if let Some(msg) = meta["error"].as_str() {
                    anyhow::bail!("{msg}")
                }
                return Ok(Refresh::Busy);
            }
            if !force && recent(&meta["checked"], 180) {
                if let Some(msg) = meta["error"].as_str() {
                    anyhow::bail!("{msg}")
                }
                if read(&self.usage).is_ok_and(|v| valid_cache(&v, t) && v["groups"].is_array()) {
                    return Ok(Refresh::Cached);
                }
            }
            self.refresh_agy(t)?;
            return Ok(Refresh::Updated);
        }
        let old = read(&self.usage).ok().filter(|v| valid_cache(v, t));
        if !locked {
            return Ok(Refresh::Busy);
        }
        if epoch(&meta["retry"]).is_some_and(|r| r > t) {
            anyhow::bail!("Rate limited. Waiting to retry")
        }
        if !force
            && (recent(&meta["checked"], 60)
                || old
                    .as_ref()
                    .is_some_and(|v| recent(&v["at"], 180) && recent(&v["api_at"], 600)))
        {
            return Ok(Refresh::Cached);
        }
        write(&gate, &json!({"checked":t}))?;
        self.claude(t, &gate)?;
        Ok(Refresh::Updated)
    }
    fn refresh_codex(
        &self,
        path: Option<&str>,
        force: bool,
        t: i64,
        gate: &Path,
        lock: Result<Option<fs::File>>,
    ) -> Result<Refresh> {
        ensure!(
            !force || !matches!(lock, Ok(None)),
            "Refresh busy. Retry shortly"
        );
        let cached = read(&self.usage).ok().filter(|v| valid_cache(v, t));
        let old = cached.as_ref().filter(|v| codex::valid(v, t));
        let recent = read(gate)
            .ok()
            .and_then(|v| epoch(&v["checked"]))
            .is_some_and(|at| (-5..15).contains(&(t - at)));
        let full = !matches!(lock, Ok(None)) && (force || old.is_none() || !recent);
        let mut sample = self
            .codex(self.current_rollout(path), full)
            .filter(|sample| {
                old.is_none_or(|v| {
                    sample["event_at"].as_f64() >= v["event_at"].as_f64().or(v["at"].as_f64())
                })
            });
        if let (Some(prior), Some(new)) = (cached.as_ref(), sample.as_mut()) {
            codex::repair(prior, new, t);
        }
        // Decide from the observation even when we cannot persist it.
        let persist = || -> Result<()> {
            if let Some(v) = sample.as_ref().filter(|v| Some(*v) != old) {
                if old.is_none() && self.usage.try_exists()? {
                    self.recoverable_usage()?;
                }
                write(&self.usage, v)?;
            }
            if full {
                write(gate, &json!({"checked":t}))?;
            }
            Ok(())
        };
        let saved = match &lock {
            Ok(Some(_)) => persist(),
            Ok(None) => return Ok(sample.map_or(Refresh::Busy, Refresh::Local)),
            Err(e) => Err(anyhow::anyhow!("Cannot lock Codex refresh: {e}")),
        };
        if let Err(e) = saved {
            if let Some(v) = sample {
                return Ok(Refresh::Unsaved(v, e.to_string()));
            }
            return Err(e);
        }
        let available = sample.as_ref().or(old);
        ensure!(
            !force || available.is_some_and(|v| codex::usable(v, t)),
            "No fresh Codex quota event available"
        );
        Ok(if sample.is_some() && sample.as_ref() != old {
            Refresh::Updated
        } else {
            Refresh::Cached
        })
    }
}
fn refresh_lock(dir: &Path) -> Result<Option<fs::File>> {
    fs::create_dir_all(dir)?;
    let f = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("refresh.lock"))?;
    match fs2::FileExt::try_lock_exclusive(&f) {
        Ok(()) => Ok(Some(f)),
        Err(e) if e.raw_os_error() == fs2::lock_contended_error().raw_os_error() => Ok(None),
        Err(e) => Err(e.into()),
    }
}
fn valid_cache(v: &V, t: i64) -> bool {
    v.is_object()
        && ["at", "event_at", "api_at"]
            .iter()
            .all(|k| v[*k].is_null() || epoch(&v[*k]).is_some_and(|x| x <= t + 5))
}
pub(super) enum Refresh {
    Updated,
    Cached,
    Busy,
    Local(V),
    Unsaved(V, String),
}
