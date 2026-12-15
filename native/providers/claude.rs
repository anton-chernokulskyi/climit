// Scheduling is shared by the desktop, CLI and hooks under refresh.lock.
// Only accepted readings advance the quota clocks.
use super::diagnostics::Outcome;
use super::*;

pub(super) fn backoff(now: i64, header: Option<&str>, previous: u64) -> i64 {
    let count = previous.min(4) + 1;
    let floor = [300, 600, 1200, 1800, 3600][count as usize - 1];
    let delay = header
        .map(str::trim)
        .and_then(|v| {
            v.parse::<i64>().ok().or_else(|| {
                chrono::DateTime::parse_from_rfc2822(v)
                    .ok()
                    .map(|d| d.timestamp().saturating_sub(now))
            })
        })
        .unwrap_or(floor)
        .max(floor);
    // Keep even unusually long Retry-After deadlines representable in the UI.
    now.saturating_add(delay).min(253402300799)
}

fn recent(v: &V, t: i64, seconds: i64) -> bool {
    epoch(v).is_some_and(|at| (-5..seconds).contains(&(t - at)))
}

pub(super) fn next(meta: &V, usage: &V, cfg: &V, t: i64, hook: bool) -> i64 {
    if let Some(retry) = epoch(&meta["retry"]).filter(|r| *r > t) {
        return retry;
    }
    let checked = epoch(&meta["checked"])
        .filter(|at| *at <= t + 5)
        .unwrap_or(0);
    if meta["error"].is_string() {
        return checked + 300;
    }
    if epoch(&meta["retry"]).is_some() {
        return checked + 60;
    }
    let active = hook || recent(&meta["activity"], t, 900) || recent(&usage["status_at"], t, 900);
    let near = policy::near_threshold(cfg, usage, t);
    let interval = if near {
        120
    } else if active {
        300
    } else {
        900
    };
    // Status lines can omit a window and never supply model quotas. Do not
    // postpone refreshing those just because a sibling window was updated.
    let api = epoch(&usage["api_at"])
        .filter(|at| *at <= t + 5)
        .unwrap_or(0);
    let mut due = api + interval;
    let local = epoch(&usage["status_at"]).filter(|at| *at <= t + 5);
    if let Some(at) = local {
        let covers = Measurement::aggregate(usage, "seven_day")
            .is_some_and(|w| w.live(t) && w.at as i64 >= at)
            && Measurement::aggregate(usage, "five_hour")
                .is_none_or(|w| w.live(t) && w.at as i64 >= at);
        if covers {
            let priority_until = at + interval.min(300);
            let model_due = if usage["models"].as_array().is_some_and(|m| !m.is_empty()) {
                api + interval
            } else {
                api + 900
            };
            due = due.max(if api == 0 {
                priority_until.min(
                    epoch(&usage["first_status_at"])
                        .unwrap_or(at)
                        .saturating_add(900),
                )
            } else {
                priority_until.min(model_due)
            });
        }
    }
    for key in ["seven_day", "five_hour"] {
        if let Some(end) = epoch(&usage[key]["resets_at"]).filter(|end| *end > api) {
            due = due.min(end)
        }
    }
    due.max(checked + 60)
}

fn changed(old: &V, new: &V) -> bool {
    ["seven_day", "five_hour"].iter().any(|key| {
        let before = &old[*key]["used_percentage"];
        let after = &new[*key]["used_percentage"];
        before.is_number() && after.is_number() && before.as_f64() != after.as_f64()
    })
}

impl Profile {
    pub(super) fn refresh_claude(
        &self,
        meta: &V,
        cfg: &V,
        mode: Check,
        t: i64,
        locked: bool,
    ) -> Result<Refresh> {
        if let Some(retry) = epoch(&meta["retry"]).filter(|r| *r > t) {
            return Ok(Refresh::RateLimited(retry));
        }
        let old = read(&self.usage)
            .ok()
            .filter(|v| valid_cache(v, t))
            .unwrap_or_default();
        let cached = if mode == Check::Force {
            recent(&meta["checked"], t, 15)
        } else {
            t < next(meta, &old, cfg, t, mode == Check::Hook)
        };
        if locked
            && cached
            && mode == Check::Hook
            && !recent(&meta["activity"], t, 300)
            && meta.is_object()
        {
            // Remember activity across processes without writing on every tool call.
            let mut active = meta.clone();
            active["activity"] = json!(t);
            let _ = write(&self.dir.join("refresh.json"), &active);
        }
        if !locked || cached {
            if let Some(error) = meta["error"].as_str() {
                anyhow::bail!("{error}")
            }
            return Ok(if locked {
                Refresh::Cached
            } else {
                Refresh::Busy
            });
        }
        let mut outcome = Outcome::Login;
        let result = self.claude(t, meta["rate_limits"].as_u64().unwrap_or(0), &mut outcome);
        let done = now();
        let mut gate = json!({"checked":done});
        if recent(&meta["activity"], done, 900) {
            gate["activity"] = meta["activity"].clone()
        }
        if mode == Check::Hook {
            gate["activity"] = json!(done)
        }
        match &result {
            Ok(Refresh::RateLimited(retry)) => {
                gate["retry"] = json!(retry);
                gate["rate_limits"] = json!(meta["rate_limits"].as_u64().unwrap_or(0).min(4) + 1);
            }
            Ok(_) => {
                if read(&self.usage).is_ok_and(|new| changed(&old, &new)) {
                    gate["activity"] = json!(done)
                }
            }
            Err(_) => {
                gate["error"] = json!(match outcome {
                    Outcome::Login => "Sign in to Claude Code or use its status line".to_string(),
                    Outcome::Http(code) => format!("Claude usage HTTP {code}"),
                    _ => "Could not update Claude usage. Check the connection and try again."
                        .to_string(),
                });
            }
        }
        write(&self.dir.join("refresh.json"), &gate)?;
        diagnostics::record(self, done, outcome, cfg);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const T: i64 = 1_800_000_000;
    #[test]
    fn idle_active_near_and_changed_thresholds() {
        let c = Profile::defaults();
        let mut u = json!({"at":T,"api_at":T,"seven_day":{"used_percentage":42}});
        let gate = json!({"checked":T});
        assert_eq!(next(&gate, &u, &c, T, false), T + 900);
        assert_eq!(next(&gate, &u, &c, T, true), T + 300);
        assert_eq!(next(&json!({"activity":T}), &u, &c, T, false), T + 300);
        assert!(changed(&u, &json!({"seven_day":{"used_percentage":43}})));
        assert!(!changed(&u, &u));
        assert_eq!(
            next(&gate, &u, &json!({"stop":55,"warn_gap":10}), T, false),
            T + 120
        );
        u["five_hour"] = json!({"used_percentage":89});
        assert_eq!(next(&gate, &u, &c, T, false), T + 120);
        u["five_hour"] = json!({"used_percentage":2,"resets_at":T+150});
        assert_eq!(next(&gate, &u, &c, T, false), T + 150);
        u["models"] = json!([{"name":"Opus","used_percentage":82}]);
        assert_eq!(next(&gate, &u, &c, T, false), T + 120);
    }

    #[test]
    fn status_line_defers_only_covered_checks() {
        let c = Profile::defaults();
        let mut u = json!({"at":T,"api_at":T-400,"status_at":T,"seven_day":{"used_percentage":16}});
        let gate = json!({"checked":T-400});
        assert_eq!(next(&gate, &u, &c, T, false), T + 300);
        u["models"] = json!([{"name":"Opus","used_percentage":42}]);
        assert!(next(&gate, &u, &c, T, false) <= T);
        u["models"] = json!([]);
        u["five_hour"] = json!({"observed_at":T-400,"used_percentage":38});
        assert!(next(&gate, &u, &c, T, false) <= T);
        u["api_at"] = V::Null;
        u["five_hour"] = V::Null;
        u["first_status_at"] = json!(T - 890);
        assert_eq!(next(&gate, &u, &c, T, false), T + 10);
        assert_eq!(next(&json!({"retry":T+7200}), &u, &c, T, true), T + 7200);
    }
}
