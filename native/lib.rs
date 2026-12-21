use anyhow::{ensure, Context, Result};
use serde_json::{json, Value as V};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};
mod antigravity;
pub mod bridge;
mod codex;
pub mod handoff;
mod hooks;
pub mod integration;
pub mod location;
mod policy;
mod process;
mod providers;
pub use antigravity::{executable as agy_executable, AGY};
pub use policy::recheck_snapshot;
use policy::{evaluate, Decision};
use providers::Check;
pub const PRODUCTS: [&str; 3] = ["claude", "codex", AGY];

// Keep the displayed value on the same side of each whole-percent cutoff.
pub fn usage_percent(p: f64) -> String {
    if p > 0. && p < 0.1 {
        "<0.1%".into()
    } else {
        format!("{}%", (p * 10.).floor() / 10.)
    }
}

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
pub fn read(p: &Path) -> Result<V> {
    match fs::read(p) {
        Ok(b) => Ok(serde_json::from_slice(&b)
            .with_context(|| format!("Invalid JSON in {}", p.display()))?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e.into()),
    }
}
pub fn atomic(p: &Path, b: &[u8]) -> Result<()> {
    let d = p.parent().context("missing parent")?;
    fs::create_dir_all(d)?;
    let mut t = tempfile::NamedTempFile::new_in(d)?;
    t.write_all(b)?;
    t.persist(p)?;
    Ok(())
}
pub fn write(p: &Path, v: &V) -> Result<()> {
    atomic(p, &serde_json::to_vec_pretty(v)?)
}
#[derive(Clone)]
pub struct Profile {
    pub name: &'static str,
    pub root: PathBuf,
    pub dir: PathBuf,
    pub cfg: PathBuf,
    pub usage: PathBuf,
}
impl Profile {
    pub fn new(name: &str) -> Result<Self> {
        let home = dirs::home_dir().context("Missing home")?;
        let (name, key, folder, sub) = match name {
            "claude" => ("claude", "CLAUDE_CONFIG_DIR", ".claude", "usage-guard"),
            "codex" => ("codex", "CODEX_HOME", ".codex", "climit"),
            AGY | "agy" => (AGY, "CLIMIT_GEMINI_HOME", ".gemini", "climit"),
            _ => anyhow::bail!("Unknown product"),
        };
        let root = env::var_os(key)
            .filter(|x| !x.is_empty())
            .map(PathBuf::from)
            .unwrap_or(home.join(folder));
        let dir = root.join(sub);
        let mut cfg = dir.join("config.json");
        if name == "claude" {
            if let Some(p) = env::var_os("CLAUDE_USAGE_GUARD_CONFIG") {
                cfg = p.into()
            }
        }
        let usage = if name == "claude" { &root } else { &dir }.join("usage.json");
        Ok(Self {
            name,
            root,
            dir,
            cfg,
            usage,
        })
    }
    pub fn detected(&self) -> bool {
        if self.name == AGY {
            self.root.join("antigravity-cli").is_dir()
                || self.root.join("antigravity").is_dir()
                || self.usage.is_file()
        } else {
            self.root.is_dir()
        }
    }
    fn check_paths(&self) -> Result<()> {
        handoff::safe_dir(&self.dir)?;
        if self.cfg.parent() != Some(&self.dir) {
            handoff::safe_dir(self.cfg.parent().context("Missing settings directory")?)?;
        }
        Ok(())
    }
    pub fn lock(&self, key: &str) -> Result<fs::File> {
        self.check_paths()?;
        fs::create_dir_all(&self.dir)?;
        let file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.dir.join(key))?;
        fs2::FileExt::lock_exclusive(&file)?;
        Ok(file)
    }
    // Only public settings cross the CLI / desktop boundary. Mutations
    // still read the complete document to preserve extension fields.
    pub fn config(&self) -> Result<V> {
        let mut settings = self.read_config(false)?;
        settings.as_object_mut().unwrap().retain(|key, _| {
            matches!(
                key.as_str(),
                "stop"
                    | "enabled"
                    | "pause_until"
                    | "warn_gap"
                    | "pace"
                    | "pace_slack"
                    | "history"
                    | "warnings"
                    | "notify"
                    | "handoff"
            )
        });
        settings["handoff"]
            .as_object_mut()
            .unwrap()
            .retain(|key, _| {
                matches!(
                    key.as_str(),
                    "enabled" | "gap" | "daily_gap" | "five_hour_at"
                )
            });
        if settings["handoff"].get("gap").is_none() {
            settings["handoff"]["gap"] = Self::defaults()["handoff"]["gap"].clone();
        }
        Ok(settings)
    }
    fn defaults() -> V {
        json!({
            "stop":90, "warn_gap":10, "handoff":{"enabled":true,"gap":5},
            "enabled":true, "pause_until":0, "pace":"off", "pace_slack":5,
            "notify":true, "history":true,  "warnings":true
        })
    }
    fn read_config(&self, hook: bool) -> Result<V> {
        self.check_paths()?;
        let mut c = Self::defaults();
        let data = integration::load_json(&self.cfg, !hook)?.1;
        c.as_object_mut().unwrap().extend(
            data.as_object()
                .context("Expected settings object")?
                .clone(),
        );
        for key in ["stop", "enabled", "pause_until", "pace", "pace_slack"] {
            Self::validate(key, &c[key])?;
        }
        // Never guess a guard setting. A malformed opt-in feature can be
        // skipped for this invocation, without rewriting the user's file.
        for key in ["history", "warnings", "notify", "warn_gap"] {
            if let Err(e) = Self::validate(key, &c[key]) {
                if !hook {
                    return Err(e);
                }
                eprintln!("climit: {e}");
                if key == "warn_gap" {
                    c["warnings"] = json!(false);
                    c[key] = json!(0);
                } else {
                    c[key] = json!(false);
                }
            }
        }
        if let Err(e) = Self::validate_handoff(&c["handoff"]) {
            if !hook {
                return Err(e);
            }
            eprintln!("climit: {e}");
            c["handoff"] = json!({"enabled":false});
        }
        Ok(c)
    }
    fn validate_handoff(options: &V) -> Result<()> {
        ensure!(options.is_object(), "Expected handoff settings object");
        for key in ["enabled", "gap", "daily_gap", "five_hour_at"] {
            if let Some(v) = options.get(key) {
                Self::validate(&format!("handoff_{key}"), v)?;
            }
        }
        Ok(())
    }
    fn validate(key: &str, v: &V) -> Result<()> {
        ensure!(
            match key {
                "stop" => v.as_i64().is_some_and(|n| (1..=100).contains(&n)),
                "warn_gap" => v.as_i64().is_some_and(|n| (0..=100).contains(&n)),
                "pace_slack" => v.as_i64().is_some_and(|n| (0..=50).contains(&n)),
                "pause_until" => v.as_i64().is_some_and(|n| n >= 0),
                "pace" => matches!(v.as_str(), Some("warn" | "off" | "stop")),
                "history" | "warnings" | "handoff_enabled" | "enabled" | "notify" => v.is_boolean(),
                "handoff_five_hour_at" => v.as_i64().is_some_and(|n| (0..=100).contains(&n)),
                "handoff_gap" | "handoff_daily_gap" =>
                    v.as_i64().is_some_and(|n| (1..=100).contains(&n)),
                _ => false,
            },
            "Invalid setting: {key}"
        );
        Ok(())
    }
    // Store a complete slider edit atomically so hooks never see partial gaps.
    fn set_weekly(&self, value: V) -> Result<()> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Weekly {
            stop: u8,
            warn_gap: u8,
            handoff_gap: Option<u8>,
        }
        let Weekly {
            stop,
            warn_gap,
            handoff_gap,
        } = serde_json::from_value(value)?;
        ensure!(
            stop <= 100 && (1..=stop).contains(&warn_gap),
            "Invalid weekly limits"
        );
        let _guard = self.lock("settings.lock")?;
        let mut c = self.read_config(false)?;
        ensure!(
            handoff_gap.is_some() == (c["handoff"]["enabled"] != false),
            "Handoff settings changed. Try again."
        );
        if let Some(gap) = handoff_gap {
            ensure!(gap > 0 && gap < warn_gap, "Invalid weekly handoff");
            // Older profiles share one gap between weekly and daily handoffs.
            let previous = c["handoff"]["gap"].as_u64().unwrap_or(5);
            if previous != u64::from(gap) && c["handoff"].get("daily_gap").is_none() {
                c["handoff"]["daily_gap"] = json!(previous);
            }
            c["handoff"]["gap"] = json!(gap);
        }
        c["stop"] = json!(stop);
        c["warn_gap"] = json!(warn_gap);
        write(&self.cfg, &c)
    }
    /// Reset only the controls exposed by the profile screen, in one write.
    pub fn reset_controls(&self) -> Result<()> {
        let _guard = self.lock("settings.lock")?;
        let mut c = self.read_config(false)?;
        let defaults = Self::defaults();
        for key in [
            "stop",
            "enabled",
            "warn_gap",
            "pace",
            "pace_slack",
            "notify",
        ] {
            c[key] = defaults[key].clone();
        }
        for key in ["enabled", "gap"] {
            c["handoff"][key] = defaults["handoff"][key].clone();
        }
        write(&self.cfg, &c)
    }
    pub fn adjust_stop(&self, delta: i64) -> Result<()> {
        let _guard = self.lock("settings.lock")?;
        let mut c = self.read_config(false)?;
        let next = json!(c["stop"].as_i64().unwrap().saturating_add(delta));
        Self::validate("stop", &next)?;
        c["stop"] = next;
        write(&self.cfg, &c)
    }
    pub fn change(&self, key: &str, v: V) -> Result<()> {
        Self::validate(key, &v)?;
        let _guard = self.lock("settings.lock")?;
        let mut c = self.read_config(false)?;
        if let Some(field) = key.strip_prefix("handoff_") {
            ensure!(c["handoff"].is_object(), "Expected handoff settings object");
            c["handoff"][field] = v;
        } else {
            c[key] = v;
        }
        write(&self.cfg, &c)
    }
    pub fn snapshot(&self, model: &str, transcript: Option<&str>, force: bool) -> Result<V> {
        self.measure(model, transcript, force, true)
    }
    pub fn measure(
        &self,
        model: &str,
        transcript: Option<&str>,
        force: bool,
        history: bool,
    ) -> Result<V> {
        Ok(self
            .measure_with_config(
                model,
                transcript,
                if force { Check::Force } else { Check::Auto },
                history,
                self.config()?,
            )?
            .0)
    }
    fn measure_with_config(
        &self,
        model: &str,
        transcript: Option<&str>,
        mode: Check,
        history: bool,
        c: V,
    ) -> Result<(V, Decision)> {
        let hook = mode == Check::Hook;
        let t = now();
        let history = history && c["history"] != false;
        use providers::Refresh;
        let mut retry_at = None;
        let (mode, error, local) = if self.detected() {
            match self.refresh(transcript, mode, t, &c) {
                Ok(Refresh::RateLimited(until)) => {
                    retry_at = Some(until);
                    let when = chrono::DateTime::from_timestamp(until, 0)
                        .map(|d| d.to_rfc3339())
                        .unwrap_or_else(|| until.to_string());
                    (
                        "error",
                        Some(format!("Claude usage HTTP 429. Next check after {when}")),
                        None,
                    )
                }
                Ok(Refresh::Updated) => ("updated", None, None),
                Ok(Refresh::CachedUsage(v)) => ("cached", None, Some(v)),
                Ok(Refresh::Cached) => ("cached", None, None),
                Ok(Refresh::Busy) => ("busy", None, None),
                Ok(Refresh::Unsaved(sample, error)) => {
                    if !history {
                        eprintln!("climit refresh: {error}");
                    }
                    ("error", Some(error), Some(sample))
                }
                Ok(Refresh::Local(sample)) => ("local", None, Some(sample)),
                Err(e) => ("error", Some(e.to_string()), None),
            }
        } else {
            ("absent", None, None)
        };
        let t = now();
        let u = match local {
            Some(v) => v,
            None => read(&self.usage)?,
        };
        let diagnostics = if hook {
            V::Null
        } else {
            providers::diagnostics::report(self, &u, &c, t)
        };
        if self.name == AGY {
            let (mut s, decision) = self.agy_snapshot(&u, &c, t, model, error, history);
            s["diagnostics"] = diagnostics;
            s["refresh"] = json!(mode);
            return Ok((s, decision));
        }
        let (mut s, decision) = evaluate(self.name, &c, &u, t, model);
        s["refresh"] = json!(mode);
        s["diagnostics"] = diagnostics;
        s["error"] = json!(error);
        if let Some(until) = retry_at {
            s["retry_at"] = json!(until);
        }
        s["settings"] = c;
        if !history {
            return Ok((s, decision));
        }
        // A broken analytics file must never disable the tool guard.
        match self.history(&u, &s, t, "history.json") {
            Ok(points) => s["history"] = V::Array(points),
            Err(e) => {
                s["history"] = json!([]);
                s["history_error"] = json!(e.to_string());
            }
        }
        Ok((s, decision))
    }
    fn history(&self, u: &V, s: &V, t: i64, file: &str) -> Result<Vec<V>> {
        let path = self.dir.join(file);
        if !path.exists() && s["week"].is_null() {
            return Ok(vec![]);
        }
        let _guard = self.lock("history.lock")?;
        let mut points = if path.exists() {
            read(&path)?
                .as_array()
                .context("Invalid usage history")?
                .clone()
        } else {
            vec![]
        };
        ensure!(
            points
                .iter()
                .all(|v| v[0].is_i64() && v[1].is_number() && v[2].is_i64()),
            "Invalid history sample"
        );
        let before = points.len();
        let cutoff = t - 30 * 86400;
        points.retain(|v| v[0].as_i64().unwrap() >= cutoff);
        let mut changed = points.len() != before;
        if let (Some(at), Some(pct), Some(reset)) = (
            epoch(&u["seven_day"]["observed_at"]).or_else(|| epoch(&u["at"])),
            s["week"]["used_percentage"].as_f64(),
            epoch(&s["week"]["resets_at"]),
        ) {
            if at >= cutoff
                && at <= t + 5
                && points.last().is_none_or(|v| {
                    at > v[0].as_i64().unwrap()
                        || (at == v[0].as_i64().unwrap()
                            && (v[1].as_f64() != Some(pct) || v[2] != reset))
                })
            {
                if points
                    .last()
                    .is_some_and(|v| v[2] == reset && v[0].as_i64().unwrap() / 3600 == at / 3600)
                {
                    points.pop();
                }
                points.push(json!([at, pct, reset]));
                changed = true;
            }
        }
        if changed {
            atomic(&path, &serde_json::to_vec(&points)?)?;
        }
        Ok(points)
    }
}
fn epoch(v: &V) -> Option<i64> {
    v.as_f64().filter(|n| *n > 0.).map(|n| n as i64)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reset_keeps_pauses_and_external_options() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().canonicalize().unwrap();
        let profile = Profile {
            name: "codex",
            cfg: dir.join("config.json"),
            root: dir.clone(),
            usage: dir.join("usage.json"),
            dir,
        };
        write(&profile.cfg, &json!({"pause_until":1234,"stop":82,"history":false,"extra":42,"handoff":{"enabled":false,"gap":7,"five_hour_at":73,"custom":true}})).unwrap();
        profile.reset_controls().unwrap();
        let saved = read(&profile.cfg).unwrap();
        assert_eq!(saved["stop"], 90);
        assert_eq!(saved["pause_until"], 1234);
        assert_eq!(saved["extra"], 42);
        assert_eq!(saved["history"], false);
        assert_eq!(
            saved["handoff"],
            json!({"enabled":true,"gap":5,"five_hour_at":73,"custom":true})
        );
    }
    #[test]
    fn api_and_model() {
        let u = providers::api_usage(
            &serde_json::from_str(include_str!("../tests/fixtures/usage-api.json")).unwrap(),
            now(),
        )
        .unwrap();
        assert_eq!(u["models"].as_array().unwrap().len(), 2);
        let c = json!({"stop":75,"warn_gap":5,"pace":"off"});
        let mut usage = u;
        usage["models"][0]["used_percentage"] = json!(95);
        assert_eq!(
            evaluate("claude", &c, &usage, now(), "Fable 1").0["state"],
            "stop"
        );
        assert_eq!(
            evaluate("claude", &c, &usage, now(), "Other").0["state"],
            "ok"
        );
    }
    #[test]
    fn invalid_model_reset_cannot_trigger_a_stop() {
        let t = now();
        let scoped = |name| json!({"kind":"weekly_scoped","scope":{"model":{"display_name":name}},"percent":98});
        let mut bad = scoped("Fable");
        bad["resets_at"] = json!("broken");
        let u = providers::api_usage(
            &json!({"seven_day":{"utilization":24},"limits":[bad,scoped("Sonnet")]}),
            t,
        )
        .unwrap();
        let check = |model| evaluate("claude", &json!({}), &u, t, model).1.blocked;
        assert!(!check("claude-fable-1"));
        assert!(check("claude-sonnet-4"));
        assert_eq!(u["seven_day"]["used_percentage"], 24);
    }
    #[test]
    fn expired() {
        let u = json!({"seven_day":{"used_percentage":99,"resets_at":now()-1}});
        assert_eq!(
            evaluate("claude", &json!({}), &u, now(), "").0["state"],
            "unknown"
        )
    }
}
