//! Antigravity App and CLI share hooks and quota pools. Only agy handles auth.
use super::*;

use std::process::{Command, Stdio};

pub const AGY: &str = "antigravity";

pub fn executable() -> Result<PathBuf> {
    if let Some(path) = env::var_os("CLIMIT_AGY_BIN") {
        let p = PathBuf::from(path);
        ensure!(
            p.is_absolute() && p.is_file(),
            "CLIMIT_AGY_BIN must point to the agy executable"
        );
        return Ok(p);
    }
    let bin = if cfg!(windows) { "agy.exe" } else { "agy" };
    let mut dirs = vec![dirs::home_dir().context("Home missing")?.join(".local/bin")];
    dirs.extend(
        env::split_paths(&env::var_os("PATH").unwrap_or_default()).filter(|p| p.is_absolute()),
    );
    dirs.into_iter()
        .map(|d| d.join(bin))
        .find(|p| p.is_file())
        .context("Install agy or set CLIMIT_AGY_BIN")
}

fn query() -> Result<V> {
    let mut cmd = Command::new(executable()?);
    cmd.args(["usage", "--json"])
        .current_dir(dirs::home_dir().context("Home missing")?);
    let bytes = process::run(cmd, Stdio::null(), 8000, 2 * 1024 * 1024)
        .context("agy usage failed. Check agy login and network")?;
    Ok(serde_json::from_slice(&bytes)?)
}
// Normalize before display truncation so 0.34 remaining yields exactly 66% used.
fn used_percentage(bucket: &V) -> Option<f64> {
    bucket["remaining_fraction"]
        .as_f64()
        .filter(|f| (0.0..=1.0).contains(f))
        .map(|f| ((1. - f) * 100_000_000.).round() / 1_000_000.)
}

fn parse(input: &V, t: i64) -> Result<V> {
    ensure!(input["status"] == "SUCCESS", "agy usage failed");
    let raw = input["command"]["data"]["groups"]
        .as_array()
        .context("Unexpected agy usage format")?;
    ensure!(!raw.is_empty(), "No Antigravity quota groups available");
    let mut groups = Vec::new();
    for g in raw {
        let name = g["name"].as_str().unwrap_or("Unknown");
        let mut group = json!({"name":name,"id":null,"at":t,"source":"agy","buckets":[]});
        let mut pool = None;
        let mut ambiguous = false;
        for b in g["buckets"].as_array().into_iter().flatten() {
            let window = match b["window"].as_str() {
                Some("weekly") => "seven_day",
                Some("5h") => "five_hour",
                _ => continue,
            };
            let id = b["id"].as_str().unwrap_or_default();
            let reset = b["reset_time"]
                .as_str()
                .and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
                .map(|v| v.timestamp())
                .or_else(|| {
                    b["reset_in_seconds"]
                        .as_i64()
                        .and_then(|s| t.checked_add(s))
                });
            let mut bucket = json!({"id":id,"window":b["window"],"resets_at":reset,"remaining_amount":b["remaining_amount"],"disabled":b["disabled"]==true});
            if b["disabled"] != true {
                if let Some(pct) = used_percentage(b) {
                    let suffix = if window == "seven_day" {
                        "-weekly"
                    } else {
                        "-5h"
                    };
                    let prefix = id.strip_suffix(suffix).filter(|v| !v.is_empty());
                    if let Some(p) = prefix {
                        ambiguous |= pool.is_some_and(|old| old != p);
                        pool = Some(p);
                    } else {
                        ambiguous = true;
                    }
                    ambiguous |= !group[window].is_null();
                    group[window] = json!({"used_percentage":pct,"resets_at":reset});
                    bucket["used_percentage"] = json!(pct);
                }
            }
            group["buckets"].as_array_mut().unwrap().push(bucket);
        }
        if ambiguous {
            group["id"] = V::Null;
            group["unavailable"] = json!(true);
            group["error"] = json!("Ambiguous quota buckets");
            group["seven_day"] = V::Null;
            group["five_hour"] = V::Null;
        } else if let Some(id) = pool {
            group["id"] = json!(id);
        }
        groups.push(group)
    }
    Ok(json!({"at":t,"source":"agy","groups":groups}))
}
fn family(model: &str) -> Option<&'static str> {
    let mut selected = None;
    for token in model
        .to_ascii_lowercase()
        .split(|c: char| !c.is_alphanumeric())
    {
        let pool = match token {
            "claude" | "anthropic" | "gpt" => "3p",
            "gemini" | "orchestrator" => "gemini",
            _ => continue,
        };
        if selected.is_some_and(|old| old != pool) {
            return None;
        }
        selected = Some(pool);
    }
    selected
}
impl Profile {
    pub(super) fn refresh_agy(&self, t: i64) -> Result<()> {
        let path = self.dir.join("refresh.json");
        match query().and_then(|v| parse(&v, t)) {
            Ok(data) => {
                self.recoverable_usage()?;
                write(&self.usage, &data)?;
                write(&path, &json!({"checked":t}))
            }
            Err(e) => {
                write(&path, &json!({"checked":t,"error":e.to_string()}))?;
                Err(e)
            }
        }
    }
    pub(super) fn agy_snapshot(
        &self,
        u: &V,
        c: &V,
        t: i64,
        model: &str,
        error: Option<String>,
        history: bool,
    ) -> (V, Decision) {
        let mut groups = vec![];
        for g in u["groups"].as_array().into_iter().flatten() {
            let (mut s, decision) = if error.is_some() {
                let mut unavailable = g.clone();
                if !unavailable.is_object() {
                    continue;
                }
                unavailable["unavailable"] = json!(true);
                evaluate(AGY, c, &unavailable, t, "")
            } else {
                evaluate(AGY, c, g, t, "")
            };
            for key in ["name", "id", "buckets", "error"] {
                s[key] = g[key].clone()
            }
            if s["error"].is_null() {
                s["error"] = json!(error.as_deref());
            }
            // Older caches used the display name for count-only groups.
            if g["seven_day"].is_null() && g["five_hour"].is_null() {
                s["id"] = V::Null;
            }
            let id = s["id"].as_str().unwrap_or_default();
            if history
                && !id.is_empty()
                && id.len() < 64
                && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            {
                match self.history(g, &s, t, &format!("history-{id}.json")) {
                    Ok(rows) => s["history"] = V::Array(rows),
                    Err(e) => s["history_error"] = json!(e.to_string()),
                }
            }
            groups.push((s, decision))
        }
        // For overview use one coherent pool. Unknown model IDs must not inherit another pool's stop.
        let selected = if model.is_empty() {
            groups.iter().max_by(|(a, _), (b, _)| {
                let used = |x: &V| x["week"]["used_percentage"].as_f64().unwrap_or(-1.);
                used(a)
                    .total_cmp(&used(b))
                    .then_with(|| (a["id"] == "gemini").cmp(&(b["id"] == "gemini")))
            })
        } else {
            family(model).and_then(|id| {
                let mut matching = groups.iter().filter(|(g, _)| {
                    g["id"] == id && (!g["week"].is_null() || !g["five_hour"].is_null())
                });
                let first = matching.next()?;
                matching.next().is_none().then_some(first)
            })
        };
        let (mut s, decision) = selected
            .map(|(group, decision)| {
                (
                    V::Object(
                        group
                            .as_object()
                            .unwrap()
                            .iter()
                            .filter(|(k, _)| *k != "history")
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect(),
                    ),
                    decision.clone(),
                )
            })
            .unwrap_or_else(|| evaluate(AGY, c, &V::Null, t, ""));
        s["settings"] = c.clone();
        s["groups"] = V::Array(groups.into_iter().map(|(g, _)| g).collect());
        s["error"] = json!(error);
        (s, decision)
    }
    pub(super) fn agy_line(&self, input: &V) -> Result<String> {
        let model = input["model"]["id"]
            .as_str()
            .or(input["model"]["display_name"].as_str())
            .unwrap_or("");
        let mut parts = vec![];
        if let Some(quota) = input["quota"].as_object() {
            for (id, b) in quota {
                if family(model).is_some_and(|group| {
                    id.starts_with("gemini-") && group != "gemini"
                        || id.starts_with("3p-") && group != "3p"
                }) {
                    continue;
                }

                if b["disabled"] == true {
                    continue;
                }
                if let Some(pct) = used_percentage(b) {
                    parts.push(format!("{id} {}", usage_percent(pct)))
                } else if let Some(n) = b["remaining_amount"].as_u64() {
                    parts.push(format!("{id} {n} left"))
                }
            }
        }
        if parts.is_empty() {
            let (s, _) = self.agy_snapshot(
                &read(&self.usage)?,
                &self.config()?,
                now(),
                model,
                None,
                false,
            );
            if s["state"] == "stale" {
                return Ok("Antigravity · quota outdated".into());
            }
            for (label, k) in [("week", "week"), ("5h", "five_hour")] {
                if let Some(v) = s[k]["used_percentage"].as_f64() {
                    parts.push(format!("{label} {}", usage_percent(v)))
                }
            }
        }
        if parts.is_empty() {
            return Ok("Antigravity · quota unavailable".into());
        }
        Ok(format!(
            "Used · {} · stop {}%",
            parts.join(" · "),
            self.config()?["stop"]
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn groups_and_reset() {
        let data = json!({"status":"SUCCESS","command":{"data":{"groups":[
        {"name":"Gemini Models","buckets":[{"id":"gemini-weekly","window":"weekly","remaining_fraction":0.425,"reset_time":"2027-01-01T00:00:00Z"},{"id":"gemini-5h","window":"5h","remaining_fraction":0,"reset_in_seconds":90}]},
        {"name":"Claude and GPT models","buckets":[{"id":"3p-weekly","window":"weekly","remaining_fraction":1}]}
        ]}}});
        let u = parse(&data, 1000).unwrap();
        let a = &u["groups"][0];
        let b = &u["groups"][1];
        assert_eq!(a["id"], "gemini");
        assert_eq!(a["seven_day"]["used_percentage"], 57.5);
        assert_eq!(a["seven_day"]["resets_at"], 1798761600);
        assert_eq!(a["five_hour"]["resets_at"], 1090);
        assert_eq!(a["five_hour"]["used_percentage"], 100.);
        assert_eq!(b["id"], "3p");
        assert_eq!(b["seven_day"]["used_percentage"], 0.);
        assert!(b["seven_day"]["resets_at"].is_null());
    }
    #[test]
    fn bucket_order_never_overrides_the_pool() {
        let weekly = json!({"window":"weekly","id":"gemini-weekly","remaining_fraction":0.02});
        for (extra, conflict) in [
            (
                json!({"id":"count-5h","window":"5h","remaining_amount":5}),
                false,
            ),
            (
                json!({"id":"3p-5h","window":"5h","remaining_fraction":0.2,"disabled":true}),
                false,
            ),
            (
                json!({"id":"3p-5h","window":"5h","remaining_fraction":0.2}),
                true,
            ),
        ] {
            for buckets in [[&weekly, &extra], [&extra, &weekly]] {
                let input =
                    json!({"status":"SUCCESS","command":{"data":{"groups":[{"buckets":buckets}]}}});
                let result = parse(&input, 1000).unwrap();
                let g = &result["groups"][0];
                if conflict {
                    assert!(g["id"].is_null() && g["seven_day"].is_null());
                } else {
                    assert_eq!(g["id"], "gemini");
                    assert_eq!(g["seven_day"]["used_percentage"], 98.);
                }
            }
        }
    }
    #[test]
    fn no_invented_percentages() {
        for bucket in [
            json!({"remaining_amount":0}),
            json!({"disabled":true,"remaining_fraction":0}),
            json!({}),
            json!({"remaining_fraction":1.1}),
        ] {
            let mut b = bucket;
            b["window"] = json!("weekly");
            let d = json!({"status":"SUCCESS","command":{"data":{"groups":[{"name":"Info","buckets":[b]}]}}});
            assert!(parse(&d, 10).unwrap()["groups"][0]["seven_day"].is_null())
        }
        assert!(parse(&json!({"status":"ERROR"}), 10).is_err());
        assert!(parse(
            &json!({"status":"SUCCESS","command":{"data":{"groups":[]}}}),
            10
        )
        .is_err());
    }
}
