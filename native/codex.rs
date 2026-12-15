//! Codex session files are append-only, but quota observations may arrive late.
use super::*;
use policy::Measurement;
use std::io::{Read, Seek, SeekFrom};

const KEYS: [&str; 2] = ["seven_day", "five_hour"];

struct Event {
    millis: i64,
    plan: Option<String>,
    windows: [Option<policy::QuotaWindow>; 2],
}
impl Event {
    fn parse(line: &[u8], now: i64) -> Option<Self> {
        if !std::str::from_utf8(line).ok()?.contains("\"rate_limits\"") {
            return None;
        }
        let v: V = serde_json::from_slice(line).ok()?;
        let r = &v["payload"]["rate_limits"];
        if r["limit_id"] != "codex" {
            return None;
        }
        let date = chrono::DateTime::parse_from_rfc3339(v["timestamp"].as_str()?).ok()?;
        let t = date.timestamp();
        if t <= 0 || t > now + 5 {
            return None;
        }
        let mut windows = [None, None];
        for key in ["primary", "secondary"] {
            let w = &r[key];
            let index = match w["window_minutes"].as_i64() {
                Some(10080) => 0,
                Some(300) => 1,
                _ => continue,
            };
            let reset = epoch(&w["resets_at"]).or_else(|| {
                w["resets_in_seconds"]
                    .as_i64()
                    .and_then(|s| s.checked_add(t))
            });
            let value = json!({"used_percentage":w["used_percent"],"resets_at":reset});
            if let Some(window) = policy::QuotaWindow::parse(&value) {
                windows[index] = Some(window)
            }
        }
        windows.iter().any(Option::is_some).then(|| Self {
            millis: date.timestamp_millis(),
            plan: r["plan_type"].as_str().map(str::to_owned),
            windows,
        })
    }
}
fn parse_events(data: &[u8]) -> Option<(i64, V)> {
    let t = now();
    let mut rows: Vec<_> = data
        .split(|b| *b == b'\n')
        .filter_map(|line| Event::parse(line, t))
        .collect();
    // Stable sort preserves physical line order for equal timestamps.
    rows.sort_by_key(|row| row.millis);
    let latest = rows.last()?;
    let at = latest.millis;
    let mut out = json!({"at":at/1000,"event_at":at as f64/1000.,"source":"codex-session","models":[],"plan":latest.plan});
    for row in rows.iter().rev().take_while(|r| r.plan == latest.plan) {
        for (key, window) in KEYS.into_iter().zip(&row.windows) {
            if out[key].is_null() {
                if let Some(value) = window {
                    out[key] = json!(value);
                    if row.millis != at {
                        out[key]["observed_at"] = json!(row.millis / 1000);
                    }
                }
            }
        }
        if KEYS.iter().all(|k| !out[*k].is_null()) {
            break;
        }
    }
    Some((at, out))
}
fn event(path: &Path) -> Option<(i64, V)> {
    let mut file = fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let mut best = None;
    // The usual case reads only 64 KiB. Stop at 4 MiB even on partial logs.
    for size in [65536, 4 * 1024 * 1024] {
        let start = len.saturating_sub(size);
        file.seek(SeekFrom::Start(start)).ok()?;
        let mut data = Vec::with_capacity(len.min(size) as usize);
        (&mut file).take(size).read_to_end(&mut data).ok()?;
        if let Some(record) = parse_events(&data) {
            let complete = KEYS.iter().all(|k| !record.1[*k].is_null());
            best = Some(record);
            if complete {
                break;
            }
        }
        if start == 0 {
            break;
        }
    }
    best
}
impl Profile {
    pub(super) fn current_rollout(&self, path: Option<&str>) -> Option<PathBuf> {
        let file = Path::new(path?).canonicalize().ok()?;
        let root = self.root.join("sessions").canonicalize().ok()?;
        (file.starts_with(root) && file.is_file() && file.extension().is_some_and(|x| x == "jsonl"))
            .then_some(file)
    }
    pub(super) fn codex(&self, current: Option<PathBuf>, full: bool) -> Option<V> {
        let sessions = self.root.join("sessions");
        if !full {
            return current.as_deref().and_then(event).map(|(_, v)| v);
        }
        let mut files = std::collections::BinaryHeap::new();
        for f in walkdir::WalkDir::new(&sessions)
            .max_depth(5)
            .into_iter()
            .filter_map(Result::ok)
            .filter(|f| {
                f.file_type().is_file()
                    && f.file_name().to_string_lossy().starts_with("rollout-")
                    && f.path().extension().is_some_and(|s| s == "jsonl")
            })
        {
            if let Some(time) = f.metadata().ok().and_then(|m| m.modified().ok()) {
                files.push(std::cmp::Reverse((time, f.into_path())));
                if files.len() > 5 {
                    files.pop();
                }
            }
        }
        files
            .iter()
            .map(|std::cmp::Reverse((_, p))| p)
            .filter(|p| Some(*p) != current.as_ref())
            .chain(current.iter())
            .filter_map(|p| event(p))
            .max_by_key(|x| x.0)
            .map(|(_, v)| v)
    }
}

pub(super) fn valid(v: &V, t: i64) -> bool {
    epoch(&v["at"]).is_some()
        && KEYS.iter().any(|k| !v[*k].is_null())
        && KEYS.iter().all(|key| {
            v[*key].is_null()
                || Measurement::aggregate(v, key).is_some_and(|m| m.at as i64 <= t + 5)
        })
}
pub(super) fn usable(v: &V, t: i64) -> bool {
    KEYS.iter()
        .any(|key| Measurement::aggregate(v, key).is_some_and(|m| m.live(t)))
}

// Repair only a damaged cache, or retain an already repaired sibling. Never
// combine arbitrary session logs or give a recovered reading the file's age.
pub(super) fn repair(prior: &V, new: &mut V, t: i64) {
    if prior["plan"] != new["plan"] {
        return;
    }
    let damaged = !valid(prior, t);
    for key in KEYS {
        let Some(old) = Measurement::aggregate(prior, key).filter(|m| m.live(t)) else {
            continue;
        };
        if !damaged && old.at <= prior["at"].as_f64().unwrap_or_default() {
            continue;
        }
        let incoming = Measurement::aggregate(new, key)
            .map(|m| m.at)
            .or_else(|| new["event_at"].as_f64());
        if incoming.is_none_or(|at| old.at > at) {
            new[key] = json!(old.window);
            new[key]["observed_at"] = json!(old.at);
        }
    }
}
