use super::*;
use handoff::SessionIdentity;
use policy::QuotaWindow;

fn model_name(value: &V) -> &str {
    [value, &value["display_name"], &value["id"]]
        .into_iter()
        .filter_map(V::as_str)
        .map(str::trim)
        .find(|s| !s.is_empty())
        .unwrap_or("")
}
impl Profile {
    pub fn statusline(&self, input: &V) -> Result<String> {
        if self.name == AGY {
            return self.agy_line(input);
        }
        let config = self.config()?;
        let model = model_name(&input["model"]);
        if let Some(sid) = SessionIdentity::from_input(input)
            .ok()
            .and_then(|id| id.fingerprint)
            .filter(|_| input.get("model").is_some())
        {
            // An explicit reset invalidates the previous model for this session.
            atomic(&self.dir.join(format!("model-{sid}")), model.as_bytes())?
        }
        if QuotaWindow::parse(&input["rate_limits"]["seven_day"]).is_some() {
            let _guard = self.lock("usage.lock")?;
            let mut u = self.recoverable_usage()?;
            ensure!(u.is_object(), "Invalid usage");
            for key in ["seven_day", "five_hour"] {
                u[key] = json!(QuotaWindow::parse(&input["rate_limits"][key]))
            }
            // The status line supplies aggregate windows only. Do not refresh
            // the age of older model-specific percentages from the API.
            if epoch(&u["api_at"]).is_none_or(|t| now().abs_diff(t) > 1800) {
                u["models"] = json!([]);
            }
            u["at"] = json!(now());
            u["source"] = json!("statusline");
            write(&self.usage, &u)?;
        }
        let (s, _) = super::evaluate(self.name, &config, &read(&self.usage)?, now(), model);
        let mut parts = vec![];
        if !model.is_empty() {
            parts.push(model.to_string())
        }
        for (label, v) in [
            ("ctx", &input["context_window"]["used_percentage"]),
            ("week", &s["week"]["used_percentage"]),
            ("budget", &s["budget"]["percent"]),
            ("stop", &s["stop"]),
            ("5h", &s["five_hour"]["used_percentage"]),
        ] {
            if let Some(p) = v.as_f64() {
                parts.push(format!("{label} {p:.0}%"))
            }
        }
        Ok(parts.join(" · "))
    }
    pub fn hook(&self, input: &V) -> Result<V> {
        let agy = self.name == AGY;
        let identity = SessionIdentity::from_input(input);
        let sid = identity
            .as_ref()
            .ok()
            .and_then(|v| v.fingerprint.as_deref());
        let c = self.read_config(true)?;
        if agy && input["hookEventName"] == "PreToolUse" {
            return Ok(json!({"decision":"allow"}));
        }
        let saved = sid
            .as_ref()
            .filter(|_| self.name == "claude" && input["model"].is_null())
            .and_then(|id| {
                let path = self.dir.join(format!("model-{id}"));
                let age = path
                    .symlink_metadata()
                    .ok()?
                    .modified()
                    .ok()?
                    .elapsed()
                    .ok()?;
                if age.as_secs() > 1800 {
                    return None;
                }
                fs::read_to_string(path).ok()
            })
            .unwrap_or_default();
        let (s, decision) = self.measure_with_config(
            if agy {
                input["modelName"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("unknown")
            } else {
                match &input["model"] {
                    V::Null => &saved,
                    value => model_name(value),
                }
            },
            input["transcript_path"].as_str(),
            false,
            false,
            c,
        )?;

        if decision.blocked {
            let reason = if decision.alert == "stop" {
                "weekly threshold"
            } else {
                "daily budget"
            };
            let response = if agy {
                let msg = format!(
                    "Climit: {} {reason} reached. Adjust the guard or wait for reset.",
                    s["name"].as_str().unwrap_or("Antigravity")
                );
                json!({"terminationBehavior":"terminate","injectSteps":[{"errorMessage":{"userMessage":msg}}]})
            } else {
                deny(&format!("{} {reason} reached.", self.name))
            };
            // No optional operation can replace the decision or hold the hook
            // past its deadline. A failed worker closes the channel.
            let profile = self.clone();
            let (done, wait) = std::sync::mpsc::channel();
            if std::thread::Builder::new()
                .spawn(move || {
                    if let Err(e) =
                        identity.and_then(|id| handoff::observe(&profile, id, &s, &decision))
                    {
                        eprintln!("climit event: {e}");
                    }
                    let _ = done.send(());
                })
                .is_ok()
            {
                let _ = wait.recv_timeout(std::time::Duration::from_millis(1200));
            }
            return Ok(response);
        }
        let delivery = identity
            .and_then(|id| handoff::observe(self, id, &s, &decision))
            .unwrap_or_else(|e| {
                eprintln!("climit handoff: {e}");
                handoff::Delivery {
                    warn: true,
                    prompt: None,
                }
            });
        let mut messages = vec![];
        if delivery.warn {
            if let Some(level) = decision.warning {
                messages.push(
                    if level == "warn" {
                        "Near the weekly usage threshold."
                    } else {
                        "Ahead of daily budget."
                    }
                    .to_owned(),
                );
            }
        }
        if let Some(msg) = delivery.prompt {
            messages.push(msg);
        }
        if messages.is_empty() {
            return Ok(V::Null);
        }
        let msg = messages.join("\n");
        if agy {
            Ok(json!({"injectSteps":[{"systemMessage":{"systemMessage":msg}}]}))
        } else {
            Ok(json!({"hookSpecificOutput":{"hookEventName":"PreToolUse","additionalContext":msg}}))
        }
    }
}
fn deny(reason: &str) -> V {
    json!({"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":reason}})
}
