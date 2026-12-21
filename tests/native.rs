use climit::now;
use serde_json::{json, Value as V};
use std::{
    fs,
    io::Seek,
    process::{Command, Stdio},
};
struct Env(tempfile::TempDir);
impl Env {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }
    fn output(&self, args: &str, input: V) -> std::process::Output {
        // Commands that never read stdin can exit before a pipe is written.
        let mut stdin = tempfile::tempfile().unwrap();
        serde_json::to_writer(&mut stdin, &input).unwrap();
        stdin.rewind().unwrap();
        let c = Command::new(env!("CARGO_BIN_EXE_climit"))
            .args(args.split_whitespace())
            .current_dir(self.0.path())
            .env("CLIMIT_HOME", self.0.path().join("store"))
            .env("CLIMIT_GEMINI_HOME", self.0.path().join("gemini"))
            .env("CLIMIT_AGY_BIN", self.0.path().join("missing"))
            .env("CODEX_HOME", self.0.path().join("codex with spaces"))
            .env("CLAUDE_CONFIG_DIR", self.0.path().join("claude"))
            .env_remove("CLIMIT_SESSION_ID")
            .env_remove("CLAUDE_USAGE_GUARD_CONFIG")
            .stdin(Stdio::from(stdin))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        c.wait_with_output().unwrap()
    }
    fn fails(&self, args: &str) -> String {
        let o = self.output(args, json!({}));
        assert!(!o.status.success(), "{args} unexpectedly succeeded");
        String::from_utf8(o.stderr).unwrap()
    }
    fn run(&self, args: &str, input: V) -> String {
        let o = self.output(args, input);
        assert!(
            o.status.success(),
            "{args} {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8(o.stdout).unwrap()
    }
    fn cmd(&self, s: &str) -> String {
        self.run(s, json!({}))
    }
    fn get(&self) -> V {
        serde_json::from_str(&self.cmd("codex json")).unwrap()
    }
    fn event(&self, name: &str, age: i64, p: u32) {
        let sessions = self.0.path().join("codex with spaces/sessions/2026/01/01");
        fs::create_dir_all(&sessions).unwrap();
        let line = json!({"timestamp":chrono::DateTime::from_timestamp(now()-age,0).unwrap().to_rfc3339(),"payload":{"rate_limits":{"limit_id":"codex","primary":{"window_minutes":10080,"used_percent":p,"resets_at":now()+518400},"secondary":{"window_minutes":300,"used_percent":10,"resets_in_seconds":3600}}}});
        fs::write(
            sessions.join(format!("rollout-{name}.jsonl")),
            format!("{line}\n{{partial"),
        )
        .unwrap()
    }
}
#[test]
fn version() {
    assert_eq!(
        Env::new().cmd("version").trim(),
        format!("climit {}", include_str!("../VERSION").trim())
    )
}
#[test]
fn sessions() {
    let e = Env::new();
    e.event("new", 0, 95);
    e.event("old", 50, 2);
    let s = e.get();
    assert_eq!(s["state"], "stop");
    assert_eq!(s["five_hour"]["used_percentage"], 10.);
    assert_eq!(
        serde_json::from_str::<Vec<V>>(&e.cmd("codex history"))
            .unwrap()
            .len(),
        1
    );
    assert!(s["forecast"].as_f64().unwrap() > 100.);
    assert!(e.cmd("codex hook").contains("deny"));
}
#[test]
fn age() {
    let e = Env::new();
    e.event("old", 1900, 98);
    assert_eq!(e.get()["state"], "stale");
    assert!(e.cmd("codex hook").is_empty())
}
#[test]
fn usage_pacing_is_opt_in_and_reset_preserves_weekly_enforcement() {
    let e = Env::new();
    e.event("a", 0, 52);
    let initial = e.get();
    assert_eq!(initial["settings"]["pace"], "off");
    assert_eq!(initial["budget"]["mode"], "off");
    assert_eq!(initial["state"], "ok");
    assert!(e.hook("default").is_empty());

    e.cmd("codex pace warn");
    e.cmd("codex pace slack 6");
    assert_eq!(e.get()["state"], "pace");
    assert!(e.hook("warn").contains("ahead of your weekly pace"));
    e.cmd("codex pace stop");
    assert!(e.hook("stop").contains("deny"));

    let response: V = serde_json::from_str(&e.run(
        "desktop-bridge",
        json!({"op":"change","name":"codex","key":"defaults","value":true}),
    ))
    .unwrap();
    assert!(response.get("error").is_none());
    assert_eq!(e.get()["settings"]["pace"], "off");
    assert!(e.hook("reset").is_empty());
    e.cmd("codex 50");
    assert!(e.hook("weekly").contains("deny"));
}

#[test]
fn guards() {
    let e = Env::new();
    e.event("a", 0, 52);
    e.cmd("codex pace stop");
    assert_eq!(e.get()["state"], "pacestop");
    e.cmd("codex pause 30m");
    assert_eq!(e.get()["state"], "paused");
    e.cmd("codex resume");
    e.cmd("codex off");
    assert_eq!(e.get()["state"], "off");
    e.cmd("codex on");
    e.cmd("codex pace off");
    e.cmd("codex 60");
    assert_eq!(e.get()["state"], "warn");
    assert!(e.hook("same").contains("additionalContext"));
    assert!(e.hook("same").is_empty());
}
#[test]
fn integrations() {
    let e = Env::new();
    let d = e.0.path().join("codex with spaces");
    fs::create_dir_all(&d).unwrap();
    let toml = d.join("config.toml");
    fs::write(&toml, "[tui] # mine\ntheme='blue'\n").unwrap();
    let hooks = d.join("hooks.json");
    fs::write(
        &hooks,
        r#"{"hooks":{"PreToolUse":[{"hooks":[{"command":"foreign"}]}]}}"#,
    )
    .unwrap();
    e.cmd("codex install");
    e.cmd("codex install");
    assert_eq!(
        fs::read_to_string(&hooks)
            .unwrap()
            .matches("codex hook")
            .count(),
        1
    );
    assert_eq!(
        fs::read_to_string(&toml).unwrap().matches("[tui]").count(),
        1
    );
    fs::write(&toml, "[tui]\nstatus_line=[\n 'model'\n]\n").unwrap();
    e.cmd("codex uninstall");
    assert!(fs::read_to_string(&toml).unwrap().contains("'model'"));
    assert!(fs::read_to_string(&hooks).unwrap().contains("foreign"));
}
#[test]
fn statusline() {
    let e = Env::new();
    e.cmd("claude install");
    let out=e.run("claude statusline",json!({"session_id":"abc","model":{"display_name":"Opus"},"rate_limits":{"seven_day":{"used_percentage":93,"resets_at":now()+3600}}}));
    assert!(out.contains("week 93%"));
    e.cmd("claude uninstall");
}
#[test]
fn broken_history_keeps_guard() {
    let e = Env::new();
    e.event("high", 0, 95);
    let d = e.0.path().join("codex with spaces/climit");
    fs::create_dir_all(&d).unwrap();
    let file = d.join("history.json");
    fs::write(&file, "broken").unwrap();
    assert!(e.cmd("codex hook").contains("deny"));
    assert!(e.fails("codex history").contains("Invalid JSON"));
    assert_eq!(fs::read_to_string(file).unwrap(), "broken");
}
#[test]
fn history_across_reset() {
    let e = Env::new();
    let d = e.0.path().join("codex with spaces/climit");
    fs::create_dir_all(&d).unwrap();
    let t = now();
    fs::write(
        d.join("history.json"),
        json!([
            [t - 31 * 86400, 10, t - 20 * 86400],
            [t - 86400, 71, t - 30]
        ])
        .to_string(),
    )
    .unwrap();
    let s = e.get();
    assert_eq!(
        serde_json::from_str::<Vec<V>>(&e.cmd("codex history"))
            .unwrap()
            .len(),
        1
    );
    assert_eq!(s["state"], "unknown");
}
#[test]
fn other_hooks_untouched() {
    let e = Env::new();
    let d = e.0.path().join("claude");
    fs::create_dir_all(&d).unwrap();
    let settings = d.join("settings.json");
    let original = json!({"statusLine":{"command":"foreign"},"hooks":{"PreToolUse":[{"matcher":"Read","hooks":[]},{"hooks":[{"command":"external"}]}]}});
    fs::write(&settings, original.to_string()).unwrap();
    e.cmd("claude install hook");
    e.cmd("claude uninstall hook");
    assert_eq!(climit::read(&settings).unwrap(), original);
}
impl Env {
    fn agy(&self, age: i64) {
        let dir = self.0.path().join("gemini/climit");
        fs::create_dir_all(&dir).unwrap();
        let t = now();
        climit::write(&dir.join("refresh.json"), &json!({"checked":t})).unwrap();
        let groups=[("gemini",96),("3p",20)].map(|(id,p)|json!({"id":id,"name":id,"at":t-age,"source":"agy","seven_day":{"used_percentage":p,"resets_at":t+86400}}));
        climit::write(&dir.join("usage.json"), &json!({"groups":groups})).unwrap()
    }
    fn invoke_agy(&self, model: &str) -> V {
        serde_json::from_str(&self.run(
            "agy hook",
            json!({"conversationId":"test","hookEventName":"PreInvocation","modelName":model}),
        ))
        .unwrap()
    }
}
#[test]
fn agy_independent_pools() {
    let e = Env::new();
    e.agy(0);
    assert_eq!(
        e.invoke_agy("gemini-4-neon")["terminationBehavior"],
        "terminate"
    );
    for m in ["claude-opus", "gpt-5", "unknown", ""] {
        assert_eq!(e.invoke_agy(m), json!({}))
    }
    let v: V = serde_json::from_str(&e.cmd("antigravity history")).unwrap();
    assert_eq!(v["3p"][0][1], 20.);
    assert_eq!(v["gemini"][0][1], 96.);
    e.cmd("agy pause 1h");
    assert_eq!(e.invoke_agy("gemini"), json!({}));
}
#[test]
fn agy_warn_once() {
    let e = Env::new();
    e.agy(0);
    e.cmd("agy 99");
    e.cmd("agy handoff off");
    assert!(e.invoke_agy("orchestrator-neon")["injectSteps"][0]["systemMessage"].is_object());
    assert_eq!(e.invoke_agy("orchestrator-neon"), json!({}));
    let out=e.run("agy hook",json!({"hookEventName":"PreToolUse","toolCall":{"name":"run_command","args":{"command":"ls"}}}));
    assert_eq!(
        serde_json::from_str::<V>(&out).unwrap()["decision"],
        "allow"
    )
}
#[test]
fn agy_expired_and_unavailable() {
    let e = Env::new();
    e.agy(1900);
    assert_eq!(e.invoke_agy("gemini"), json!({}));
    e.agy(0);
    e.fails("agy refresh");
    assert_eq!(e.invoke_agy("gemini"), json!({}));
    let s: V = serde_json::from_str(&e.cmd("agy json")).unwrap();
    assert_eq!(s["state"], "stale");
    assert!(s["error"].is_string());
    assert_eq!(s["diagnostics"]["last_24h"]["errors"], 1);
    assert_eq!(s["diagnostics"]["last_24h"]["checks"], 1);
}
#[test]
fn agy_integration_ownership() {
    let e = Env::new();
    let root = e.0.path().join("gemini");
    let hooks = root.join("config/hooks.json");
    let settings = root.join("antigravity-cli/settings.json");
    let original = json!({"mine":{"PreInvocation":[{"command":"foreign"}]}});
    climit::write(&hooks, &original).unwrap();
    e.cmd("agy install");
    e.cmd("antigravity install");
    let h = climit::read(&hooks).unwrap();
    assert!(h["climit"]["PreInvocation"][0]["command"]
        .as_str()
        .unwrap()
        .ends_with("antigravity hook"));
    assert!(h["climit"]["PreToolUse"].is_null());
    let mut previous = h.clone();
    previous["climit"]["PreToolUse"] = json!([{"matcher":"run_command|write_file|edit_file","hooks":[h["climit"]["PreInvocation"][0]]}]);
    climit::write(&hooks, &previous).unwrap();
    e.cmd("agy install hook");
    assert_eq!(climit::read(&hooks).unwrap(), h);
    assert_eq!(
        climit::read(&settings).unwrap()["statusLine"]["stack_with_default"],
        true
    );
    let other = json!({"statusLine":{"command":"other"}});
    climit::write(&settings, &other).unwrap();
    e.cmd("agy uninstall");
    assert_eq!(climit::read(&settings).unwrap(), other);
    assert_eq!(climit::read(&hooks).unwrap(), original);
}
#[test]
fn agy_statusline() {
    let e = Env::new();
    let out=e.run("agy statusline",json!({"quota":{"gemini-weekly":{"remaining_fraction":0.75},"gemini-5h":{"remaining_fraction":0.3}}}));
    assert!(out.contains("25%") && out.contains("70%"));
    let edge = e.run(
        "agy statusline",
        json!({"quota":{"gemini-weekly":{"remaining_fraction":0.10001}}}),
    );
    assert!(edge.contains("89.9%"));
}
#[test]
fn agy_statusline_preserves_whole_percentages() {
    let e = Env::new();
    let mut quota = json!({});
    for used in 0..=100 {
        quota[format!("pool-{used}")] = json!({"remaining_fraction": (100-used) as f64 / 100.});
    }
    let out = e.run("agy statusline", json!({"quota":quota}));
    for used in 0..=100 {
        assert!(
            out.contains(&format!("pool-{used} {used}%")),
            "usage {used}%"
        );
    }
}
#[test]
fn cli_does_not_round_usage_across_a_stop() {
    let e = Env::new();
    e.run(
        "claude statusline",
        json!({"rate_limits":{"seven_day":{"used_percentage":89.999,"resets_at":now()+3600}}}),
    );
    assert!(e.cmd("claude status").contains("week 89.9%"));
    assert!(!e.cmd("claude hook").contains("deny"));
}

#[test]
fn old_agy_tool_hook_is_inert() {
    let e = Env::new();
    let input = json!({"hookEventName":"PreToolUse","toolCall":{"name":"write_file","args":{"Path":"notes.md"}}});
    let v: V = serde_json::from_str(&e.run("agy hook", input)).unwrap();
    assert_eq!(v["decision"], "allow");
}

impl Env {
    fn sample(&self, week: i32, short: i32, reset: i64) {
        self.sample_with_resets(week, short, reset, now() + 3600)
    }
    fn sample_with_resets(&self, week: i32, short: i32, reset: i64, short_reset: i64) {
        let dir = self.0.path().join("codex with spaces/climit");
        climit::write(&dir.join("refresh.json"), &json!({"checked":now()})).unwrap();
        climit::write(&dir.join("usage.json"),&json!({"at":now(),"seven_day":{"used_percentage":week,"resets_at":reset},"five_hour":{"used_percentage":short,"resets_at":short_reset}})).unwrap()
    }
    fn hook(&self, id: &str) -> String {
        self.run(
            "codex hook",
            json!({"session_id":id,"tool_input":{"command":"echo NEVER_STORE_THIS"}}),
        )
    }
    fn records(&self) -> Vec<V> {
        serde_json::from_str(&self.cmd("handoff list")).unwrap()
    }
}
#[test]
fn three_stages_and_no_duplicate() {
    let p = Env::new();
    let end = now() + 86400;
    p.sample(80, 0, end);
    assert!(p.hook("one").contains("Near the weekly"));
    p.sample(85, 0, end);
    assert!(p.hook("one").contains("handoff requested"));
    assert!(p.hook("one").is_empty());
    assert!(p.hook("two").contains("handoff requested"));
    p.sample(90, 0, end);
    assert!(p.hook("one").contains("deny"));
    assert!(p.hook("one").contains("deny"));
    let records = p.records();
    assert_eq!(records.len(), 4);
    assert!(!format!("{records:?}").contains("NEVER_STORE_THIS"));
}
#[test]
fn portable_handoff() {
    let p = Env::new();
    p.cmd("codex handoff");
    let v = p.records();
    let id = v[0]["id"].as_str().unwrap();
    assert_eq!(v[0]["ready"], false);
    let save = format!("claude handoff save {id}");
    p.run(&save, json!("Check the build."));
    assert_eq!(p.records()[0]["ready"], true);
    let doc = p.cmd(&format!("agy handoff export {id}"));
    assert!(doc.contains("Check the build.") && doc.contains("Provider: codex"));
}
#[test]
fn independent_from_guard() {
    let p = Env::new();
    p.sample(86, 0, now() + 86400);
    p.cmd("codex handoff off");
    assert_eq!(p.get()["five_hour_handoff_at"], V::Null);
    assert!(p.hook("a").contains("Near the weekly"));
    assert!(p.records().is_empty());
    p.cmd("codex off");
    p.cmd("codex checkpoint");
    assert_eq!(p.records().len(), 1);
    p.cmd("codex on");
    p.cmd("codex handoff on");
    p.cmd("codex handoff gap 2");
    assert_eq!(p.get()["handoff_at"], 88);
    assert_eq!(p.get()["five_hour_handoff_at"], 90);
    p.cmd("codex pause 1h");
    assert!(p.hook("paused").is_empty());
}
#[test]
fn short_marker_tracks_the_configured_handoff() {
    let p = Env::new();
    p.sample(10, 73, now() + 86400);
    let config = p.0.path().join("codex with spaces/climit/config.json");
    climit::write(&config, &json!({"handoff":{"five_hour_at":72}})).unwrap();
    assert_eq!(p.get()["five_hour_handoff_at"], 72);
    assert!(p.hook("short").contains("handoff requested"));
    climit::write(&config, &json!({"handoff":{"five_hour_at":0}})).unwrap();
    assert_eq!(p.get()["five_hour_handoff_at"], V::Null);
    assert!(p.hook("disabled").is_empty());
}
#[test]
fn daily_short_and_stale() {
    let p = Env::new();
    p.sample(10, 91, now() + 86400);
    assert!(p.hook("short").contains("handoff requested"));
    p.cmd("codex pace stop");
    let reset = now() + 6 * 86400 + 400;
    p.sample(16, 0, reset);
    assert!(p.hook("day").contains("handoff requested"));
    p.sample(20, 0, reset);
    assert!(p.hook("day").contains("deny"));
    climit::write(
        &p.0.path().join("codex with spaces/climit/usage.json"),
        &json!({"at":now()-2000,"seven_day":{"used_percentage":89}}),
    )
    .unwrap();
    assert!(p.hook("stale").is_empty());
}
#[test]
fn broken_storage_cannot_cancel_stop() {
    let p = Env::new();
    p.sample(98, 0, now() + 86400);
    fs::write(p.0.path().join("store"), "unwritable").unwrap();
    assert!(p.hook("stop").contains("deny"));
}
#[test]
fn providers_and_template() {
    let p = Env::new();
    let t = now();
    let root = p.0.path();
    let path = root.join("instructions.md");
    fs::write(&path, "Use our team format").unwrap();
    climit::write(
        &root.join("store/config.json"),
        &json!({"handoff":{"prompt_file":path}}),
    )
    .unwrap();
    climit::write(&root.join("claude/usage.json"),&json!({"at":t,"api_at":t,"seven_day":{"used_percentage":10},"models":[{"name":"Opus","used_percentage":86}]})).unwrap();
    let out = p.run("claude hook", json!({"model":"Opus 5","session_id":"x"}));
    assert!(out.contains("Use our team format"));
    p.agy(0);
    p.cmd("agy 99");
    let out = p.invoke_agy("gemini").to_string();
    assert!(out.contains("injectSteps") && out.contains("Use our team format"));
    assert_eq!(p.records().len(), 2)
}
#[cfg(unix)]
#[test]
fn callbacks_receive_clean_data_and_legacy_actions_are_inert() {
    use std::os::unix::fs::PermissionsExt;
    let p = Env::new();
    let root = p.0.path();
    let script = root.join("my handler");
    fs::write(
        &script,
        "#!/bin/sh\ncat >> payloads\necho \"$CLIMIT_EVENT\" >> events\necho 'Custom handoff'\n",
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    climit::write(&root.join("store/config.json"),&json!({"events":{"on_warning":script,"on_handoff":script,"on_stop":script,"on_reset":script},"handoff":{"command":script}})).unwrap();
    let t = now() + 86400;
    for n in [81, 86, 86, 92] {
        p.sample_with_resets(n, if n == 86 { 95 } else { 0 }, t, t - 82800);
        p.hook("second");
    }
    assert!(p.records().iter().all(|r| r["ready"] == false));
    let stream = fs::read(root.join("store/payloads")).unwrap();
    let event = serde_json::Deserializer::from_slice(&stream)
        .into_iter::<V>()
        .map(Result::unwrap)
        .find(|v| v["event"] == "on_handoff")
        .unwrap();
    let record = p
        .records()
        .into_iter()
        .find(|r| r["id"] == event["id"])
        .unwrap();
    for field in ["trigger", "reset_at"] {
        assert_eq!(event[field], record[field]);
    }
    p.sample(5, 0, t + 604800);
    p.hook("second");
    assert_eq!(
        fs::read_to_string(root.join("store/events")).unwrap(),
        "on_warning\non_handoff\non_stop\n"
    );
    p.run(
        "claude statusline",
        json!({"rate_limits":{"seven_day":{"used_percentage":86,"extra":"PRIVATE_MARKER"}}}),
    );
    climit::write(
        &root.join("claude/usage-guard/refresh.json"),
        &json!({"retry":now()+600}),
    )
    .unwrap();
    p.run("claude hook", json!({"session_id":"case"}));
    let payloads = fs::read_to_string(root.join("store/payloads")).unwrap();
    assert!(payloads.contains("on_handoff") && !payloads.contains("PRIVATE_MARKER"));
}

#[test]
fn parallel_handoffs_are_isolated() {
    let e = Env::new();
    e.sample(85, 10, now() + 86400);
    std::thread::scope(|scope| {
        let workers: Vec<_> = ["a", "b", "a", "b"]
            .into_iter()
            .map(|id| {
                let profile = &e;
                scope.spawn(move || profile.hook(id))
            })
            .collect();
        let count = workers
            .into_iter()
            .map(|job| job.join().unwrap())
            .filter(|s| s.contains("handoff requested"))
            .count();
        assert_eq!(count, 2);
    });
    let r = e.records();
    assert_eq!(r.len(), 2);
    assert_ne!(r[0]["session"], r[1]["session"]);
}
#[test]
fn missing_event_handler_cannot_cancel_handoff_or_stop() {
    let e = Env::new();
    let root = e.0.path();
    let missing = root.join("absent-program");
    climit::write(
        &root.join("store/config.json"),
        &json!({"events":{"on_handoff":missing,"on_stop":missing}}),
    )
    .unwrap();
    let reset = now() + 86400;
    e.sample(87, 0, reset);
    assert!(e.hook("x").contains("handoff requested"));
    e.sample(97, 0, reset);
    assert!(e.hook("x").contains("deny"));
    assert!(e.records().iter().all(|v| v["ready"] == false));
}

#[test]
fn conflicts_leave_integrations_untouched() {
    let e = Env::new();
    let d = e.0.path().join("codex with spaces");
    fs::create_dir_all(&d).unwrap();
    let text = "[tui]\nstatus_line=['mine'] # keep\n";
    fs::write(d.join("config.toml"), text).unwrap();
    assert!(e.fails("codex install").contains("Existing status"));
    assert!(!d.join("hooks.json").exists());
    assert_eq!(fs::read_to_string(d.join("config.toml")).unwrap(), text);
    e.cmd("codex install hook");
    let other = json!({"statusLine":{"command":"my status"},"other":true});
    for (name, file) in [
        ("claude", "claude/settings.json"),
        ("agy", "gemini/antigravity-cli/settings.json"),
    ] {
        let path = e.0.path().join(file);
        climit::write(&path, &other).unwrap();
        e.fails(&format!("{name} install"));
        assert_eq!(climit::read(&path).unwrap(), other);
    }
    assert!(!e.0.path().join("gemini/config/hooks.json").exists());
}

#[test]
fn migration_preserves_history_and_foreign_hooks() {
    let e = Env::new();
    let d = e.0.path().join("codex with spaces");
    let file = d.join("hooks.json");
    let other = json!({"hooks":[{"command":"my-codex-usage-guard"}],"mine":1});
    let legacy = json!({"hooks":[{"command":d.join("bin/codex-usage-guard"),"type":"command","timeout":10,"statusMessage":"Checking limits (climit)"}]});
    let data = json!({"hooks":{"PreToolUse":[other,legacy]},"keep":true});
    climit::write(&file, &data).unwrap();
    let history = d.join("climit/history.json");
    climit::write(&history, &json!([[1, 2, 3]])).unwrap();
    e.fails("codex install hook");
    assert_eq!(climit::read(&file).unwrap(), data);
    for cmd in ["codex migrate", "codex migrate", "codex install hook"] {
        e.cmd(cmd);
        let hooks = climit::read(&file).unwrap();
        let arr = hooks["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(arr.len(), 2);
        assert_eq!(arr[0], other);
        assert!(arr[1]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .ends_with(" codex hook"));
    }
    e.cmd("codex uninstall");
    e.cmd("codex uninstall");
    assert_eq!(
        climit::read(&file).unwrap(),
        json!({"hooks":{"PreToolUse":[other]},"keep":true})
    );
    assert_eq!(climit::read(&history).unwrap(), json!([[1, 2, 3]]));
}

#[test]
fn claude_migration_only_replaces_known_entries() {
    let e = Env::new();
    let d = e.0.path().join("claude");
    let path = d.join("settings.json");
    let original = json!({"statusLine":{"type":"command","command":d.join("bin/claude-statusline"),"refreshInterval":60},"hooks":{"PreToolUse":[{"matcher":"*","hooks":[{"type":"command","command":d.join("bin/claude-usage-guard")}]}]}});
    climit::write(&path, &original).unwrap();
    e.cmd("claude migrate");
    let mut v = climit::read(&path).unwrap();
    assert!(v["statusLine"]["command"]
        .as_str()
        .unwrap()
        .ends_with("claude statusline"));
    assert!(v["hooks"]["PreToolUse"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap()
        .ends_with("claude hook"));
    v["statusLine"]["custom"] = json!(true);
    v["hooks"]["PreToolUse"][0]["hooks"][0]["timeout"] = json!(22);
    climit::write(&path, &v).unwrap();
    e.cmd("claude uninstall");
    assert_eq!(climit::read(&path).unwrap(), v);
}

#[test]
fn malformed_profile_and_ambiguous_commands() {
    let e = Env::new();
    e.sample(14, 0, now() + 86400);
    let d = e.0.path().join("claude");
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("usage.json"), "{broken").unwrap();
    climit::write(
        &d.join("usage-guard/refresh.json"),
        &json!({"retry":now()+600}),
    )
    .unwrap();
    assert!(e.cmd("").contains("codex"));
    let v: V = serde_json::from_str(&e.cmd("json")).unwrap();
    assert_eq!(v["codex"]["effective"], 14.);
    assert!(v["claude"]["error"].is_string());
    assert!(e.fails("off").contains("Choose a client"));
    assert!(e.fails("install hook").contains("Choose a client"));
    assert!(!d.join("settings.json").exists());
    let record: V = serde_json::from_str(&e.cmd("checkpoint")).unwrap();
    assert!(record["product"].is_null());
    e.fails("agy refresh");
    assert!(!e.0.path().join("gemini").exists());
}

#[test]
fn guard_and_automatic_handoff_are_independent() {
    let e = Env::new();
    let end = now() + 86400;
    e.sample(87, 0, end);
    e.cmd("codex off");
    let v = e.get();
    assert_eq!(v["blocked"], false);
    assert_eq!(v["handoff_due"], true);
    assert!(e.hook("x").contains("handoff requested"));
    assert_eq!(e.records()[0]["ready"], false);
    e.sample(96, 0, end);
    assert!(!e.hook("x").contains("deny"));
    e.cmd("codex handoff off");
    e.cmd("codex warnings off");
    assert!(e.hook("y").is_empty());
    assert_eq!(e.get()["alert"], "stop");
    e.cmd("codex on");
    assert!(e.hook("y").contains("deny"));
}

#[test]
fn failed_handoff_still_warns_and_can_retry() {
    let e = Env::new();
    e.sample(87, 0, now() + 86400);
    let store = e.0.path().join("store");
    fs::write(&store, "unavailable").unwrap();
    assert!(e.hook("x").contains("Near the weekly"));
    fs::remove_file(store).unwrap();
    assert!(e.hook("x").contains("handoff requested"));
    assert!(e.hook("x").is_empty());
}

#[test]
fn anonymous_sessions_and_project_boundaries() {
    let e = Env::new();
    e.sample(86, 0, now() + 86400);
    for _ in 0..2 {
        assert!(e.cmd("codex hook").contains("handoff requested"));
    }
    assert_eq!(e.records().len(), 2);
    for id in ["a+b", "ab"] {
        assert!(e.hook(id).contains("handoff requested"));
    }
    for dir in ["one", "two"] {
        let cwd = e.0.path().join(dir);
        fs::create_dir(&cwd).unwrap();
        let input = json!({"cwd":cwd,"session_id":"ab"});
        assert!(e
            .run("codex hook", input.clone())
            .contains("handoff requested"));
        assert!(e.run("codex hook", input).is_empty());
    }
}

#[test]
fn stale_claude_is_informational() {
    let e = Env::new();
    let d = e.0.path().join("claude");
    climit::write(
        &d.join("usage.json"),
        &json!({"at":now()-7200,"seven_day":{"used_percentage":96,"resets_at":now()+86400}}),
    )
    .unwrap();
    climit::write(
        &d.join("usage-guard/refresh.json"),
        &json!({"retry":now()+600}),
    )
    .unwrap();
    let v: V = serde_json::from_str(&e.cmd("claude json")).unwrap();
    assert_eq!(v["state"], "stale");
    assert_eq!(v["blocked"], false);
    assert!(e.cmd("claude hook").is_empty());
}

#[test]
fn optional_history_stays_out_of_hooks() {
    let e = Env::new();
    e.sample(31, 0, now() + 86400);
    let history = e.0.path().join("codex with spaces/climit/history.json");
    e.hook("session");
    e.cmd("codex status");
    e.get();
    assert!(!history.exists());
    e.cmd("codex history off");
    assert_eq!(e.cmd("codex history").trim(), "[]");
    assert!(!history.exists());
    e.cmd("codex history on");
    e.cmd("codex history");
    assert!(history.is_file());
    e.cmd("codex history off");
    assert!(history.is_file());
}

#[test]
fn invalid_commands_cannot_change_settings() {
    let e = Env::new();
    for cmd in [
        "codex off typo",
        "codex protect on",
        "codex +1 extra",
        "codex handoff off extra",
    ] {
        e.fails(cmd);
    }
    assert!(!e.0.path().join("codex with spaces").exists());
}

#[test]
fn custom_template_completely_replaces_default() {
    let e = Env::new();
    let root = e.0.path();
    let prompt = root.join("template");
    fs::write(&prompt, "Team {id}").unwrap();
    climit::write(
        &root.join("store/config.json"),
        &json!({"handoff":{"prompt_file":prompt}}),
    )
    .unwrap();
    let out = e.cmd("handoff");
    let id = e.records()[0]["id"].as_str().unwrap().to_owned();
    assert_eq!(out.trim(), format!("Team {id}"));
}

#[test]
fn legacy_codex_status_requires_marker_and_preserves_comments() {
    let e = Env::new();
    let d = e.0.path().join("codex with spaces");
    fs::create_dir_all(&d).unwrap();
    let path = d.join("config.toml");
    let line = r#"status_line = ["model-with-reasoning", "current-dir", "context-remaining", "five-hour-limit", "weekly-limit"]"#;
    let base = "[tui] # mine\ntheme='blue'\n";
    for comment in ["", "# climit: limits in the status line\n"] {
        let text = format!("{base}{comment}{line}\n");
        fs::write(&path, &text).unwrap();
        e.cmd("codex migrate status");
        e.cmd("codex uninstall status");
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            if comment.is_empty() {
                text.as_str()
            } else {
                base
            }
        );
    }
    e.cmd("codex install status");
    let edited = format!("{base}{line} # user note\n");
    fs::write(&path, &edited).unwrap();
    e.cmd("codex uninstall");
    assert_eq!(fs::read_to_string(&path).unwrap(), edited);
}

#[test]
fn no_automatic_notes_inside_checkout() {
    let e = Env::new();
    let root = e.0.path();
    let checkout = root.join("project");
    fs::create_dir_all(checkout.join(".git")).unwrap();
    let path = checkout.join("notes");
    climit::write(
        &root.join("store/config.json"),
        &json!({"handoff":{"output_dir":path}}),
    )
    .unwrap();
    e.sample(87, 0, now() + 86400);
    assert!(e
        .run("codex hook", json!({"cwd":checkout,"session_id":"x"}))
        .contains("Near the weekly"));
    assert!(!path.exists());
    e.sample(95, 0, now() + 86400);
    assert!(e.hook("x").contains("deny"));
}

#[test]
fn aggregate_update_does_not_revive_stale_model_limit() {
    let e = Env::new();
    let root = e.0.path().join("claude");
    climit::write(&root.join("usage.json"),&json!({"at":now()-7200,"api_at":now()-7200,"models":[{"name":"Opus","used_percentage":99}]})).unwrap();
    climit::write(
        &root.join("usage-guard/refresh.json"),
        &json!({"checked":now()}),
    )
    .unwrap();
    e.run(
        "claude statusline",
        json!({"rate_limits":{"seven_day":{"used_percentage":10}}}),
    );
    assert!(e.run("claude hook", json!({"model":"Opus"})).is_empty());
}

#[test]
fn stops_survive_invalid_event_state_for_every_client() {
    for name in ["claude", "codex", "agy"] {
        let e = Env::new();
        e.sample(98, 0, now() + 3600);
        e.agy(0);
        climit::write(
            &e.0.path().join("claude/usage.json"),
            &json!({"api_at":now(),"at":now(),"seven_day":{"used_percentage":98}}),
        )
        .unwrap();
        let args = json!({"session_id":"x","hookEventName":"PreInvocation","modelName":"gemini"});
        let check = || {
            let out = e.run(&format!("{name} hook"), args.clone());
            let v: V = serde_json::from_str(&out).unwrap();
            if name == "agy" {
                assert_eq!(v["terminationBehavior"], "terminate")
            } else {
                assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny")
            }
        };
        check();
        let file = walkdir::WalkDir::new(e.0.path())
            .into_iter()
            .flatten()
            .find(|f| {
                f.file_name().to_string_lossy().starts_with(".events-")
                    && f.path().extension().is_some_and(|x| x == "json")
            })
            .unwrap()
            .into_path();
        let mut v = climit::read(&file).unwrap();
        for entry in v.as_object_mut().unwrap().values_mut() {
            *entry = json!(false)
        }
        climit::write(&file, &v).unwrap();
        check();
        fs::write(&file, "{").unwrap();
        check();
    }
}

#[test]
fn rollout_beats_recent_check_and_bad_cache() {
    let e = Env::new();
    let root = e.0.path().join("codex with spaces");
    let file = root.join("climit/usage.json");
    e.event("current", 5, 9);
    assert_eq!(e.get()["state"], "ok");
    e.event("current", 0, 97);
    let args = json!({"transcript_path":root.join("sessions/2026/01/01/rollout-current.jsonl"),"session_id":"new"});
    assert!(e.run("codex hook", args).contains("deny"));
    for data in [
        "{".into(),
        json!({"at":now()+86400,"seven_day":{"used_percentage":2}}).to_string(),
    ] {
        fs::write(&file, data).unwrap();
        assert!(e.cmd("codex refresh").contains("stop"));
        assert!(e.hook("x").contains("deny"));
    }
    assert!(fs::read_dir(file.parent().unwrap())
        .unwrap()
        .flatten()
        .any(|f| f
            .file_name()
            .to_string_lossy()
            .starts_with("usage.json.bad-")));
}

#[test]
fn refresh_contention_preserves_provider_failure() {
    let e = Env::new();
    e.agy(0);
    let d = e.0.path().join("gemini/climit");
    climit::write(
        &d.join("refresh.json"),
        &json!({"checked":now(),"error":"unavailable"}),
    )
    .unwrap();
    let f = fs::File::create(d.join("refresh.lock")).unwrap();
    fs2::FileExt::lock_exclusive(&f).unwrap();
    assert_eq!(e.invoke_agy("gemini"), json!({}));
    assert!(e.fails("agy refresh").contains("busy"));
    drop(f);
    assert_eq!(e.invoke_agy("gemini"), json!({}));
}

#[test]
fn scoped_quota_age_and_model_ids() {
    let e = Env::new();
    let root = e.0.path().join("claude");
    climit::write(
        &root.join("usage-guard/refresh.json"),
        &json!({"retry":now()+600}),
    )
    .unwrap();
    for age in [1900, 10] {
        climit::write(&root.join("usage.json"),&json!({"at":now(),"api_at":now()-age,"seven_day":{"used_percentage":12},"models":[{"name":"Opus","used_percentage":97}]})).unwrap();
        for model in ["Opus", "claude-opus-4-6", "Sonnet", "OpusFake", ""] {
            let out = e.run("claude hook", json!({"model":model,"session_id":"abc"}));
            assert_eq!(
                out.contains("deny"),
                age == 10 && matches!(model, "Opus" | "claude-opus-4-6"),
                "{model} {age}"
            );
        }
    }
}

#[test]
fn sibling_agents_and_parent_get_separate_clean_snapshots() {
    let e = Env::new();
    e.run(
        "claude statusline",
        json!({"rate_limits":{"seven_day":{"used_percentage":86,"extra":{"secret":"NEVER_COPY"}}}}),
    );
    climit::write(
        &e.0.path().join("claude/usage-guard/refresh.json"),
        &json!({"retry":now()+600}),
    )
    .unwrap();
    for agent in [None, Some("a"), Some("b")] {
        let v = json!({"session_id":"common","agent_id":agent});
        let out = e.run("claude hook", v.clone());
        assert!(out.contains("handoff requested") && out.contains("Near the weekly"));
        assert!(e.run("claude hook", v).is_empty());
    }
    let records = e.records();
    assert_eq!(records.len(), 3);
    assert!(!format!("{records:?}").contains("NEVER_COPY"));
}

#[test]
fn ambiguous_or_lossy_client_json_is_never_rewritten() {
    let e = Env::new();
    let d = e.0.path().join("claude");
    fs::create_dir_all(&d).unwrap();
    let file = d.join("settings.json");
    for text in [
        r#"{"key":1234567890123456789012345}"#,
        r#"{"key":[0.123456789012345678901]}"#,
        r#"{"outer":{"key":1,"key":2}}"#,
    ] {
        fs::write(&file, text).unwrap();
        e.fails("claude install hook");
        assert_eq!(fs::read_to_string(&file).unwrap(), text);
    }
}

#[cfg(unix)]
#[test]
fn redirected_store_does_not_write_in_checkout() {
    let e = Env::new();
    e.sample(86, 0, now() + 3600);
    e.hook("a");
    let d = e.0.path();
    let root = fs::read_dir(d.join("store/handoffs"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::rename(&root, d.join("previous")).unwrap();
    let work = d.join("checkout");
    fs::create_dir_all(work.join(".git")).unwrap();
    std::os::unix::fs::symlink(&work, &root).unwrap();
    assert!(e.hook("b").contains("Near the weekly"));
    assert_eq!(fs::read_dir(work).unwrap().count(), 1);
}

#[test]
fn damaged_hook_metadata_keeps_other_controls_available() {
    let e = Env::new();
    let d = e.0.path().join("codex with spaces");
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("hooks.json"), "{").unwrap();
    let v: V = serde_json::from_str(&e.cmd("codex doctor")).unwrap();
    assert!(v["integration"]["hook"].is_null());
    assert!(v["integration"]["errors"]["hook"].is_string());
    assert_eq!(v["integration"]["status"], false);
    e.cmd("codex 82");
    e.cmd("codex install status");
    assert_eq!(fs::read_to_string(d.join("hooks.json")).unwrap(), "{");
}

#[test]
fn unknown_reset_rearms_after_recovery_and_pools_are_independent() {
    let e = Env::new();
    let d = e.0.path().join("codex with spaces/climit");
    climit::write(&d.join("refresh.json"), &json!({"checked":now()})).unwrap();
    let t = now();
    for (week, end, expect) in [
        (86, t + 100, true),
        (86, t + 100, false),
        (86, t + 200, true),
        (5, t + 200, false),
        (86, t + 200, true),
    ] {
        climit::write(&d.join("usage.json"),&json!({"at":t,"seven_day":{"used_percentage":week},"five_hour":{"used_percentage":95,"resets_at":end}})).unwrap();
        assert_eq!(e.hook("shared").contains("handoff requested"), expect);
    }
}

#[test]
fn invalid_settings_are_reported_without_replacement() {
    let e = Env::new();
    let file =
        e.0.path()
            .join("codex with spaces/climit")
            .join("config.json");
    for cfg in [
        json!({"enabled":"false"}),
        json!({"stop":-1}),
        json!({"handoff":{"gap":999}}),
    ] {
        climit::write(&file, &cfg).unwrap();
        assert!(e.fails("codex status").contains("Invalid setting"));
        e.fails("codex on");
        assert_eq!(climit::read(&file).unwrap(), cfg);
    }
}

#[test]
fn simultaneous_relative_changes_do_not_lose_updates() {
    let e = Env::new();
    e.cmd("codex 50");
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| e.cmd("codex +1"));
        }
    });
    assert_eq!(e.get()["stop"], 58);
}

#[cfg(unix)]
#[test]
fn hanging_on_stop_is_bounded() {
    use std::os::unix::fs::PermissionsExt;
    let e = Env::new();
    let path = e.0.path().join("slow");
    fs::write(&path, "#!/bin/sh\nexec sleep 12\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    climit::write(
        &e.0.path().join("store/config.json"),
        &json!({"events":{"on_stop":path}}),
    )
    .unwrap();
    e.sample(98, 0, now() + 3600);
    let start = std::time::Instant::now();
    assert!(e.hook("x").contains("deny"));
    assert!(start.elapsed() < std::time::Duration::from_secs(3));
}

#[test]
fn history_distinguishes_resets_in_same_hour() {
    let e = Env::new();
    let t = now();
    e.sample(65, 0, t + 60);
    e.cmd("codex history");
    e.sample(2, 0, t + 604800);
    let history: Vec<V> = serde_json::from_str(&e.cmd("codex history")).unwrap();
    assert_eq!(history.len(), 2);
}

#[test]
fn optional_settings_cannot_override_a_valid_guard() {
    for (client, dir) in [
        ("codex", "codex with spaces/climit"),
        ("claude", "claude/usage-guard"),
        ("agy", "gemini/climit"),
    ] {
        let e = Env::new();
        let base = e.0.path().join(dir);
        climit::write(
            &base.join("refresh.json"),
            &json!({"retry":now()+600,"checked":now()}),
        )
        .unwrap();
        let file = base.join("config.json");
        for cfg in [
            r#"{"history":"off"}"#,
            r#"{"handoff":{"gap":0}}"#,
            r#"{"stop":90,"enabled":true,"foreign":1.00}"#,
        ] {
            fs::write(&file, cfg).unwrap();
            for n in [5, 98] {
                let mut sample =
                    json!({"at":now(),"seven_day":{"used_percentage":n},"id":"gemini"});
                if client == "agy" {
                    sample = json!({"groups":[sample]})
                }
                let usage = if client == "claude" {
                    e.0.path().join("claude/usage.json")
                } else {
                    base.join("usage.json")
                };
                climit::write(&usage, &sample).unwrap();
                let out = e.run(
                    &format!("{client} hook"),
                    json!({"modelName":"gemini","hookEventName":"PreInvocation"}),
                );
                assert_eq!(
                    out.contains(if client == "agy" { "terminate" } else { "deny" }),
                    n == 98
                );
                assert_eq!(fs::read_to_string(&file).unwrap(), cfg);
            }
        }
        for cfg in [r#"{"stop":80,"stop":90}"#, r#"{"enabled":"false"}"#] {
            fs::write(&file, cfg).unwrap();
            e.fails(&format!("{client} hook"));
        }
    }
}
#[test]
fn codex_observation_survives_storage_failure() {
    for obstacle in ["refresh.json", "usage.json", "refresh.lock"] {
        for (old, new) in [(5, 98), (98, 5)] {
            let e = Env::new();
            e.event("fresh", 0, new);
            let dir = e.0.path().join("codex with spaces/climit");
            fs::create_dir_all(&dir).unwrap();
            if obstacle != "usage.json" {
                climit::write(
                    &dir.join("usage.json"),
                    &json!({"at":now()-10,"seven_day":{"used_percentage":old}}),
                )
                .unwrap();
            }
            fs::create_dir(dir.join(obstacle)).unwrap();
            let input = json!({"transcript_path":e.0.path().join("codex with spaces/sessions/2026/01/01/rollout-fresh.jsonl")});
            assert_eq!(
                e.run("codex hook", input).contains("deny"),
                new == 98,
                "{obstacle}"
            );
            e.fails("codex refresh");
        }
    }
}
#[cfg(unix)]
#[test]
fn integration_plan_validates_all_parents_before_backups() {
    for (folder, part) in [("config", "hook"), ("antigravity-cli", "status")] {
        for arg in [part, ""] {
            let e = Env::new();
            let root = e.0.path().join("gemini");
            let repo = e.0.path().join("checkout");
            fs::create_dir_all(repo.join(".git")).unwrap();
            fs::create_dir_all(&root).unwrap();
            std::os::unix::fs::symlink(&repo, root.join(folder)).unwrap();
            if folder != "config" {
                climit::write(&root.join("config/hooks.json"), &json!({"foreign":true})).unwrap();
            }
            e.fails(&format!("agy install {arg}"));
            assert_eq!(fs::read_dir(repo).unwrap().count(), 1);
            if folder != "config" {
                assert_eq!(fs::read_dir(root.join("config")).unwrap().count(), 1);
            }
        }
    }
}
#[test]
fn codex_bad_window_does_not_hide_valid_rollout() {
    let e = Env::new();
    e.event("valid", 2, 98);
    let d = e.0.path().join("codex with spaces/climit");
    climit::write(
        &d.join("usage.json"),
        &json!({"at":now(),"seven_day":{"used_percentage":"oops"}}),
    )
    .unwrap();
    assert!(e.hook("x").contains("deny"));
    assert!(fs::read_dir(d).unwrap().flatten().any(|f| f
        .file_name()
        .to_string_lossy()
        .starts_with("usage.json.bad-")));
}
#[test]
fn codex_orders_rollout_by_observation_time() {
    for (new, old) in [(98, 5), (5, 98)] {
        let e = Env::new();
        e.event("a", 0, new);
        e.event("b", 4, old);
        let d = e.0.path().join("codex with spaces/sessions/2026/01/01");
        let line = |x: &str| {
            fs::read_to_string(d.join(format!("rollout-{x}.jsonl")))
                .unwrap()
                .lines()
                .next()
                .unwrap()
                .to_string()
        };
        fs::write(
            d.join("rollout-a.jsonl"),
            format!("{}\n{}", line("a"), line("b")),
        )
        .unwrap();
        fs::remove_file(d.join("rollout-b.jsonl")).unwrap();
        assert_eq!(e.hook("x").contains("deny"), new == 98);
    }
}
#[test]
fn unknown_model_substrings_do_not_select_a_pool() {
    let e = Env::new();
    e.agy(0);
    for m in ["notgemini", "geminiXYZ", "claude-gemini", "   "] {
        assert_eq!(e.invoke_agy(m), json!({}));
    }
}
#[test]
fn simultaneous_handoff_uses_one_reason_and_stop_does_not_rearm() {
    let e = Env::new();
    e.sample(86, 95, now() + 86400);
    let s = e.get();
    e.hook("one");
    let rows = e.records();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["trigger"], s["trigger"]);
    assert_eq!(rows[0]["reset_at"], s["trigger_reset"]);
    let d = e.0.path().join("codex with spaces/climit");
    for (n, expected) in [(86, true), (95, false), (86, false), (5, false), (86, true)] {
        climit::write(
            &d.join("usage.json"),
            &json!({"at":now(),"seven_day":{"used_percentage":n}}),
        )
        .unwrap();
        assert_eq!(e.hook("two").contains("handoff requested"), expected);
    }
}
#[test]
fn summary_ready_requires_exportable_markdown() {
    let e = Env::new();
    e.cmd("handoff");
    let row = e.records().remove(0);
    let path = std::path::Path::new(row["summary_path"].as_str().unwrap());
    for (bytes, ok) in [
        (vec![], false),
        (vec![32; 3], false),
        (vec![255], false),
        (vec![65; 131073], false),
        (vec![65; 131072], true),
    ] {
        fs::write(path, bytes).unwrap();
        assert_eq!(e.records()[0]["ready"], ok);
        if ok {
            assert!(e
                .cmd(&format!("handoff export {}", row["id"].as_str().unwrap()))
                .contains("AAAA"));
        }
    }
}
#[test]
fn invalid_hook_container_is_unknown() {
    let e = Env::new();
    let path = e.0.path().join("codex with spaces/hooks.json");
    for bad in [
        json!({"hooks":42}),
        json!({"hooks":null}),
        json!({"hooks":{"PreToolUse":null}}),
    ] {
        climit::write(&path, &bad).unwrap();
        let v: V = serde_json::from_str(&e.cmd("codex doctor")).unwrap();
        assert!(v["integration"]["hook"].is_null());
        e.fails("codex install hook");
        assert_eq!(climit::read(&path).unwrap(), bad);
    }
}

#[test]
fn same_rollout_partial_windows_keep_their_own_age_and_plan() {
    for (age, plan, end, expected) in [
        (12, "pro", 3600, true),
        (1900, "pro", 3600, false),
        (10, "other", 3600, false),
        (12, "pro", -1, false),
    ] {
        let e = Env::new();
        let d = e.0.path().join("codex with spaces/sessions");
        fs::create_dir_all(&d).unwrap();
        let t = now();
        let event = |at, plan: &str, minutes, p, reset| json!({"timestamp":chrono::DateTime::from_timestamp(at,0).unwrap().to_rfc3339(),"payload":{"rate_limits":{"limit_id":"codex","plan_type":plan,"primary":{"window_minutes":minutes,"used_percent":p,"resets_at":reset}}}});
        let a = event(t - age, plan, 10080, 98, t + end);
        let b = event(t, "pro", 300, 5, t + 3600);
        fs::write(d.join("rollout-one.jsonl"), format!("{a}\n{b}")).unwrap();
        assert_eq!(e.hook("x").contains("deny"), expected);
        let s = e.get();
        assert_eq!(s["five_hour"]["used_percentage"], 5.);
        if expected {
            let file = d.parent().unwrap().join("climit/usage.json");
            let mut c = climit::read(&file).unwrap();
            assert_eq!(c["seven_day"]["observed_at"], t - age);
            c["seven_day"]["observed_at"] = json!(t - 1810);
            climit::write(&file, &c).unwrap();
            assert!(!e.hook("x").contains("deny"));
        }
    }
}
#[test]
fn repairing_one_window_keeps_newer_valid_measurements() {
    let e = Env::new();
    e.event("valid", 30, 98);
    let d = e.0.path().join("codex with spaces/climit");
    climit::write(&d.join("usage.json"),&json!({"at":now(),"seven_day":{"used_percentage":5},"five_hour":{"used_percentage":"oops"}})).unwrap();
    for _ in 0..2 {
        e.cmd("codex refresh");
        let s = e.get();
        assert_eq!(s["week"]["used_percentage"], 5.);
        assert_eq!(s["five_hour"]["used_percentage"], 10.);
    }
}
#[test]
fn forced_refresh_rejects_stale_cache_without_source() {
    let e = Env::new();
    let d = e.0.path().join("codex with spaces/climit");
    climit::write(
        &d.join("usage.json"),
        &json!({"at":now()-2100,"seven_day":{"used_percentage":98}}),
    )
    .unwrap();
    assert!(e.fails("codex refresh").contains("No fresh"));
    assert!(e.hook("x").is_empty());
}
#[test]
fn claude_explicit_unknown_never_inherits_a_saved_model() {
    let e = Env::new();
    let root = e.0.path().join("claude");
    climit::write(
        &root.join("usage-guard/refresh.json"),
        &json!({"retry":now()+600}),
    )
    .unwrap();
    climit::write(&root.join("usage.json"),&json!({"at":now(),"api_at":now(),"seven_day":{"used_percentage":5},"models":[{"name":"Opus","used_percentage":97}]})).unwrap();
    e.run(
        "claude statusline",
        json!({"session_id":"x","model":{"display_name":"Opus"}}),
    );
    for (model, blocked) in [
        (V::Null, true),
        (json!(""), false),
        (json!("  "), false),
        (json!("Sonnet"), false),
        (json!(" Opus "), true),
        (json!({}), false),
    ] {
        let response = e.run("claude hook", json!({"session_id":"x","model":model}));
        assert_eq!(response.contains("deny"), blocked);
        if blocked {
            assert!(response.contains("Opus weekly threshold reached"));
        }
    }
    e.run(
        "claude statusline",
        json!({"session_id":"x","model":{"display_name":"Sonnet"}}),
    );
    assert!(!e
        .run("claude hook", json!({"session_id":"x"}))
        .contains("deny"));
}

fn quota_line(t: i64, plan: V, minutes: i64, used: i64) -> V {
    json!({"timestamp":chrono::DateTime::from_timestamp(t,0).unwrap().to_rfc3339(),"payload":{"rate_limits":{"limit_id":"codex","plan_type":plan,"primary":{"window_minutes":minutes,"used_percent":used,"resets_at":t+604800}}}})
}
impl Env {
    fn rollout(&self, events: &[V]) {
        let path = self
            .0
            .path()
            .join("codex with spaces/sessions/rollout-check.jsonl");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            path,
            events
                .iter()
                .map(V::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap();
    }
}

#[test]
fn latest_codex_plan_wins_regardless_of_line_order() {
    let t = now();
    for (high, low) in [(98, 5), (5, 98)] {
        for plan in [json!("basic"), V::Null, json!("pro")] {
            let a = quota_line(t - 1, json!("pro"), 10080, high);
            let b = quota_line(t - 4, plan, 10080, low);
            for pair in [[a.clone(), b.clone()], [b, a]] {
                let e = Env::new();
                e.rollout(&pair);
                assert_eq!(e.hook("s").contains("deny"), high >= 90);
            }
        }
    }
}
#[test]
fn no_crossing_a_plan_change_when_completing_a_partial_window() {
    let t = now();
    let a = quota_line(t - 4, json!("a"), 10080, 98);
    let b = quota_line(t - 3, json!("b"), 300, 5);
    let c = quota_line(t - 1, json!("a"), 300, 5);
    for [i, j, k] in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        let e = Env::new();
        let rows = [&a, &b, &c];
        e.rollout(&[rows[i].clone(), rows[j].clone(), rows[k].clone()]);
        assert!(e.get()["week"].is_null());
    }
    let e = Env::new();
    e.rollout(&[
        quota_line(t, json!("b"), 10080, 98),
        quota_line(t, json!("a"), 10080, 5),
    ]);
    assert!(e.hook("s").is_empty());
}
#[test]
fn partial_tail_search_is_bounded_and_finds_the_week() {
    let t = now();
    for (bytes, expected) in [(70000, true), (4200000, false)] {
        let e = Env::new();
        e.rollout(&[
            quota_line(t - 3, json!("pro"), 10080, 98),
            json!({"pad":"x".repeat(bytes)}),
            quota_line(t, json!("pro"), 300, 10),
        ]);
        assert_eq!(e.hook("x").contains("deny"), expected);
    }
}
#[test]
fn damaged_sibling_cannot_age_a_valid_measurement() {
    for (pct, incoming) in [(97, 5), (5, 97)] {
        for age in [1900, 20] {
            let e = Env::new();
            let d = e.0.path().join("codex with spaces/climit");
            climit::write(&d.join("usage.json"),&json!({"at":now(),"plan":"pro","seven_day":{"used_percentage":pct},"five_hour":{"used_percentage":"oops"}})).unwrap();
            e.rollout(&[quota_line(now() - age, json!("pro"), 10080, incoming)]);
            for _ in 0..2 {
                assert_eq!(e.hook("x").contains("deny"), pct >= 90);
                e.cmd("codex refresh");
                assert_ne!(e.get()["state"], "stale");
            }
        }
    }
}
#[test]
fn invalid_window_clock_does_not_hide_rollout() {
    for n in [5, 98] {
        let e = Env::new();
        let path = e.0.path().join("codex with spaces/climit/usage.json");
        climit::write(
            &path,
            &json!({"at":now(),"seven_day":{"used_percentage":n,"observed_at":"oops"}}),
        )
        .unwrap();
        e.event("valid", 1, 98);
        e.cmd("codex refresh");
        assert!(e.hook("x").contains("deny"));
    }
}
#[test]
fn status_model_switch_uses_trimmed_id_and_forgets_explicit_reset() {
    let e = Env::new();
    let root = e.0.path().join("claude");
    climit::write(
        &root.join("usage-guard/refresh.json"),
        &json!({"retry":now()+600}),
    )
    .unwrap();
    climit::write(&root.join("usage.json"),&json!({"at":now(),"api_at":now(),"seven_day":{"used_percentage":5},"models":[{"name":"Opus","used_percentage":99}]})).unwrap();
    for (model, blocked) in [
        (json!({"id":"claude-opus-4"}), true),
        (json!({"id":"claude-sonnet-4","display_name":""}), false),
        (json!({"id":" claude-opus-4 ","display_name":" "}), true),
        (json!({"display_name":null,"id":"claude-sonnet-4"}), false),
        (json!({"display_name":"Opus"}), true),
        (V::Null, false),
    ] {
        e.run("claude statusline", json!({"session_id":"x","model":model}));
        assert_eq!(
            e.run("claude hook", json!({"session_id":"x"}))
                .contains("deny"),
            blocked
        );
        assert!(!e
            .run("claude hook", json!({"session_id":"y"}))
            .contains("deny"));
    }
}
#[test]
fn short_only_rearms_only_after_observed_recovery() {
    for (client, dir) in [
        ("codex", "codex with spaces/climit"),
        ("claude", "claude"),
        ("agy", "gemini/climit"),
    ] {
        let e = Env::new();
        let d = e.0.path().join(dir);
        climit::write(
            &e.0.path().join("claude/usage-guard/refresh.json"),
            &json!({"retry":now()+600}),
        )
        .unwrap();
        climit::write(&d.join("refresh.json"), &json!({"checked":now()})).unwrap();
        for (n, age, expected) in [
            (95, 0, true),
            (10, 2000, false),
            (95, 0, false),
            (-1, 0, false),
            (95, 0, false),
            (10, 0, false),
            (95, 0, true),
        ] {
            let mut v = json!({"at":now()-age,"id":"gemini"});
            if n >= 0 {
                v["five_hour"] = json!({"used_percentage":n})
            }
            if client == "agy" {
                v = json!({"groups":[v]})
            }
            climit::write(&d.join("usage.json"), &v).unwrap();
            let out = e.run(
                &format!("{client} hook"),
                json!({"session_id":"S","modelName":"gemini","hookEventName":"PreInvocation"}),
            );
            assert_eq!(out.contains("summary.md"), expected, "{client} {n}");
        }
    }
}
#[test]
fn counter_only_groups_cannot_select_or_shadow_a_pool() {
    for (id, m) in [("gemini", "gemini"), ("3p", "claude")] {
        let e = Env::new();
        let dir = e.0.path().join("gemini/climit");
        climit::write(&dir.join("refresh.json"), &json!({"checked":now()})).unwrap();
        let quota = json!({"name":"A","id":id,"at":now(),"seven_day":{"used_percentage":99}});
        let count = json!({"id":id,"name":id,"at":now(),"buckets":[{"remaining_amount":42}]});
        for groups in [
            json!([quota, count]),
            json!([count, quota]),
            json!([quota, quota]),
        ] {
            climit::write(&dir.join("usage.json"), &json!({"groups":groups})).unwrap();
            assert_eq!(
                e.invoke_agy(m)["terminationBehavior"] == "terminate",
                groups[0] != groups[1]
            );
        }
    }
}
#[test]
fn enabling_guard_does_not_resume_a_pause() {
    let e = Env::new();
    e.sample(98, 0, now() + 3600);
    e.cmd("codex off");
    e.cmd("codex pause 30m");
    for _ in 0..2 {
        e.cmd("codex on");
        assert!(e.hook("s").is_empty());
    }
    e.cmd("codex resume");
    assert!(e.hook("s").contains("deny"));
}
#[test]
fn invalid_hook_elements_block_edits() {
    for (client, path) in [
        ("codex", "codex with spaces/hooks.json"),
        ("claude", "claude/settings.json"),
    ] {
        let e = Env::new();
        let f = e.0.path().join(path);
        for entry in [
            V::Null,
            json!({"hooks":42}),
            json!({"hooks":[null]}),
            json!({"hooks":[{"command":42}]}),
        ] {
            let v = json!({"hooks":{"PreToolUse":[entry]}});
            climit::write(&f, &v).unwrap();
            let doctor: V = serde_json::from_str(&e.cmd(&format!("{client} doctor"))).unwrap();
            assert!(doctor["integration"]["hook"].is_null());
            e.fails(&format!("{client} install hook"));
            assert_eq!(climit::read(&f).unwrap(), v);
        }
    }
}
#[test]
fn zero_usage_never_warns() {
    let e = Env::new();
    e.cmd("codex 5");
    e.sample(0, 0, now() + 3600);
    assert!(e.hook("s").is_empty());
    e.sample(1, 0, now() + 3600);
    assert!(!e.hook("s").is_empty());
}
#[test]
fn invalid_snapshot_date_does_not_hide_a_note() {
    let e = Env::new();
    e.cmd("checkpoint");
    let mut item = e.records().remove(0);
    let path = std::path::Path::new(item["summary_path"].as_str().unwrap()).to_owned();
    fs::write(&path, "keep me").unwrap();
    item["created_at"] = json!(i64::MAX);
    climit::write(&path.with_file_name("snapshot.json"), &item).unwrap();
    assert!(e
        .cmd(&format!("handoff export {}", item["id"].as_str().unwrap()))
        .contains("keep me"));
}

#[test]
fn old_model_hint_expires_without_disabling_the_aggregate_stop() {
    use std::time::{Duration, SystemTime};
    let e = Env::new();
    let root = e.0.path().join("claude");
    let dir = root.join("usage-guard");
    climit::write(&dir.join("refresh.json"), &json!({"retry":now()+600})).unwrap();
    let write_usage = |pct| {
        climit::write(&root.join("usage.json"),&json!({"at":now(),"api_at":now(),"seven_day":{"used_percentage":pct},"models":[{"name":"Opus","used_percentage":99}]})).unwrap()
    };
    write_usage(5);
    e.run(
        "claude statusline",
        json!({"session_id":"x","model":{"id":"claude-opus-4"}}),
    );
    let check = || {
        e.run("claude hook", json!({"session_id":"x"}))
            .contains("deny")
    };
    assert!(check());
    let file = fs::read_dir(dir)
        .unwrap()
        .flatten()
        .find(|f| f.file_name().to_string_lossy().starts_with("model-"))
        .unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(file.path())
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(1900))
        .unwrap();
    assert!(!check());
    write_usage(96);
    assert!(check());
}

impl Env {
    fn claude_fixture(&self, week: i64) -> std::path::PathBuf {
        let root = self.0.path().join("claude");
        let t = now();
        climit::write(
            &root.join("usage-guard/refresh.json"),
            &json!({"retry":t+86400}),
        )
        .unwrap();
        climit::write(&root.join("usage.json"),&json!({"at":t-15,"seven_day":{"used_percentage":week,"resets_at":t+600},"five_hour":{"used_percentage":95,"resets_at":t+300}})).unwrap();
        root
    }
}
#[test]
fn expired_or_older_status_updates_never_replace_live_windows() {
    for old in [5, 95] {
        let e = Env::new();
        let root = e.claude_fixture(old);
        let before = fs::read(root.join("usage.json")).unwrap();
        for update in [
            json!({"used_percentage":100-old,"resets_at":now()-1}),
            json!({"used_percentage":100-old,"observed_at":now()-120}),
            json!({"used_percentage":100-old,"observed_at":"oops"}),
        ] {
            e.run(
                "claude statusline",
                json!({"rate_limits":{"seven_day":update}}),
            );
            assert_eq!(e.cmd("claude hook").contains("deny"), old >= 90);
            assert_eq!(fs::read(root.join("usage.json")).unwrap(), before);
        }
    }
}
#[test]
fn partial_claude_updates_keep_independent_clocks() {
    let e = Env::new();
    let root = e.claude_fixture(5);
    let path = root.join("usage.json");
    let original = climit::read(&path).unwrap();
    e.run(
        "claude statusline",
        json!({"rate_limits":{"seven_day":{"used_percentage":7}}}),
    );
    let v = climit::read(&path).unwrap();
    assert_eq!(
        v["five_hour"]["observed_at"].as_i64(),
        original["at"].as_i64()
    );
    assert!(e.cmd("claude hook").contains("summary.md"));
    e.run(
        "claude statusline",
        json!({"rate_limits":{"five_hour":{"used_percentage":2}}}),
    );
    assert!(e.cmd("claude hook").is_empty());
    assert_eq!(
        climit::read(&path).unwrap()["seven_day"]["used_percentage"],
        7.
    );
    let mut stale = v;
    stale["five_hour"]["observed_at"] = json!(now() - 3600);
    climit::write(&path, &stale).unwrap();
    e.run(
        "claude statusline",
        json!({"rate_limits":{"seven_day":{"used_percentage":5}}}),
    );
    assert!(e.cmd("claude hook").is_empty());
}
#[test]
fn optional_config_errors_do_not_block_claude_measurements() {
    for (old, new) in [(5, 98), (98, 5)] {
        let e = Env::new();
        let root = e.claude_fixture(old);
        let cfg = root.join("usage-guard").join("config.json");
        fs::write(&cfg, r#"{"history":"off"}"#).unwrap();
        e.run("claude statusline",json!({"rate_limits":{"seven_day":{"used_percentage":new},"five_hour":{"used_percentage":5}}}));
        assert_eq!(e.cmd("claude hook").contains("deny"), new >= 90);
        assert_eq!(fs::read_to_string(cfg).unwrap(), r#"{"history":"off"}"#);
    }
}
#[test]
fn reset_rounding_is_not_a_new_handoff() {
    let e = Env::new();
    let t = now();
    let dir = e.0.path().join("codex with spaces/climit");
    for (offset, usage, ask) in [
        (0, 91, true),
        (0, 91, false),
        (1, 91, false),
        (2, 91, false),
        (-1, 91, false),
        (0, 5, false),
        (18000, 91, true),
    ] {
        climit::write(&dir.join("usage.json"),&json!({"at":t,"seven_day":{"used_percentage":1},"five_hour":{"used_percentage":usage,"resets_at":t+3600+offset}})).unwrap();
        assert_eq!(e.hook("rounding").contains("summary.md"), ask);
    }
    assert_eq!(e.records().len(), 2);
}
#[test]
fn diagnostics_never_quote_user_toml() {
    let e = Env::new();
    let dir = e.0.path().join("codex with spaces");
    fs::create_dir_all(&dir).unwrap();
    let raw = "title='a'\nbroken = \"FIXTURE_PRIVATE\" extra";
    fs::write(dir.join("config.toml"), raw).unwrap();
    for cmd in [
        "codex doctor",
        "codex install status",
        "codex migrate status",
    ] {
        let out = e.output(cmd, json!({}));
        let stdout = String::from_utf8(out.stdout).unwrap();
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert!(!format!("{stdout}{stderr}").contains("FIXTURE_PRIVATE"));
        if cmd.ends_with("doctor") {
            let doc: V = serde_json::from_str(&stdout).unwrap();
            assert!(doc["integration"]["status"].is_null());
            assert!(doc["integration"]["errors"]["status"]
                .as_str()
                .unwrap()
                .contains("line 2"));
        } else {
            assert!(!out.status.success());
        }
    }
    assert_eq!(fs::read_to_string(dir.join("config.toml")).unwrap(), raw);
}
#[test]
fn diagnostic_settings_and_hook_conflicts_do_not_echo_private_values() {
    let e = Env::new();
    let dir = e.0.path().join("codex with spaces");
    let file = dir.join("climit").join("config.json");
    climit::write(
        &file,
        &json!({"foreign":"FIXTURE_PRIVATE","handoff":{"custom":"FIXTURE_PRIVATE"}}),
    )
    .unwrap();
    climit::write(&dir.join("hooks.json"),&json!({"hooks":{"PreToolUse":[{"hooks":[{"command":"'FIXTURE_PRIVATE/climit' codex hook"}]}]}})).unwrap();
    for cmd in ["codex doctor", "codex json"] {
        assert!(!e.cmd(cmd).contains("FIXTURE_PRIVATE"));
    }
    assert_eq!(climit::read(&file).unwrap()["foreign"], "FIXTURE_PRIVATE");
}
#[test]
fn agy_source_error_reaches_both_cards_and_clears_after_recovery() {
    let e = Env::new();
    e.agy(0);
    e.fails("agy refresh");
    let s: V = serde_json::from_str(&e.cmd("agy json")).unwrap();
    for g in s["groups"].as_array().unwrap() {
        assert_eq!(g["error"], s["error"]);
        assert_eq!(g["blocked"], false);
    }
    e.agy(0);
    let recovered: V = serde_json::from_str(&e.cmd("agy json")).unwrap();
    assert!(recovered["groups"]
        .as_array()
        .unwrap()
        .iter()
        .all(|g| g["error"].is_null()));
}

#[test]
fn journal_keeps_parallel_agents_and_worktrees_distinct() {
    let e = Env::new();
    let base = e.0.path().canonicalize().unwrap();
    let custom = base.join("custom output");
    climit::write(
        &base.join("store/config.json"),
        &json!({"handoff":{"output_dir":custom}}),
    )
    .unwrap();
    e.sample(86, 0, now() + 3600);
    for parent in ["one", "two"] {
        let dir = base.join(parent).join("project");
        fs::create_dir_all(dir.join(".git")).unwrap();
        for agent in ["first", "second"] {
            let response = e.run(
                "codex hook",
                json!({"cwd":dir,"session_id":"shared","agent_id":agent}),
            );
            assert!(response.contains("handoff requested"));
        }
    }
    assert!(e.records().is_empty());
    let all = || serde_json::from_str::<Vec<V>>(&e.cmd("handoff list --all")).unwrap();
    let rows = all();
    assert_eq!(rows.len(), 4);
    assert!(rows
        .windows(2)
        .all(|p| p[0]["created_at"].as_i64() >= p[1]["created_at"].as_i64()));
    assert_eq!(
        rows.iter()
            .map(|r| r["session"].as_str().unwrap())
            .collect::<std::collections::HashSet<_>>()
            .len(),
        4
    );
    assert!(rows.iter().all(|r| r["ready"] == false
        && r.get("changes").is_none()
        && r.get("summary_path").is_none()));
    assert_eq!(e.cmd("claude handoff list --all").trim(), "[]");
    e.fails("handoff list --unknown");
    fs::rename(base.join("one"), base.join("moved")).unwrap();
    assert_eq!(all(), rows);
    let dir = walkdir::WalkDir::new(&custom)
        .into_iter()
        .flatten()
        .find(|f| f.file_name() == "snapshot.json")
        .unwrap()
        .into_path();
    let mut item = climit::read(&dir).unwrap();
    item["project"] = json!(base.join("bogus"));
    climit::write(&dir, &item).unwrap();
    assert_eq!(all().len(), 3);
    fs::write(&dir, "{").unwrap();
    assert_eq!(all().len(), 3);
}

#[test]
fn weekly_only_plan_ignores_the_previous_short_window() {
    for week in [12, 95] {
        let e = Env::new();
        let t = now();
        e.rollout(&[
            quota_line(t - 5, json!("old"), 300, 99),
            quota_line(t - 1, json!("new"), 10080, week),
        ]);
        let reply = e.hook("weekly");
        if week < 90 {
            assert!(reply.is_empty())
        } else {
            let decision: V = serde_json::from_str(&reply).unwrap();
            assert_eq!(decision["hookSpecificOutput"]["permissionDecision"], "deny");
        }
        assert!(e.get()["five_hour"].is_null());
        let text = e.cmd("codex status");
        assert!(text.contains(&format!("week {week}%")) && !text.contains("5h"));
    }
}

#[test]
fn claude_cooldown_keeps_observation_and_blocks_forced_refresh() {
    let e = Env::new();
    let d = e.0.path().join("claude");
    let gate = d.join("usage-guard/refresh.json");
    let t = now();
    let meta = json!({"retry":t+600});
    climit::write(&gate, &meta).unwrap();
    climit::write(
        &d.join("usage.json"),
        &json!({"at":t-240,"api_at":t-240,"seven_day":{"used_percentage":7}}),
    )
    .unwrap();
    let sample: V = serde_json::from_str(&e.cmd("claude json")).unwrap();
    assert_eq!(sample["retry_at"], t + 600);
    assert_eq!(sample["updated_at"], t - 240);
    assert_eq!(sample["week"]["used_percentage"], 7.0);
    assert!(e.fails("claude refresh").contains("429"));
    assert_eq!(climit::read(&gate).unwrap(), meta);

    // A fresh cache after the deadline must clear the UI state without a request.
    climit::write(&gate, &json!({"retry":t-1,"checked":t})).unwrap();
    let recovered: V = serde_json::from_str(&e.cmd("claude json")).unwrap();
    assert_eq!(recovered["refresh"], "cached");
    assert!(recovered["error"].is_null());
    assert!(recovered.get("retry_at").is_none());
}

#[test]
fn handoff_folder_uses_only_the_configured_store() {
    let e = Env::new();
    let root = e.0.path().join("store");
    let request = || -> V {
        serde_json::from_str(&e.run("desktop-bridge", json!({"op":"handoff_root"}))).unwrap()
    };
    assert_eq!(request()["data"], json!(root.join("handoffs")));
    assert!(root.join("handoffs").is_dir());
    let custom = e.0.path().join("My notes");
    let config = root.join("config.json");
    fs::write(
        &config,
        json!({"handoff":{"output_dir":custom}}).to_string(),
    )
    .unwrap();
    assert_eq!(request()["data"], json!(custom));
    assert!(custom.is_dir());
    assert!(!e
        .output("desktop-bridge", json!({"op":"handoff_root","folder":root}))
        .status
        .success());
    fs::write(&config, r#"{"handoff":{"output_dir":"relative"}}"#).unwrap();
    assert!(request()["error"].is_string());
}

#[test]
fn desktop_bridge_isolates_profiles_and_integrations() {
    let a = Env::new();
    let b = Env::new();
    let send = |e: &Env, body: V| {
        let reply: V = serde_json::from_str(&e.run("desktop-bridge", body)).unwrap();
        assert_eq!(reply["protocol"], 1);
        assert!(reply.get("error").is_none(), "{reply}");
        reply["data"].clone()
    };
    assert_eq!(send(&a, json!({"op":"probe"})), climit::VERSION);
    a.event("a", 0, 72);
    b.event("b", 0, 30);
    let get = |e: &Env| send(e, json!({"op":"snapshot","name":"codex","force":false}));
    let change = |key: &str, value: V| {
        send(
            &a,
            json!({"op":"change","name":"codex","key":key,"value":value}),
        )
    };
    change("stop", json!(70));
    assert_eq!(get(&a)["state"], "stop");
    assert_ne!(get(&b)["settings"]["stop"], 70);
    change("hook", json!(true));
    assert_eq!(get(&a)["installed"]["hook"], true);
    assert_eq!(get(&b)["installed"]["hook"], false);
    change("hook", json!(false));
    assert_eq!(get(&a)["installed"]["hook"], false);
    a.cmd("codex checkpoint");
    let rows = send(&a, json!({"op":"records"}));
    let row = &rows["records"][0];
    assert!(row["id"].is_string());
    let doc = send(
        &a,
        json!({"op":"records","folder":row["project"],"id":row["id"]}),
    );
    assert_eq!(doc["summary_error"], false);
    assert_eq!(send(&b, json!({"op":"records"}))["records"], json!([]));
}

#[test]
fn desktop_weekly_thresholds_are_atomic_and_ordered() {
    let e = Env::new();
    let save = |stop: i32, warn: i32, handoff: Option<i32>| -> V {
        serde_json::from_str(&e.run(
            "desktop-bridge",
            json!({
                "op":"change", "name":"codex", "key":"weekly",
                "value":{"stop":stop,"warn_gap":warn,"handoff_gap":handoff}
            }),
        ))
        .unwrap()
    };
    assert!(save(95, 15, Some(10)).get("error").is_none());
    let saved = e.get()["settings"].clone();
    assert_eq!(saved["stop"], 95);
    assert_eq!(saved["warn_gap"], 15);
    assert_eq!(saved["handoff"]["gap"], 10);
    for args in [
        (90, 10, Some(10)),
        (90, 10, Some(11)),
        (90, 10, Some(0)),
        (90, 91, Some(5)),
        (101, 10, Some(5)),
        (90, 10, None),
    ] {
        assert!(save(args.0, args.1, args.2)["error"].is_string());
        assert_eq!(e.get()["settings"], saved);
    }
    // Day one ceiling is ~19.3%. The weekly gap changed from 5 to 10,
    // but daily handoff should still start at ~14.3%.
    e.cmd("codex pace stop");
    let reset = now() + 6 * 86400 + 400;
    e.sample(12, 0, reset);
    assert!(!e.hook("early").contains("handoff requested"));
    e.sample(15, 0, reset);
    assert!(e.hook("due").contains("handoff requested"));
    e.cmd("codex handoff off");
    assert!(save(1, 1, None).get("error").is_none());
    assert_eq!(e.get()["settings"]["handoff"]["gap"], 10);
}

#[test]
fn desktop_and_hook_keep_daily_handoff_independent_of_weekly_edits() {
    // Day one ceiling is ~19.3%. The original gap of 5 makes handoff due at ~14.3%.
    for (weekly_gap, used, due) in [(2, 16, true), (8, 12, false)] {
        let e = Env::new();
        e.cmd("codex pace stop");
        e.sample(used, 0, now() + 600000);
        let bridge = |request| -> V {
            let reply: V = serde_json::from_str(&e.run("desktop-bridge", request)).unwrap();
            assert!(reply.get("error").is_none(), "{reply}");
            reply["data"].clone()
        };
        bridge(json!({"op":"change","name":"codex","key":"weekly",
            "value":{"stop":90,"warn_gap":10,"handoff_gap":weekly_gap}}));
        let s = bridge(json!({"op":"snapshot","name":"codex","force":false}));
        assert_eq!(e.hook("daily").contains("handoff requested"), due);
        assert_eq!(s["handoff_due"], due);
        assert_eq!(s["handoffs"][0]["pool"] == "daily", due);
        assert_eq!(s["settings"]["handoff"]["daily_gap"], 5);
        assert_eq!(s["settings"]["handoff"]["gap"], weekly_gap);
    }
}

#[test]
fn desktop_bridge_rejects_invalid_requests() {
    let e = Env::new();
    for body in [
        json!({"op":"exec"}),
        json!({"op":"records","unexpected":true}),
        json!({"op":"records","folder":"a".repeat(65536)}),
    ] {
        assert!(!e.output("desktop-bridge", body).status.success());
    }
    for body in [
        json!({"op":"change","name":"codex","key":"hook","value":"true"}),
        json!({"op":"change","name":"codex","key":"command","value":"echo"}),
        json!({"op":"snapshot","name":"../foo","force":true}),
    ] {
        let res: V = serde_json::from_str(&e.run("desktop-bridge", body)).unwrap();
        assert!(res["error"].is_string());
        assert!(res.get("data").is_none());
    }
}

impl Env {
    fn prompt(&self, action: V) -> V {
        let reply = self.run("desktop-bridge", json!({"op":"prompt","action":action}));
        serde_json::from_str(&reply).unwrap()
    }
}

#[test]
fn prompt_preview_is_read_only_and_save_applies_to_hooks_and_cli() {
    let e = Env::new();
    let base = e.0.path().join("store");
    let loaded = e.prompt(json!({"kind":"load"}))["data"].clone();
    assert_eq!(loaded["prompt"]["mode"], "default");
    assert!(loaded["builtin"]
        .as_str()
        .unwrap()
        .contains("{summary_path}"));
    let custom = json!({"mode":"custom","text":"Сводка {id} → {summary_path}"});
    let preview = e.prompt(json!({"kind":"preview","prompt":custom}));
    let rendered = preview["data"].as_str().unwrap();
    assert!(rendered.starts_with("Сводка example-record → ") && rendered.ends_with("summary.md"));
    assert!(!base.exists());
    let saved = e.prompt(json!({"kind":"save","prompt":custom,"revision":loaded["revision"]}));
    assert!(saved["data"]["revision"].is_string());
    assert_eq!(e.prompt(json!({"kind":"load"}))["data"]["prompt"], custom);
    let output = e.cmd("handoff");
    let row = &e.records()[0];
    assert!(output.contains(row["id"].as_str().unwrap()) && output.contains("Сводка"));
    e.sample(86, 0, now() + 86400);
    assert!(e.hook("prompt-test").contains("Сводка"));
    assert!(Env::new()
        .cmd("handoff")
        .contains("Climit handoff requested"));
}

#[test]
fn external_prompt_reloads_and_reset_preserves_foreign_data() {
    let e = Env::new();
    let root = e.0.path();
    let config = root.join("store/config.json");
    let foreign = json!({"handoff":{"include_paths":false,"extra":"kept"},"events":{"custom":"UNRELATED_EVENT_VALUE"}});
    climit::write(&config, &foreign).unwrap();
    let file = root.join("my template.md");
    fs::write(&file, "First {id}").unwrap();
    let loaded = e.prompt(json!({"kind":"load"}));
    assert!(!loaded.to_string().contains("UNRELATED_EVENT_VALUE"));
    let prompt = json!({"mode":"external","path":file});
    let save =
        e.prompt(json!({"kind":"save","prompt":prompt,"revision":loaded["data"]["revision"]}));
    assert_eq!(
        e.prompt(json!({"kind":"preview","prompt":prompt}))["data"],
        "First example-record"
    );
    fs::write(&file, "Second {id}").unwrap();
    assert!(e.cmd("handoff").starts_with("Second "));
    fs::write(&file, " ").unwrap();
    assert!(e.cmd("handoff").starts_with("Climit handoff requested"));
    assert!(e.prompt(json!({"kind":"load"}))["data"]["warning"].is_string());
    let reset = e.prompt(
        json!({"kind":"save","prompt":{"mode":"default"},"revision":save["data"]["revision"]}),
    );
    assert!(reset["data"]["revision"].is_string());
    assert_eq!(fs::read_to_string(file).unwrap(), " ");
    assert_eq!(climit::read(&config).unwrap(), foreign);
}

#[test]
fn invalid_or_stale_prompt_edits_keep_settings_intact() {
    let e = Env::new();
    let config = e.0.path().join("store/config.json");
    let revision = e.prompt(json!({"kind":"load"}))["data"]["revision"].clone();
    for prompt in [
        json!({"mode":"custom","text":"   "}),
        json!({"mode":"custom","text":"ы".repeat(4097)}),
        json!({"mode":"external","path":"relative.md"}),
        json!({"mode":"external","path":e.0.path().join("missing.md")}),
    ] {
        assert!(
            e.prompt(json!({"kind":"save","prompt":prompt,"revision":revision}))["error"]
                .is_string()
        );
        assert!(!config.exists());
    }
    climit::write(&config, &json!({"keep":1})).unwrap();
    let stale = e.prompt(
        json!({"kind":"save","prompt":{"mode":"custom","text":"edit"},"revision":revision}),
    );
    assert!(stale["error"].as_str().unwrap().contains("changed"));
    assert_eq!(climit::read(&config).unwrap(), json!({"keep":1}));
    for raw in ["{", r#"{"handoff":123}"#, r#"{"a":1,"a":2}"#] {
        fs::write(&config, raw).unwrap();
        assert!(e.prompt(json!({"kind":"load"}))["error"].is_string());
        assert_eq!(fs::read_to_string(&config).unwrap(), raw);
    }
}

#[test]
fn claude_failed_login_is_cached_without_counting_http_requests() {
    let e = Env::new();
    let root = e.0.path().join("claude");
    let gate = root.join("usage-guard/refresh.json");
    climit::write(
        &root.join(".credentials.json"),
        &json!({"claudeAiOauth":{"expiresAt":0}}),
    )
    .unwrap();
    let read = || serde_json::from_str::<V>(&e.cmd("claude json")).unwrap();
    let first = read();
    assert!(first["error"].as_str().unwrap().contains("Sign in"));
    let cached = read();
    assert_eq!(first["error"], cached["error"]);
    assert_eq!(
        cached["diagnostics"]["next_check_at"],
        climit::read(&gate).unwrap()["checked"].as_i64().unwrap() + 300
    );
    assert_eq!(
        cached["diagnostics"]["last_24h"],
        json!({"checks":1,"requests":0,"errors":1,"successful":0,"rate_limited":0})
    );
    assert!(e.fails("claude refresh").contains("Sign in"));
    assert_eq!(read()["diagnostics"], cached["diagnostics"]);
}

#[test]
fn claude_cooldown_diagnostics_and_hook_safety() {
    let e = Env::new();
    let root = e.0.path().join("claude");
    let dir = root.join("usage-guard");
    let t = now();
    climit::write(
        &dir.join("refresh.json"),
        &json!({"retry":t+300,"checked":t}),
    )
    .unwrap();
    let checks = dir.join("checks.json");
    climit::write(
        &checks,
        &json!([[t-86400,"Ok"],[t-1200,"Ok"],[t,{"Http":429}]]),
    )
    .unwrap();
    let sample = |pct, age| {
        climit::write(
            &root.join("usage.json"),
            &json!({"at":t-age,"api_at":t-age,"seven_day":{"used_percentage":pct}}),
        )
        .unwrap()
    };
    sample(92, 30);
    let read = || serde_json::from_str::<V>(&e.cmd("claude json")).unwrap();
    let current = read();
    assert_eq!(
        current["diagnostics"]["last_24h"],
        json!({"checks":2,"requests":2,"errors":1,"successful":1,"rate_limited":1})
    );
    assert_eq!(current["diagnostics"]["next_check_at"], t + 300);
    assert_eq!(read()["diagnostics"], current["diagnostics"]);
    fs::remove_file(&checks).unwrap();
    fs::create_dir(&checks).unwrap();
    assert!(e.cmd("claude hook").contains("deny"));
    sample(92, 1900);
    assert!(e.cmd("claude hook").is_empty());
    assert_eq!(read()["state"], "stale");
}

#[test]
fn claude_status_line_wins_and_disabled_history_skips_check_log() {
    let e = Env::new();
    let dir = e.0.path().join("claude/usage-guard");
    e.cmd("claude history off");
    e.run(
        "claude statusline",
        json!({"rate_limits":{"seven_day":{"used_percentage":37}}}),
    );
    let read = || serde_json::from_str::<V>(&e.cmd("claude json")).unwrap();
    let sample = read();
    assert_eq!(sample["source"], "statusline");
    assert_eq!(sample["refresh"], "cached");
    assert!(!dir.join("refresh.json").exists());
    e.fails("claude refresh");
    assert!(read()["diagnostics"]["last_24h"].is_null());
    assert!(!dir.join("checks.json").exists());
}
