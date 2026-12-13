use anyhow::{bail, Context, Result};
use climit::*;
use serde_json::{json, Value};
fn main() -> Result<()> {
    let mut args = std::env::args().skip(1).peekable();
    let explicit = if matches!(
        args.peek().map(String::as_str),
        Some("claude" | "codex" | AGY | "agy")
    ) {
        Some(Profile::new(&args.next().unwrap())?.name)
    } else {
        None
    };
    let cmd = args.next().unwrap_or_default();
    let max_args = match cmd.as_str() {
        "handoff"
            if matches!(
                args.peek().map(String::as_str),
                Some("gap" | "list" | "save" | "show" | "export")
            ) =>
        {
            2
        }
        "pace" if args.peek().is_some_and(|s| s == "slack") => 2,
        "handoff" | "install" | "uninstall" | "migrate" | "pace" | "pause" | "history"
        | "notify" | "warnings" | "warn" => 1,
        _ => 0,
    };
    anyhow::ensure!(
        args.len() <= max_args,
        "Unexpected argument. See climit help"
    );
    let arg = args.next().unwrap_or_default();
    match cmd.as_str() {
        "version" | "--version" | "-v" => {
            println!("climit {VERSION}");
            return Ok(());
        }
        "help" | "--help" | "-h" => {
            println!("{}", include_str!("help.txt"));
            return Ok(());
        }
        "checkpoint" | "handoff" if !matches!(arg.as_str(), "on" | "off" | "gap") => {
            return handoff::cli(explicit, &cmd, &arg, args.next().as_deref())
        }
        _ => (),
    }
    let p = if let Some(name) = explicit {
        Profile::new(name)?
    } else {
        let mut clients = PRODUCTS
            .into_iter()
            .map(Profile::new)
            .collect::<Result<Vec<_>>>()?;
        clients.retain(Profile::detected);
        if matches!(cmd.as_str(), "" | "status" | "json") {
            let mut result = json!({});
            let mut valid = 0;
            let samples = std::thread::scope(|scope| {
                let jobs: Vec<_> = clients
                    .iter()
                    .map(|p| scope.spawn(move || p.measure("", None, false, false)))
                    .collect();
                jobs.into_iter()
                    .map(|job| {
                        job.join()
                            .unwrap_or_else(|_| Err(anyhow::anyhow!("Profile read failed")))
                    })
                    .collect::<Vec<_>>()
            });
            for (p, sample) in clients.iter().zip(samples) {
                match sample {
                    Ok(s) => {
                        valid += 1;
                        if cmd == "json" {
                            result[p.name] = s;
                        } else {
                            show(&s)
                        }
                    }
                    Err(e) => {
                        eprintln!("{}: {e}", p.name);
                        result[p.name] = json!({"state":"unknown","error":e.to_string()});
                    }
                }
            }
            if cmd == "json" {
                println!("{result}")
            }
            anyhow::ensure!(clients.is_empty() || valid > 0, "No readable profiles");
            return Ok(());
        }
        anyhow::ensure!(
            clients.len() == 1,
            "Choose a client: climit claude, codex or agy"
        );
        clients.pop().unwrap()
    };
    let name = p.name;
    let exe = integration_path(std::env::current_exe()?);
    match cmd.as_str() {
        "handoff" => handoff::cli(Some(name), &cmd, &arg, args.next().as_deref())?,
        "install" | "uninstall" | "migrate" => {
            p.configure(&exe, &arg, cmd != "uninstall", cmd == "migrate")?;
            if p.name == AGY {
                println!("Restart Antigravity and agy. Check /hooks in agy.");
            } else if name == "codex" {
                println!("Restart Codex and check /hooks.");
            } else {
                println!("Restart Claude Code.");
            }
        }
        "doctor" => {
            let mut report = json!({"version":VERSION,"root":p.root,"integration":p.installed(&exe),"settings":p.config()?,"usage":p.usage.exists()});
            if p.name == AGY {
                report["agy"] = json!(agy_executable().ok());
                report["detected"] = json!(p.detected());
            }
            println!("{report}")
        }
        "hook" | "statusline" => {
            let v = serde_json::from_reader(std::io::stdin())?;
            if cmd == "hook" {
                let out = p.hook(&v)?;
                if p.name == AGY && out.is_null() {
                    println!("{{}}")
                } else if !out.is_null() {
                    println!("{out}")
                }
            } else {
                println!("{}", p.statusline(&v)?)
            }
        }
        "history" if !arg.is_empty() => p.change("history", toggle(&arg)?)?,
        "" | "status" | "json" | "refresh" | "forecast" | "history" => {
            let force = cmd == "refresh";
            anyhow::ensure!(!force || p.detected(), "{name} profile not found");
            let s = p.measure("", None, force, cmd == "history" || force)?;
            if cmd == "history" {
                if let Some(e) = s["history_error"].as_str() {
                    bail!("{e}")
                }
                if s["settings"]["history"] == false {
                    println!("{}", if name == AGY { "{}" } else { "[]" });
                    return Ok(());
                }
            }
            if force {
                if let Some(e) = s["error"].as_str() {
                    bail!("{e}")
                }
            }
            match cmd.as_str() {
                "json" => println!("{s}"),
                "forecast" | "history" if p.name == AGY => {
                    let mut values = json!({});
                    for g in s["groups"].as_array().into_iter().flatten() {
                        if let Some(id) = g["id"].as_str() {
                            if cmd == "history" {
                                if let Some(err) = g["history_error"].as_str() {
                                    eprintln!("{id}: {err}");
                                }
                            }
                            values[id] = g[&cmd].clone()
                        }
                    }
                    println!("{values}")
                }
                "forecast" | "history" => println!("{}", s[&cmd]),
                _ => show(&s),
            }
        }
        "pause" => {
            let duration = if arg.is_empty() { "1h" } else { &arg };
            let mult = match duration.chars().last() {
                Some('m') => 60,
                Some('h') => 3600,
                Some('d') => 86400,
                _ => bail!("Use 30m, 1h or 1d"),
            };
            let seconds = duration[..duration.len() - 1]
                .parse::<i64>()?
                .checked_mul(mult)
                .filter(|n| *n > 0)
                .context("Invalid duration")?;
            let until = now().checked_add(seconds).context("Invalid duration")?;
            p.change("pause_until", json!(until))?
        }
        "resume" => p.change("pause_until", json!(0))?,
        "on" | "off" => p.change("enabled", json!(cmd == "on"))?,
        "notify" | "warnings" => p.change(&cmd, toggle(&arg)?)?,
        "pace" if arg == "slack" => p.change(
            "pace_slack",
            serde_json::from_str(&args.next().context("Missing slack")?)?,
        )?,
        "pace" => p.change("pace", Value::String(arg))?,
        "warn" => p.change("warn_gap", json!(arg.parse::<i64>()?))?,
        _ => {
            let n = cmd.parse::<i64>().context("Try climit help")?;
            if cmd.starts_with(['+', '-']) {
                return p.adjust_stop(n);
            }
            p.change("stop", json!(n))?
        }
    }
    Ok(())
}
fn show(s: &Value) {
    show_with_parent(s, &Value::Null)
}
fn show_with_parent(s: &Value, parent_error: &Value) {
    if let Some(groups) = s["groups"].as_array() {
        println!("Antigravity · agy");
        for g in groups {
            show_with_parent(g, &s["error"])
        }
        if let Some(e) = s["error"].as_str() {
            eprintln!("{e}")
        }
        if groups.is_empty() {
            println!("  No quota groups available")
        }
        return;
    }
    let pct = |v: &Value| {
        v.as_f64()
            .map(|p| {
                if p > 0. && p < 0.01 {
                    "<0.01%".into()
                } else if p.fract() == 0. {
                    format!("{p:.0}%")
                } else {
                    format!("{p:.2}%")
                }
            })
            .unwrap_or("—".into())
    };
    let mut parts = vec![
        s["name"]
            .as_str()
            .or(s["product"].as_str())
            .unwrap()
            .to_owned(),
        s["state"].as_str().unwrap().to_owned(),
    ];
    for (name, key) in [("week", "week"), ("5h", "five_hour")] {
        let used = &s[key]["used_percentage"];
        if used.is_number() {
            parts.push(format!("{name} {}", pct(used)));
        }
    }
    parts.push(format!("stop {}", pct(&s["stop"])));
    println!("{}", parts.join(" · "));
    if let Some(e) = s["error"].as_str().filter(|_| &s["error"] != parent_error) {
        eprintln!("{e}")
    }
}

fn toggle(arg: &str) -> Result<Value> {
    match arg {
        "on" => Ok(json!(true)),
        "off" => Ok(json!(false)),
        _ => bail!("Use on or off"),
    }
}

// Homebrew resolves the executable to a versioned keg. Persist its opt link
// only after checking that the link really selects this executable.
fn integration_path(exe: std::path::PathBuf) -> std::path::PathBuf {
    if let Some(cellar) = exe.ancestors().nth(4).filter(|dir| dir.ends_with("Cellar")) {
        if let Some(root) = cellar.parent() {
            let stable = root.join("opt/climit-cli/bin/climit");
            if stable.canonicalize().as_ref().is_ok_and(|p| p == &exe) {
                return stable;
            }
        }
    }
    exe
}
