//! Decisions for one pool. Only normalized windows enter the policy.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(crate) struct QuotaWindow {
    used_percentage: f64,
    resets_at: Option<i64>,
}
impl QuotaWindow {
    pub fn parse(raw: &V) -> Option<Self> {
        let used_percentage = raw["used_percentage"]
            .as_f64()
            .filter(|n| (0.0..=100.0).contains(n))?;
        let resets_at = epoch(&raw["resets_at"]);
        if !raw["resets_at"].is_null() && resets_at.is_none() {
            return None;
        }
        Some(Self {
            used_percentage,
            resets_at,
        })
    }
}

// The fallback time belongs to this source (aggregate, scoped API, or
// rollout event). Never replace an explicitly malformed clock with it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Measurement {
    pub window: QuotaWindow,
    pub at: f64,
}
impl Measurement {
    const MAX_AGE: i64 = 1800;
    pub fn read(raw: &V, fallback: &V) -> Option<Self> {
        let at = raw
            .get("observed_at")
            .unwrap_or(fallback)
            .as_f64()
            .filter(|n| *n > 0.)?;
        Some(Self {
            window: QuotaWindow::parse(raw)?,
            at,
        })
    }
    pub fn aggregate(raw: &V, key: &str) -> Option<Self> {
        Self::read(&raw[key], raw.get("event_at").unwrap_or(&raw["at"]))
    }
    fn unexpired(self, t: i64) -> bool {
        self.window.resets_at.is_none_or(|end| end > t)
    }
    pub fn live(self, t: i64) -> bool {
        self.unexpired(t) && (-5..=Self::MAX_AGE).contains(&(t - self.at as i64))
    }
}
impl std::ops::Deref for Measurement {
    type Target = QuotaWindow;
    fn deref(&self) -> &QuotaWindow {
        &self.window
    }
}
struct UsageSample {
    week: Option<Measurement>,
    short: Option<Measurement>,
    models: Vec<(String, Measurement)>,
    observed_at: Option<i64>,
    week_at: Option<i64>,
    stale: bool,
}
impl UsageSample {
    fn read(raw: &V, t: i64) -> Self {
        let models = raw["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| {
                let name = m["name"].as_str()?.trim();
                let reading = Measurement::read(m, &raw["api_at"])?;
                (!name.is_empty() && reading.live(t)).then(|| (name.to_owned(), reading))
            })
            .collect::<Vec<_>>();
        let [week, short] = ["seven_day", "five_hour"]
            .map(|k| Measurement::aggregate(raw, k).filter(|m| m.unexpired(t)));
        let newest = [week, short]
            .into_iter()
            .flatten()
            .filter(|m| m.live(t))
            .map(|m| m.at as i64)
            .max();
        let stale = raw["unavailable"] == true
            || (newest.is_none() && models.is_empty() && (week.is_some() || short.is_some()));
        // Keep stale values visible when the entire sample is informational.
        let visible = |m: &Measurement| stale || m.live(t);
        let week = week.filter(visible);
        Self {
            week,
            short: short.filter(visible),
            models,
            observed_at: newest.or_else(|| epoch(&raw["at"])),
            week_at: week.map(|m| m.at as i64),
            stale,
        }
    }
}
fn matches_model(id: &str, scope: &str) -> bool {
    let id = id.trim().to_ascii_lowercase();
    let id = id.strip_prefix("claude-").unwrap_or(&id);
    let name = scope.to_ascii_lowercase();
    id.strip_prefix(&name)
        .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with([' ', '-']))
}
struct Policy {
    stop: i64,
    warn: i64,
    handoff_at: Option<i64>,
    short_at: i64,
    daily_gap: i64,
    slack: i64,
    pace_stop: bool,
    pace_enabled: bool,
    guard: bool,
    warnings: bool,
    paused_until: Option<i64>,
}
impl Policy {
    fn read(c: &V, t: i64) -> Self {
        let stop = c["stop"].as_i64().unwrap_or(90);
        let gap = c["handoff"]["gap"].as_i64().unwrap_or(5);
        Self {
            stop,
            warn: (stop - c["warn_gap"].as_i64().unwrap_or(10)).max(0),
            handoff_at: (c["handoff"]["enabled"] != false).then_some((stop - gap).max(0)),
            short_at: c["handoff"]["five_hour_at"].as_i64().unwrap_or(90),
            daily_gap: c["handoff"]["daily_gap"].as_i64().unwrap_or(gap),
            slack: c["pace_slack"].as_i64().unwrap_or(5),
            pace_stop: c["pace"] == "stop",
            pace_enabled: matches!(c["pace"].as_str(), Some("warn" | "stop")),
            guard: c["enabled"] != false,
            warnings: c["warnings"] != false,
            paused_until: c["pause_until"].as_i64().filter(|p| *p > t),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Trigger {
    pub pool: String,
    pub reset: Option<i64>,
}
impl Trigger {
    fn new(name: &str, reset: Option<i64>) -> Self {
        Self {
            pool: name.to_owned(),
            reset,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Decision {
    #[serde(skip)]
    pub recovered: Vec<(&'static str, Trigger)>,
    pub blocked: bool,
    pub warning: Option<String>,
    pub warning_window: Option<Trigger>,
    pub handoffs: Vec<Trigger>,
    pub trigger: String,
    pub trigger_reset: Option<i64>,
    pub alert: String,
}
// Window signals describe measured thresholds, independent of which model
// a particular session can use. Only decide() authorizes a hook response.
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
enum Signal {
    Stop,
    Handoff,
    Warn,
}

impl Policy {
    fn weekly_handoff(&self, p: f64) -> bool {
        self.handoff_at.is_some_and(|at| p > 0. && p >= at as f64)
    }
    fn short_handoff(&self, p: f64) -> bool {
        self.handoff_at.is_some() && self.short_at > 0 && p >= self.short_at as f64
    }
    fn weekly_warning(&self, p: f64) -> bool {
        p > 0. && p >= self.warn as f64
    }
    fn weekly_stop(&self, p: f64) -> bool {
        p >= self.stop as f64
    }
    fn signal(&self, p: f64, short: bool) -> Option<Signal> {
        if short {
            self.short_handoff(p).then_some(Signal::Handoff)
        } else if self.weekly_stop(p) {
            Some(Signal::Stop)
        } else if self.weekly_handoff(p) {
            Some(Signal::Handoff)
        } else {
            (self.warnings && self.weekly_warning(p)).then_some(Signal::Warn)
        }
    }

    fn decide(
        &self,
        u: &UsageSample,
        t: i64,
        model: &str,
    ) -> (Decision, Option<f64>, V, Option<f64>) {
        let used = u.week.map(|w| w.used_percentage);
        let mut effective = used;
        let mut weekly = Trigger::new("weekly", u.week.and_then(|w| w.resets_at));
        for (name, m) in &u.models {
            if matches_model(model, name) && effective.is_none_or(|n| m.used_percentage > n) {
                effective = Some(m.used_percentage);
                weekly = Trigger::new(name, m.resets_at);
            }
        }
        let mut budget = V::Null;
        let mut over = false;
        let mut forecast = None;
        let mut daily_due = false;
        if let Some(QuotaWindow {
            used_percentage: p,
            resets_at: Some(end),
        }) = u.week.map(|m| m.window)
        {
            let start = end - 604800;
            let day = ((t - start) / 86400 + 1).clamp(1, 7);
            let limit = day as f64 * 100. / 7.;
            let ceiling = limit + self.slack as f64;
            over = p > ceiling && self.pace_enabled;
            daily_due = self.pace_stop
                && p > 0.
                && p >= ceiling - self.daily_gap as f64
                && ceiling < self.stop as f64;
            budget = json!({"day":day,"percent":limit,"next_day":start+day*86400,"mode":if self.pace_stop{"stop"}else if self.pace_enabled{"warn"}else{"off"},"slack":self.slack});
            if let Some(elapsed) = u.week_at.map(|n| n - start).filter(|n| *n >= 3600) {
                forecast = Some(p * 604800. / elapsed as f64)
            }
        }
        let daily = Trigger::new("daily", epoch(&budget["next_day"]));
        let stale = u.stale;
        let stop = effective.is_some_and(|p| self.weekly_stop(p));
        let daily_stop = over && self.pace_stop && !stop;
        let active = !stale && self.paused_until.is_none();
        let blocked = active && self.guard && (stop || daily_stop);
        let mut handoffs = Vec::new();
        if self.handoff_at.is_some() && active && !blocked {
            if effective.is_some_and(|p| self.weekly_handoff(p)) {
                handoffs.push(weekly.clone())
            }
            if daily_due {
                handoffs.push(daily.clone())
            }
            if let Some(w) = u.short.filter(|w| self.short_handoff(w.used_percentage)) {
                handoffs.push(Trigger::new("five_hour", w.resets_at))
            }
        }
        let level = if effective.is_some_and(|p| self.weekly_warning(p)) {
            Some("warn")
        } else if over {
            Some("pace")
        } else {
            None
        };
        let alert = if stale {
            "stale"
        } else if stop {
            "stop"
        } else if daily_stop {
            "pacestop"
        } else if !handoffs.is_empty() {
            "handoff"
        } else if let Some(l) = level {
            l
        } else if effective.is_some() {
            "ok"
        } else {
            "unknown"
        };
        let warning = level.filter(|_| active && !blocked && self.warnings);
        let warning_window = warning.map(|l| {
            if l == "pace" {
                daily.clone()
            } else {
                weekly.clone()
            }
        });
        // Absence of an event (blocked, disabled, missing data) is not
        // evidence of recovery. Only a measured drop rearms a threshold.
        let mut recovered = Vec::new();
        if let Some(p) = effective.filter(|_| active) {
            if p < self.stop as f64 {
                recovered.push(("on_stop", weekly.clone()));
            }
            if p == 0. || p < self.warn as f64 {
                recovered.push(("on_warning", weekly.clone()));
            }
            if self.handoff_at.is_some_and(|at| p < at as f64 || p == 0.) {
                recovered.push(("on_handoff", weekly.clone()));
            }
        }
        if let Some(w) = u
            .short
            .filter(|w| active && w.used_percentage < self.short_at as f64)
        {
            recovered.push(("on_handoff", Trigger::new("five_hour", w.resets_at)));
        }
        let trigger = handoffs
            .first()
            .cloned()
            .unwrap_or(if daily_stop || alert == "pace" {
                daily
            } else {
                weekly
            });
        (
            Decision {
                recovered,
                blocked,
                warning: warning.map(str::to_owned),
                warning_window,
                handoffs,
                trigger: trigger.pool,
                trigger_reset: trigger.reset,
                alert: alert.into(),
            },
            effective,
            budget,
            forecast,
        )
    }
}

// Poll more often within five percentage points of a configured threshold.
// This hint never changes enforcement or the lifetime of a reading.
pub(super) fn near_threshold(c: &V, raw: &V, t: i64) -> bool {
    let p = Policy::read(c, t);
    let u = UsageSample::read(raw, t);
    let near = |used: f64, limit: i64| used > 0. && used + 5. >= limit as f64;
    let weekly = |used| {
        (p.guard && near(used, p.stop))
            || (p.warnings && near(used, p.warn))
            || p.handoff_at.is_some_and(|at| near(used, at))
    };
    u.week.is_some_and(|w| weekly(w.used_percentage))
        || u.models.iter().any(|(_, m)| weekly(m.used_percentage))
        || (p.handoff_at.is_some()
            && p.short_at > 0
            && u.short.is_some_and(|w| near(w.used_percentage, p.short_at)))
}

pub(super) fn evaluate(name: &str, c: &V, raw: &V, t: i64, model: &str) -> (V, Decision) {
    let policy = Policy::read(c, t);
    let sample = UsageSample::read(raw, t);
    let (decision, effective, budget, forecast) = policy.decide(&sample, t, model);
    let state = if policy.paused_until.is_some() {
        "paused"
    } else if !policy.guard && decision.alert != "stale" {
        "off"
    } else {
        &decision.alert
    };
    let reading = |window: Measurement, short| {
        let mut value = json!(window.window);
        value["observed_at"] = json!(window.at);
        if !sample.stale && policy.paused_until.is_none() {
            if let Some(signal) = policy.signal(window.used_percentage, short) {
                value["signal"] = json!(signal);
            }
        }
        value
    };
    let models: Vec<_> = sample
        .models
        .iter()
        .map(|(name, w)| {
            let mut value = reading(*w, false);
            value["name"] = json!(name);
            value
        })
        .collect();
    let deadline = sample
        .week
        .iter()
        .chain(sample.short.iter())
        .chain(sample.models.iter().map(|(_, m)| m))
        .flat_map(|m| {
            [
                m.resets_at,
                (m.at as i64).checked_add(Measurement::MAX_AGE + 1),
            ]
        })
        .chain([policy.paused_until, epoch(&budget["next_day"])])
        .flatten()
        .filter(|end| *end > t)
        .min();
    let mut result = json!({
        "valid_until":deadline,
        "product":name,"version":VERSION,"state":state,"handoff_due":!decision.handoffs.is_empty(),
        "handoff_at":policy.handoff_at,
        "five_hour_handoff_at":policy.handoff_at.and_then(|_| (policy.short_at > 0).then_some(policy.short_at)),
        "week":sample.week.map(|w| reading(w,false)),"five_hour":sample.short.map(|w| reading(w,true)),"effective":effective,
        "models":models,"stop":policy.stop,"warn_at":policy.warn,"paused_until":policy.paused_until,
        "notify":c["notify"],"budget":budget,"updated_at":sample.observed_at,"source":raw["source"].as_str(),"forecast":forecast
    });
    result
        .as_object_mut()
        .unwrap()
        .extend(json!(decision).as_object().unwrap().clone());
    (result, decision)
}

// Reuse the policy at a clock boundary without refreshing providers, writing
// history or treating a cached value as a new observation.
pub fn recheck_snapshot(s: &mut V, t: i64) {
    fn recheck(pool: &mut V, c: &V, t: i64) {
        if !epoch(&pool["valid_until"]).is_some_and(|end| end <= t) {
            return;
        }
        let raw = json!({"seven_day":pool["week"],"five_hour":pool["five_hour"],
            "models":pool["models"],"at":pool["updated_at"],"source":pool["source"],
            "unavailable":pool["alert"]=="stale"});
        let (next, _) = evaluate(pool["product"].as_str().unwrap_or_default(), c, &raw, t, "");
        pool.as_object_mut()
            .unwrap()
            .extend(next.as_object().unwrap().clone());
    }
    let c = s["settings"].clone();
    recheck(s, &c, t);
    if let Some(groups) = s.get_mut("groups").and_then(V::as_array_mut) {
        for g in groups {
            recheck(g, &c, t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_rechecks_independent_clocks_without_refreshing_readings() {
        let t = 100000;
        let raw = json!({"at":t,"api_at":t,"seven_day":{"used_percentage":94,"resets_at":t+5},
            "five_hour":{"used_percentage":97,"observed_at":t-1794},"models":[{"name":"Fable","used_percentage":98,"resets_at":t+6}]});
        let c = json!({"pause_until":t+2});
        let mut s = evaluate("claude", &c, &raw, t, "").0;
        s["settings"] = c;
        assert_eq!(s["valid_until"], t + 2);
        recheck_snapshot(&mut s, t + 2);
        assert_eq!(s["blocked"], true);
        assert_eq!(s["valid_until"], t + 5);
        recheck_snapshot(&mut s, t + 5);
        assert!(s["week"].is_null());
        assert_eq!(s["blocked"], false);
        assert_eq!(s["handoffs"][0]["pool"], "five_hour");
        recheck_snapshot(&mut s, t + 6);
        assert_eq!(s["models"], json!([]));
        recheck_snapshot(&mut s, t + 7);
        assert_eq!(s["state"], "stale");
        assert!(s["valid_until"].is_null());
    }
    #[test]
    fn window_signals_do_not_change_session_enforcement() {
        let t = 100000;
        let raw = json!({"at":t,"api_at":t,"seven_day":{"used_percentage":89.6},
            "five_hour":{"used_percentage":100},
            "models":[{"name":"Fable","used_percentage":96},{"name":"Sonnet","used_percentage":81}]});
        let (s, decision) = evaluate("claude", &json!({}), &raw, t, "");
        assert!(!decision.blocked);
        assert_eq!(s["week"]["signal"], "handoff");
        assert_eq!(s["five_hour"]["signal"], "handoff");
        assert_eq!(s["models"][0]["signal"], "stop");
        assert_eq!(s["models"][1]["signal"], "warn");
        assert!(
            evaluate("claude", &json!({}), &raw, t, "claude-fable-1")
                .1
                .blocked
        );
        assert!(
            !evaluate("claude", &json!({}), &raw, t, "claude-sonnet-4")
                .1
                .blocked
        );
        for (cfg, now) in [(json!({"pause_until":t+5}), t), (json!({}), t + 1801)] {
            let (s, d) = evaluate("claude", &cfg, &raw, now, "Fable");
            assert!(
                !d.blocked && s["week"]["signal"].is_null() && s["models"][0]["signal"].is_null()
            );
        }
        let (s, _) = evaluate(
            "claude",
            &json!({"warnings":false,"handoff":{"enabled":false}}),
            &raw,
            t,
            "",
        );
        assert!(s["week"]["signal"].is_null() && s["five_hour"]["signal"].is_null());
    }

    #[test]
    fn only_a_live_week_can_stop_regardless_of_other_clocks() {
        let t = 100000;
        for outer in [t - 1900, t] {
            for age in [0, 1799, 1800, 1801, 1900] {
                for pct in [5, 97] {
                    for short in [
                        V::Null,
                        json!({"used_percentage":99,"observed_at":t}),
                        json!({"used_percentage":"oops"}),
                    ] {
                        let raw = json!({"at":outer,"seven_day":{"observed_at":t-age,"used_percentage":pct},"five_hour":short});
                        let (_, decision) = evaluate("codex", &json!({}), &raw, t, "");
                        assert_eq!(decision.blocked, age <= 1800 && pct >= 90, "{raw}");
                    }
                }
            }
        }
    }
}
