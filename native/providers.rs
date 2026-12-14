use super::*;
use policy::Measurement;

use std::time::Duration;

// Keep the server deadline separate from the local backoff for consecutive 429s.
fn claude_backoff(now: i64, header: Option<&str>, previous: u64) -> (i64, u64) {
    let count = previous.min(2) + 1;
    let floor = 300 * count as i64;
    let delay = header
        .map(str::trim)
        .and_then(|v| {
            v.parse::<i64>().ok().or_else(|| {
                chrono::DateTime::parse_from_rfc2822(v)
                    .ok()
                    .map(|d| d.timestamp() - now)
            })
        })
        .unwrap_or(floor)
        .clamp(floor, 86400);
    (now + delay, count)
}

fn timestamp(v: &V) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(v.as_str()?)
        .ok()
        .map(|d| d.timestamp())
}
pub fn api_usage(v: &V, t: i64) -> Result<V> {
    let window = |v: &V| {
        if v["utilization"].is_number()
            && (v["resets_at"].is_null() || timestamp(&v["resets_at"]).is_some())
        {
            json!({"used_percentage":v["utilization"],"resets_at":timestamp(&v["resets_at"])})
        } else {
            V::Null
        }
    };
    ensure!(
        v["seven_day"]["utilization"].is_number() || v["five_hour"]["utilization"].is_number(),
        "No quota usage"
    );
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
    fn claude(&self, t: i64, gate: &Path, previous: u64) -> Result<Refresh> {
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
            let header = res
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok());
            let checked = now();
            let (retry, count) = claude_backoff(checked, header, previous);
            write(
                gate,
                &json!({"checked":checked,"retry":retry,"rate_limits":count}),
            )?;
            return Ok(Refresh::RateLimited(retry));
        }
        ensure!(res.status() == 200, "Claude usage HTTP {}", res.status());
        let usage = api_usage(&res.body_mut().read_json()?, t)?;
        self.record_claude(&usage, t, true)?;
        Ok(Refresh::Updated)
    }

    // Both producers use the same lock and the same per-window precedence.
    // The request start time prevents a slow API response from winning a race.
    pub(super) fn record_claude(&self, incoming: &V, at: i64, api: bool) -> Result<()> {
        let _guard = self.lock("usage.lock")?;
        let t = now();
        let fallback = json!(at);
        let updates = ["seven_day", "five_hour"].map(|key| {
            let m = Measurement::read(&incoming[key], incoming.get("at").unwrap_or(&fallback))
                .filter(|m| m.live(t));
            (key, m)
        });
        if updates.iter().all(|(_, m)| m.is_none()) {
            ensure!(!api, "No live Claude quota window");
            return Ok(());
        }
        let mut current = self.recoverable_usage()?;
        let mut latest = None;
        let mut changed = false;
        for (key, next) in updates {
            let previous = Measurement::aggregate(&current, key);
            let accepted = next.filter(|n| previous.is_none_or(|p| !p.live(t) || n.at >= p.at));
            changed |= accepted.is_some();
            if let Some(selected) = accepted.or(previous) {
                current[key] = json!(selected.window);
                current[key]["observed_at"] = json!(selected.at as i64);
                if selected.live(t) {
                    latest = latest.max(Some(selected.at as i64));
                }
            } else {
                current[key] = V::Null;
            }
        }
        if api && epoch(&current["api_at"]).is_none_or(|prev| at >= prev) {
            current["api_at"] = json!(at);
            current["models"] = incoming["models"].clone();
            changed = true;
        }
        if changed {
            current["at"] = json!(latest);
            current["source"] = json!(if api { "api" } else { "statusline" });
            write(&self.usage, &current)?;
        }
        Ok(())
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
        if let Some(retry) = epoch(&meta["retry"]).filter(|r| *r > t) {
            return Ok(Refresh::RateLimited(retry));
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
        self.claude(t, &gate, meta["rate_limits"].as_u64().unwrap_or(0))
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
    RateLimited(i64),
    Cached,
    Busy,
    Local(V),
    Unsaved(V, String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_retry_delay_respects_server_and_repeated_limits() {
        let t = 1_700_000_000;
        for (header, previous, delay) in [
            (None, 0, 300),
            (Some("60"), 0, 300),
            (Some("720"), 0, 720),
            (Some("Tue, 14 Nov 2023 22:33:20 GMT"), 0, 1200),
            (Some("invalid"), 1, 600),
            (None, u64::MAX, 900),
            (Some("90000"), 2, 86400),
        ] {
            assert_eq!(claude_backoff(t, header, previous).0, t + delay);
        }
    }

    #[test]
    fn slow_claude_api_and_statusline_merge_without_refreshing_other_windows() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_path_buf();
        let profile = Profile {
            name: "claude",
            cfg: root.join("usage-guard").join("config.json"),
            dir: root.join("usage-guard"),
            usage: root.join("usage.json"),
            root,
        };
        let t = now();
        let first=api_usage(&json!({"seven_day":{"utilization":5},"five_hour":{"utilization":90},"seven_day_opus":{"utilization":94}}),t-120).unwrap();
        profile.record_claude(&first, t - 120, true).unwrap();
        profile
            .record_claude(&json!({"seven_day":{"used_percentage":98}}), t - 10, false)
            .unwrap();
        let prior = read(&profile.usage).unwrap();
        assert_eq!(prior["api_at"], t - 120);
        assert_eq!(prior["five_hour"]["observed_at"], t - 120);
        let delayed = api_usage(
            &json!({"seven_day":{"utilization":6},"five_hour":{"utilization":7}}),
            t - 60,
        )
        .unwrap();
        profile.record_claude(&delayed, t - 60, true).unwrap();
        let v = read(&profile.usage).unwrap();
        assert_eq!(v["at"], t - 10);
        assert_eq!(v["seven_day"]["used_percentage"], 98.);
        assert_eq!(v["five_hour"]["used_percentage"], 7.);
        assert_eq!(v["five_hour"]["observed_at"], t - 60);
        let expired = api_usage(
            &json!({"seven_day":{"utilization":2,"resets_at":"2000-01-01T00:00:00Z"}}),
            t,
        )
        .unwrap();
        assert!(profile.record_claude(&expired, t, true).is_err());
        assert_eq!(read(&profile.usage).unwrap(), v);
    }
}
