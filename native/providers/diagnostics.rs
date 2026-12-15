// No payloads, paths, credentials or error text. Only completed checks enter
// the rolling counts. Cache hits, busy locks and local Codex reads do not.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy)]
pub(super) enum Outcome {
    Ok,
    Login,
    Failed,
    Http(u16),
}

// A broken optional log must never block quota checks or replace another file.
fn events(profile: &Profile, t: i64) -> Option<Vec<(i64, Outcome)>> {
    let path = profile.dir.join("checks.json");
    handoff::no_link(&path).ok()?;
    let mut entries: Vec<(i64, Outcome)> = match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Ok(m) if m.is_file() && m.len() <= 256 * 1024 => {
            serde_json::from_slice(&fs::read(path).ok()?).ok()?
        }
        _ => return None,
    };
    entries.retain(|(at, _)| *at > t - 86400 && *at <= t);
    Some(entries)
}

pub(super) fn record(profile: &Profile, t: i64, outcome: Outcome, cfg: &V) {
    if cfg["history"] == false {
        return;
    }
    let Some(mut entries) = events(profile, t) else {
        return;
    };
    entries.push((t, outcome));
    if let Ok(bytes) = serde_json::to_vec(&entries) {
        if bytes.len() <= 256 * 1024 {
            let _ = atomic(&profile.dir.join("checks.json"), &bytes);
        }
    }
}

pub(crate) fn report(profile: &Profile, usage: &V, cfg: &V, t: i64) -> V {
    let meta = read(&profile.dir.join("refresh.json")).unwrap_or_default();
    let next = match profile.name {
        "claude" => claude::next(&meta, usage, cfg, t, false),
        AGY => epoch(&meta["checked"]).unwrap_or(0).saturating_add(180),
        _ => epoch(&meta["checked"]).unwrap_or(0).saturating_add(15),
    };
    let mut report = json!({"next_check_at":next.max(t)});
    if profile.name == "claude" {
        report["api_at"] = json!(epoch(&usage["api_at"]));
    }
    if profile.name != "codex" && cfg["history"] != false {
        let Some(rows) = events(profile, t) else {
            return report;
        };
        let count = |f: fn(Outcome) -> bool| rows.iter().filter(|(_, r)| f(*r)).count();
        let ok = count(|r| matches!(r, Outcome::Ok));
        report["last_24h"] = json!({"checks":rows.len(),"successful":ok,"errors":rows.len()-ok,
            "rate_limited":count(|r|matches!(r,Outcome::Http(429)))});
        if profile.name == "claude" {
            report["last_24h"]["requests"] =
                json!(rows.len() - count(|r| matches!(r, Outcome::Login)));
        }
    }
    report
}
