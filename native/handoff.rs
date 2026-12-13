//! Portable records. No model calls, transcript access or project configuration discovery.
use super::*;
use sha2::{Digest, Sha256};
use std::io::{Read, Seek};
use std::process::{Command, Stdio};

const TEMPLATE: &str = concat!(
    "Follow the project's existing handoff instructions and format. Otherwise write concise Markdown ",
    "covering the goal and constraints, completed work, important decisions and reasons, pending work ",
    "and other active agents, verification results, blockers, and the next concrete step. ",
    "Distinguish facts from assumptions. Never include secrets, raw transcripts or private reasoning."
);
const MAX: u64 = 128 * 1024;
fn hash(v: V) -> String {
    format!("{:x}", Sha256::digest(v.to_string()))[..24].to_string()
}
fn home() -> Result<PathBuf> {
    let root = env::var_os("CLIMIT_HOME")
        .map(PathBuf::from)
        .unwrap_or(dirs::home_dir().context("Missing home")?.join(".climit"));
    ensure!(root.is_absolute(), "CLIMIT_HOME must be absolute");
    Ok(root)
}
fn absolute(v: &V) -> Result<PathBuf> {
    let s = v.as_str().context("Expected a path")?;
    let p = if let Some(rest) = s.strip_prefix("~/") {
        dirs::home_dir().context("Missing home")?.join(rest)
    } else {
        PathBuf::from(s)
    };
    ensure!(p.is_absolute(), "Use an absolute path or ~/");
    Ok(p)
}
fn project(input: &V) -> Result<PathBuf> {
    if input["cwd"].as_str().is_none_or(str::is_empty)
        && input["workspacePaths"]
            .as_array()
            .is_some_and(|a| a.len() > 1)
    {
        anyhow::bail!("Ambiguous workspace. Supply cwd")
    }
    let dir = input["cwd"]
        .as_str()
        .or(input["workspacePaths"][0].as_str())
        .or(input["workspace"]["current_dir"].as_str())
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or(env::current_dir()?)
        .canonicalize()?;
    Ok(dir
        .ancestors()
        .find(|p| p.join(".git").exists())
        .unwrap_or(&dir)
        .to_path_buf())
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    if !root.join(".git").exists() {
        return None;
    }
    let mut c = Command::new("git");
    c.current_dir(root)
        .args([
            "--no-optional-locks",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.untrackedCache=false",
        ])
        .args(args);
    let bytes = process::run(c, Stdio::null(), 200, MAX).ok()?;
    Some(String::from_utf8(bytes).ok()?.trim_end().to_string())
}
struct Store {
    root: PathBuf,
    project: PathBuf,
    options: V,
}
impl Store {
    fn open(project: PathBuf) -> Result<Self> {
        let base = home()?;
        safe_dir(&base)?;
        let config = base.join("config.json");
        no_link(&config)?;
        let options = read(&config)?;
        let output = match options["handoff"].get("output_dir") {
            Some(path) => absolute(path)?,
            None => base.join("handoffs"),
        };
        let root = output.join(hash(json!(project)));
        safe_dir(&root)?;
        Ok(Self {
            root,
            project,
            options,
        })
    }
    fn record(&self, id: &str) -> Result<PathBuf> {
        ensure!(
            id.len() == 24 && id.bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid handoff ID"
        );
        let path = self.root.join(id);
        safe_dir(&path)?;
        no_link(&path.join("snapshot.json"))?;
        no_link(&path.join("summary.md"))?;
        ensure!(
            path.join("snapshot.json").is_file(),
            "Unknown ID in this project"
        );
        Ok(path)
    }
    fn capture(&self, mut event: V) -> Result<V> {
        let id = hash(json!([
            event,
            chrono::Utc::now().timestamp_nanos_opt(),
            std::process::id()
        ]));
        let dir = self.root.join(&id);
        safe_dir(&dir)?;
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(&self.root)?;
        builder.recursive(false).create(&dir)?;
        event["id"] = json!(id);
        event["project"] = json!(self.project);
        event["created_at"] = json!(now());
        event["branch"] = json!(git(&self.project, &["branch", "--show-current"]));
        event["commit"] = json!(git(&self.project, &["rev-parse", "--verify", "HEAD"]));
        if self.options["handoff"]["include_paths"] != false {
            event["changes"] = json!(git(
                &self.project,
                &[
                    "status",
                    "--porcelain=v1",
                    "--untracked-files=normal",
                    "--ignore-submodules=all"
                ]
            ));
        }
        event["summary_path"] = json!(dir.join("summary.md"));
        write(&dir.join("snapshot.json"), &event)?;
        Ok(event)
    }
    fn instruction(&self, event: &V) -> String {
        let template = absolute(&self.options["handoff"]["prompt_file"])
            .ok()
            .filter(|p| p.is_file())
            .and_then(|path| fs::File::open(path).ok())
            .and_then(|f| {
                let mut s = String::new();
                f.take(8193).read_to_string(&mut s).ok()?;
                (s.len() <= 8192 && !s.trim().is_empty()).then_some(s)
            });
        if let Some(text) = template {
            return text
                .replace("{id}", event["id"].as_str().unwrap())
                .replace("{summary_path}", event["summary_path"].as_str().unwrap());
        }
        let cli = env::current_exe().unwrap_or_else(|_| PathBuf::from("climit"));
        format!(
            concat!(
                "Climit handoff requested. ",
                "{} Save the summary to {} or pipe Markdown to the executable {:?} with arguments ",
                "`handoff save {}` from the same project. If sandbox permissions prevent saving, ",
                "give the summary to the user directly."
            ),
            TEMPLATE,
            event["summary_path"],
            cli,
            event["id"].as_str().unwrap()
        )
    }
    fn action(&self, path: &V, event: &V) -> Result<()> {
        let mut cmd = Command::new(absolute(path)?);
        cmd.current_dir(home()?)
            .env("CLIMIT_EVENT", event["event"].as_str().unwrap_or_default());
        let mut data = tempfile::tempfile()?;
        serde_json::to_writer(&mut data, event)?;
        data.rewind()?;
        process::run(cmd, Stdio::from(data), 400, 0)?;
        Ok(())
    }
    fn notify(&self, event: &V) {
        if let Some(path) = self.options["events"].get(event["event"].as_str().unwrap_or_default())
        {
            if let Err(e) = self.action(path, event) {
                eprintln!("climit event: {e}")
            }
        }
    }
    fn save(&self, id: &str, body: &str) -> Result<()> {
        ensure!(
            !body.trim().is_empty() && body.len() <= MAX as usize,
            "Expected 1–131072 bytes of Markdown"
        );
        let dir = self.record(id)?;
        let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
        tmp.write_all(body.as_bytes())?;
        tmp.persist_noclobber(dir.join("summary.md"))
            .context("Could not save a new summary")?;
        Ok(())
    }
    fn listing(&self) -> Result<Vec<V>> {
        let mut records = vec![];
        if self.root.is_dir() {
            for f in fs::read_dir(&self.root)?.flatten() {
                if !f.file_type().is_ok_and(|t| t.is_dir()) {
                    continue;
                }
                let path = f.path().join("snapshot.json");
                if no_link(&path).is_err() || !path.is_file() {
                    continue;
                }
                if let Ok(mut item) = read(&path) {
                    if !item.is_object() {
                        continue;
                    }
                    item["ready"] = json!(
                        Self::summary(&f.path().join("summary.md")).is_ok_and(|v| v.is_some())
                    );
                    records.push(item)
                }
            }
        }
        records.sort_by_key(|r| std::cmp::Reverse(r["created_at"].as_i64()));
        Ok(records)
    }
    fn summary(path: &Path) -> Result<Option<String>> {
        no_link(path)?;
        if !path.try_exists()? {
            return Ok(None);
        }
        let metadata = path.symlink_metadata()?;
        ensure!(metadata.is_file(), "Expected a regular Markdown file");
        ensure!(metadata.len() <= MAX, "Summary exceeds 128 KiB");
        let mut text = String::new();
        fs::File::open(path)?
            .take(MAX + 1)
            .read_to_string(&mut text)?;
        ensure!(text.len() <= MAX as usize, "Summary exceeds 128 KiB");
        Ok((!text.trim().is_empty()).then_some(text))
    }
    fn document(&self, id: &str) -> Result<String> {
        let dir = self.record(id)?;
        let v = read(&dir.join("snapshot.json"))?;
        let body = Self::summary(&dir.join("summary.md"))?
            .unwrap_or_else(|| "Technical snapshot only. No agent summary was saved.".into());
        let captured = v["created_at"]
            .as_i64()
            .and_then(|at| chrono::DateTime::from_timestamp(at, 0))
            .map(|date| date.naive_utc().to_string())
            .unwrap_or_else(|| "unknown".to_owned());
        Ok(format!("# Climit handoff\n\n{body}\n\n## Technical snapshot\n\nProvider: {}  \nCaptured: {} UTC  \nBranch: {}  \nCommit: {}\n\nChanged paths at capture time (verify against the current worktree):\n\n{}\n",v["product"].as_str().unwrap_or("unknown"),captured,v["branch"].as_str().unwrap_or("unknown"),v["commit"].as_str().unwrap_or("unknown"),v["changes"].as_str().unwrap_or("Unavailable").lines().map(|x|format!("    {x}")).collect::<Vec<_>>().join("\n")))
    }
}

pub fn cli(provider: Option<&str>, cmd: &str, arg: &str, id: Option<&str>) -> Result<()> {
    match arg {
        "on" | "off" if cmd == "handoff" => {
            return Profile::new(provider.context("Choose a provider")?)?
                .change("handoff_enabled", json!(arg == "on"))
        }
        "gap" if cmd == "handoff" => {
            return Profile::new(provider.context("Choose a provider")?)?.change(
                "handoff_gap",
                json!(id.context("Missing gap")?.parse::<i64>()?),
            )
        }
        _ => (),
    }
    let store = Store::open(project(&V::Null)?)?;
    match arg {
        "" => {
            let event = store.capture(json!({"event":cmd,"product":provider,"manual":true}))?;
            if cmd == "handoff" {
                println!("{}", store.instruction(&event))
            } else {
                println!("{event}")
            }
        }
        "list" => println!("{}", json!(store.listing()?)),
        "show" | "export" => print!("{}", store.document(id.context("Pass a handoff ID")?)?),
        "save" => {
            let mut text = String::new();
            std::io::stdin().take(MAX + 1).read_to_string(&mut text)?;
            store.save(id.context("Pass a handoff ID")?, &text)?
        }
        _ => anyhow::bail!("See climit help"),
    }
    Ok(())
}

use crate::policy::{Decision, Trigger};
use std::collections::BTreeMap;

pub(crate) fn no_link(path: &Path) -> Result<()> {
    match path.symlink_metadata() {
        Ok(meta) => {
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                ensure!(
                    meta.file_attributes() & 0x400 == 0,
                    "Refusing reparse point {}",
                    path.display()
                );
            }
            ensure!(!meta.is_symlink(), "Refusing link {}", path.display());
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    Ok(())
}
pub(crate) fn safe_dir(dir: &Path) -> Result<()> {
    ensure!(
        dir.is_absolute()
            && !dir
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir)),
        "Use an absolute directory without .."
    );
    no_link(dir)?;
    let parent = dir
        .ancestors()
        .find(|p| p.exists())
        .context("Missing parent")?
        .canonicalize()?;
    ensure!(
        !parent.ancestors().any(|p| p.join(".git").exists()),
        "Choose a location outside Git worktrees"
    );
    Ok(())
}

pub(crate) struct SessionIdentity {
    project: PathBuf,
    pub fingerprint: Option<String>,
}
impl SessionIdentity {
    pub fn from_input(input: &V) -> Result<Self> {
        let project = project(input)?;
        let session = ["session_id", "conversationId", "transcript_path"]
            .into_iter()
            .find_map(|k| {
                input[k]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(|s| json!([k, s]))
            })
            .or_else(|| {
                env::var("CLIMIT_SESSION_ID")
                    .ok()
                    .filter(|s| !s.is_empty())
                    .map(|s| json!(["external", s]))
            });
        let agent = ["agent_id", "agentId"]
            .into_iter()
            .find_map(|k| input[k].as_str().filter(|s| !s.is_empty()));
        let fingerprint = session.map(|id| hash(json!([project, id, agent])));
        Ok(Self {
            project,
            fingerprint,
        })
    }
}

// One delivery record per event and quota pool. Unknown windows rearm only
// after an observed return below threshold, never on a failed refresh.
#[derive(serde::Serialize, serde::Deserialize)]
struct Stamp {
    until: Option<i64>,
}
type Ledger = BTreeMap<String, Stamp>;
pub(crate) struct Delivery {
    pub warn: bool,
    pub prompt: Option<String>,
}
pub(crate) fn observe(
    p: &Profile,
    identity: SessionIdentity,
    s: &V,
    d: &Decision,
) -> Result<Delivery> {
    let mut delivery = Delivery {
        warn: false,
        prompt: None,
    };
    let mut events = vec![];
    let stop = Trigger {
        pool: d.trigger.clone(),
        reset: d.trigger_reset,
    };
    if d.blocked {
        events.push(("on_stop", &stop))
    }
    if let Some(window) = &d.warning_window {
        events.push(("on_warning", window))
    }
    for window in &d.handoffs {
        events.push(("on_handoff", window))
    }
    let session = identity
        .fingerprint
        .map(|id| hash(json!([p.root, p.name, s["id"], id])));
    if events.is_empty() && (session.is_none() || d.recovered.is_empty()) {
        return Ok(delivery);
    }
    let store = Store::open(identity.project)?;
    let enabled = s["settings"]["handoff"]["enabled"] != false;
    if d.blocked && !enabled && store.options["events"]["on_stop"].is_null() {
        return Ok(delivery);
    }
    let mut ledger = Ledger::new();
    let mut guard = None;
    let mut state_file = None;
    if let Some(id) = &session {
        let path = store.root.join(format!(".events-{id}.json"));
        if events.is_empty() && !path.exists() {
            return Ok(delivery);
        }
        fs::create_dir_all(&store.root)?;
        let lock = path.with_extension("lock");
        no_link(&lock)?;
        no_link(&path)?;
        let file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(lock)?;
        match fs2::FileExt::try_lock_exclusive(&file) {
            Ok(()) => (),
            Err(e) if e.raw_os_error() == fs2::lock_contended_error().raw_os_error() => {
                return Ok(delivery)
            }
            Err(e) => return Err(e.into()),
        }
        guard = Some(file);
        ledger = serde_json::from_value(read(&path)?).context("Invalid event ledger")?;
        state_file = Some(path);
    }
    let key = |event: &str, window: &Trigger| hash(json!([event, window.pool]));
    let t = now();
    let before = ledger.len();
    ledger.retain(|id, stamp| match stamp.until {
        Some(end) => end > t,
        None => !d.recovered.iter().any(|(event, w)| key(event, w) == *id),
    });
    // Relative reset times are rounded by clients. Compare to the original
    // delivery, never to the last correction, so small shifts cannot accumulate.
    const RESET_ROUNDING_SECONDS: u64 = 2;
    let pending: Vec<_> = events
        .into_iter()
        .filter(|(event, w)| {
            ledger
                .get(&key(event, w))
                .is_none_or(|stamp| match (stamp.until, w.reset) {
                    (Some(a), Some(b)) => a.abs_diff(b) > RESET_ROUNDING_SECONDS,
                    (a, b) => a != b,
                })
        })
        .collect();
    if pending.is_empty() {
        if before != ledger.len() {
            if let Some(path) = state_file {
                write(&path, &json!(ledger))?
            }
        }
        return Ok(delivery);
    }
    // Prefer handoff over a simultaneous warning. Use policy order within each kind.
    let (event, w) = *pending
        .iter()
        .find(|(kind, _)| *kind == "on_handoff")
        .unwrap_or(&pending[0]);
    let mut item = json!({"event":event,"session":session,"product":p.name,"project":store.project,
        "state":d.alert,"group":s["id"],"trigger":w.pool,"reset_at":w.reset,
        "week":s["week"],"five_hour":s["five_hour"],"stop":s["stop"]});
    if enabled {
        item = store.capture(item)?;
    }
    for (name, window) in &pending {
        ledger.insert(
            key(name, window),
            Stamp {
                until: window.reset,
            },
        );
        delivery.warn |= *name == "on_warning";
    }
    if let Some(path) = state_file {
        write(&path, &json!(ledger))?
    }
    drop(guard);
    if event == "on_handoff" {
        delivery.prompt = Some(store.instruction(&item))
    }
    for kind in ["on_warning", "on_handoff", "on_stop"] {
        if let Some((_, window)) = pending.iter().find(|(k, _)| *k == kind) {
            item["event"] = json!(kind);
            item["trigger"] = json!(window.pool);
            item["reset_at"] = json!(window.reset);
            store.notify(&item);
        }
    }
    Ok(delivery)
}
