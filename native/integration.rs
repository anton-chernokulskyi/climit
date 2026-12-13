use super::*;
use toml_edit::{value, Array, DocumentMut, Item, Table};
const FIELDS: [&str; 5] = [
    "model-with-reasoning",
    "current-dir",
    "context-remaining",
    "five-hour-limit",
    "weekly-limit",
];
// Stage every edit before touching client files. A write failure restores
// earlier files, provided nobody else edited them in the meantime.
#[derive(Default)]
struct Plan(Vec<Edit>);
struct Edit {
    path: PathBuf,
    before: Option<Vec<u8>>,
    after: Option<Vec<u8>>,
}
fn bytes(p: &Path) -> Result<Option<Vec<u8>>> {
    ensure!(
        !p.is_symlink(),
        "Refusing to replace symlink {}",
        p.display()
    );
    match fs::read(p) {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
fn apply(path: &Path, data: Option<&[u8]>) -> Result<()> {
    match data {
        Some(b) => atomic(path, b),
        None => Ok(fs::remove_file(path)?),
    }
}
impl Plan {
    fn stage(&mut self, path: PathBuf, before: Option<Vec<u8>>, after: Option<Vec<u8>>) {
        if before != after {
            self.0.push(Edit {
                path,
                before,
                after,
            });
        }
    }
    fn commit(self) -> Result<()> {
        // Validate the entire plan before the first backup or replacement.
        for edit in &self.0 {
            handoff::safe_dir(edit.path.parent().context("Missing settings directory")?)?;
            handoff::no_link(&edit.path)?;
        }
        for edit in &self.0 {
            if let Some(old) = &edit.before {
                let mut backup = tempfile::Builder::new()
                    .prefix(&format!(
                        "{}.bak-",
                        edit.path.file_name().unwrap().to_string_lossy()
                    ))
                    .tempfile_in(edit.path.parent().unwrap())?;
                backup.write_all(old)?;
                backup.keep()?;
            }
        }
        for (i, e) in self.0.iter().enumerate() {
            let result = (|| -> Result<()> {
                ensure!(
                    bytes(&e.path)? == e.before,
                    "Concurrent edit to {}",
                    e.path.display()
                );
                apply(&e.path, e.after.as_deref())
            })();
            if let Err(error) = result {
                for prev in self.0[..i].iter().rev() {
                    if bytes(&prev.path)? == prev.after {
                        apply(&prev.path, prev.before.as_deref())
                            .context("Rollback failed. Check backups")?;
                    }
                }
                return Err(error);
            }
        }
        Ok(())
    }
}
// After serde validates syntax, count members before and after decoding.
// A repeated key (including an escaped spelling) collapses a member. Refuse
// numbers whose spelling cannot survive the serializer without rounding.
fn check_json(raw: &[u8], value: &V, rewriting: bool) -> Result<()> {
    fn members(v: &V) -> usize {
        match v {
            V::Object(m) => m.len() + m.values().map(members).sum::<usize>(),
            V::Array(a) => a.iter().map(members).sum(),
            _ => 0,
        }
    }
    let mut keys = 0;
    let mut i = 0;
    while i < raw.len() {
        match raw[i] {
            b'"' => {
                i += 1;
                while raw[i] != b'"' {
                    if raw[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
            }
            b':' => keys += 1,
            b'-' | b'0'..=b'9' if rewriting => {
                let start = i;
                while i < raw.len()
                    && matches!(raw[i], b'0'..=b'9' | b'.' | b'-' | b'+' | b'e' | b'E')
                {
                    i += 1;
                }
                let token = std::str::from_utf8(&raw[start..i])?;
                let n: serde_json::Number = token.parse()?;
                ensure!(
                    n.to_string() == token,
                    "Cannot safely rewrite a numeric value. File kept unchanged"
                );
                continue;
            }
            _ => (),
        }
        i += 1;
    }
    ensure!(
        keys == members(value),
        "Duplicate JSON key. File kept unchanged"
    );
    Ok(())
}
pub(super) fn load(path: &Path) -> Result<(Option<Vec<u8>>, V)> {
    load_json(path, true)
}
pub(super) fn load_json(path: &Path, rewriting: bool) -> Result<(Option<Vec<u8>>, V)> {
    let old = bytes(path)?;
    let data: V = serde_json::from_slice(old.as_deref().unwrap_or(b"{}"))?;
    ensure!(data.is_object(), "Expected object in {}", path.display());
    if let Some(raw) = &old {
        check_json(raw, &data, rewriting)?;
    }
    Ok((old, data))
}
fn other_guard(cmd: &str, name: &str) -> bool {
    cmd.ends_with(&format!(" {name} hook"))
        && (cmd.contains("/climit' ") || cmd.contains("/climit.exe\" "))
}
fn command(path: &Path, product: &str, action: &str) -> Result<String> {
    let path = path.to_str().context("Non-UTF8 executable path")?;
    #[cfg(unix)]
    let exe = format!("'{}'", path.replace('\'', "'\"'\"'"));
    #[cfg(windows)]
    let exe = format!("\"{}\"", path.replace('\\', "/"));
    Ok(format!("{exe} {product} {action}"))
}
// Older builds stored the invocation path. Recognize an alias only when the
// complete entry (including quoting and all options) matches our own template.
fn matches_entry(actual: &V, expected: &V, exe: &Path) -> bool {
    if actual == expected {
        return true;
    }
    #[cfg(unix)]
    for pointer in ["/command", "/hooks/0/command", "/PreInvocation/0/command"] {
        let Some(cmd) = actual.pointer(pointer).and_then(V::as_str) else {
            continue;
        };
        let Some(template) = expected.pointer(pointer).and_then(V::as_str) else {
            continue;
        };
        let Some((_, suffix)) = template.rsplit_once("' ") else {
            continue;
        };
        let Some(raw) = cmd
            .strip_prefix('\'')
            .and_then(|c| c.strip_suffix(&format!("' {suffix}")))
        else {
            continue;
        };
        let alias = PathBuf::from(raw.replace("'\"'\"'", "'"));
        if !alias.is_absolute() || location::integration_path(&alias) != exe {
            continue;
        }
        let Some((name, action)) = suffix.split_once(' ') else {
            continue;
        };
        if command(&alias, name, action).as_deref().ok() != Some(cmd) {
            continue;
        }
        let mut candidate = expected.clone();
        *candidate.pointer_mut(pointer).unwrap() = json!(cmd);
        if pointer == "/PreInvocation/0/command" && candidate.get("PreToolUse").is_some() {
            candidate["PreToolUse"][0]["hooks"][0]["command"] = json!(cmd);
        }
        return actual == &candidate;
    }
    #[cfg(not(unix))]
    let _ = exe;
    false
}
impl Profile {
    fn agy_entry(&self, exe: &Path, kind: &str) -> Result<(PathBuf, &'static str, V)> {
        match kind {
            "hook" => {
                let handler =
                    json!({"type":"command","command":command(exe,AGY,"hook")?,"timeout":12});
                Ok((
                    self.root.join("config/hooks.json"),
                    "climit",
                    json!({
                    "PreInvocation":[handler]
                    }),
                ))
            }
            "status" => Ok((
                self.root.join("antigravity-cli/settings.json"),
                "statusLine",
                json!({"type":"command","command":command(exe,AGY,"statusline")?,"stack_with_default":true}),
            )),
            _ => anyhow::bail!("Unknown integration"),
        }
    }
    fn hooks(&self) -> PathBuf {
        self.root.join(if self.name == "claude" {
            "settings.json"
        } else {
            "hooks.json"
        })
    }
    fn agy_previous(entry: &V) -> V {
        let handler = &entry["PreInvocation"][0];
        json!({"PreInvocation":[handler],"PreToolUse":[{"matcher":"run_command|write_file|edit_file","hooks":[handler]}]})
    }
    fn installed_part(&self, exe: &Path, kind: &str) -> Result<bool> {
        if self.name == AGY {
            let (path, key, expected) = self.agy_entry(exe, kind)?;
            let (_, data) = load(&path)?;
            return Ok(matches_entry(&data[key], &expected, exe)
                || kind == "hook"
                    && matches_entry(&data[key], &Self::agy_previous(&expected), exe));
        }
        if kind == "hook" {
            let (_, data) = load(&self.hooks())?;
            let entry = self.hook_entry(exe)?;
            validate_hooks(&data)?;
            let hooks = &data["hooks"]["PreToolUse"];
            if let Some(entries) = hooks.as_array() {
                for candidate in entries {
                    for h in candidate["hooks"].as_array().into_iter().flatten() {
                        if let Some(cmd) = h["command"].as_str() {
                            ensure!(
                                matches_entry(candidate, &entry, exe)
                                    || !other_guard(cmd, self.name),
                                "Review the existing guard before reinstalling"
                            );
                        }
                    }
                }
                return Ok(entries.iter().any(|e| matches_entry(e, &entry, exe)));
            }
            return Ok(false);
        }
        if self.name == "claude" {
            return Ok(matches_entry(
                &load(&self.hooks())?.1["statusLine"],
                &self.status_entry(exe)?,
                exe,
            ));
        }
        let path = self.root.join("config.toml");
        if !path.is_file() {
            return Ok(false);
        }
        let doc = parse_toml(&fs::read_to_string(path)?)?;
        Ok(read(&self.dir.join("native-status.json"))? == true && owns_line(&doc))
    }
    pub fn installed(&self, exe: &Path) -> V {
        let exe = &location::integration_path(exe);
        let mut flags = json!({});
        for kind in ["hook", "status"] {
            match self.installed_part(exe, kind) {
                Ok(on) => flags[kind] = json!(on),
                Err(e) => {
                    flags[kind] = V::Null;
                    flags["errors"][kind] = json!(e.to_string());
                }
            }
        }
        flags
    }
    pub fn integrate(&self, exe: &Path, kind: &str, on: bool) -> Result<()> {
        self.configure(exe, kind, on, false)
    }

    pub fn configure(&self, exe: &Path, kind: &str, on: bool, migrate: bool) -> Result<()> {
        ensure!(
            matches!(kind, "" | "hook" | "status"),
            "Expected hook or status"
        );
        ensure!(
            !migrate || self.name != AGY,
            "No legacy Antigravity integration"
        );
        if (!on || migrate) && !self.root.exists() {
            return Ok(());
        }
        let exe = &location::integration_path(exe);
        if on {
            location::require_permanent(exe)?;
        }
        let _guard = self.lock("integration.lock")?;
        let mut plan = Plan::default();
        let wanted = |key: &str| kind.is_empty() || kind == key;
        if self.name == AGY {
            for key in ["hook", "status"].into_iter().filter(|k| wanted(k)) {
                let (path, field, entry) = self.agy_entry(exe, key)?;
                let (before, mut data) = load(&path)?;
                let obj = data.as_object_mut().unwrap();
                let previous = key == "hook"
                    && obj
                        .get(field)
                        .is_some_and(|e| matches_entry(e, &Self::agy_previous(&entry), exe));
                if previous {
                    obj.remove(field);
                }
                if on {
                    if let Some(old) = obj.get(field) {
                        ensure!(
                            matches_entry(old, &entry, exe),
                            "Existing {field} kept in {}",
                            path.display()
                        );
                        continue;
                    }
                    obj.insert(field.into(), entry);
                } else if previous
                    || obj
                        .get(field)
                        .is_some_and(|e| matches_entry(e, &entry, exe))
                {
                    obj.remove(field);
                } else {
                    continue;
                }
                plan.stage(path, before, Some(serde_json::to_vec_pretty(&data)?));
            }
        } else {
            if wanted("hook") || self.name == "claude" {
                let path = self.hooks();
                let (before, mut data) = load(&path)?;
                let original = data.clone();
                if wanted("hook") {
                    self.plan_hook(&mut data, exe, on, migrate)?;
                }
                if self.name == "claude" && wanted("status") {
                    let entry = self.status_entry(exe)?;
                    let old = json!({"type":"command","command":self.root.join("bin/claude-statusline"),"refreshInterval":60});
                    if migrate {
                        if data["statusLine"] == old {
                            data["statusLine"] = entry
                        }
                    } else if on {
                        ensure!(
                            data.get("statusLine").is_none()
                                || matches_entry(&data["statusLine"], &entry, exe),
                            "Existing status line kept"
                        );
                        data["statusLine"] = entry;
                    } else if matches_entry(&data["statusLine"], &entry, exe) {
                        data.as_object_mut().unwrap().remove("statusLine");
                    }
                }
                if original != data {
                    plan.stage(path, before, Some(serde_json::to_vec_pretty(&data)?));
                }
            }
            if self.name == "codex" && wanted("status") {
                self.codex_status(&mut plan, on, migrate)?;
            }
        }
        plan.commit()
    }

    fn status_entry(&self, exe: &Path) -> Result<V> {
        Ok(
            json!({"type":"command","command":command(exe,self.name,"statusline")?,"refreshInterval":60}),
        )
    }
    fn hook_entry(&self, exe: &Path) -> Result<V> {
        let cmd = command(exe, self.name, "hook")?;
        let mut entry = json!({"hooks":[{"type":"command","command":cmd,"timeout":10}]});
        if self.name == "claude" {
            entry["matcher"] = json!("*")
        } else {
            entry["hooks"][0]["statusMessage"] = json!("Checking limits (climit)")
        }
        Ok(entry)
    }
    fn plan_hook(&self, data: &mut V, exe: &Path, on: bool, migrate: bool) -> Result<()> {
        let entry = self.hook_entry(exe)?;
        let cmd = &entry["hooks"][0]["command"];
        let mut legacy = entry.clone();
        let old = self.root.join(format!("bin/{}-usage-guard", self.name));
        legacy["hooks"][0]["command"] = json!(old);
        if self.name == "claude" {
            legacy["hooks"][0]
                .as_object_mut()
                .unwrap()
                .remove("timeout");
        }
        validate_hooks(data)?;
        if data["hooks"]["PreToolUse"].is_null() {
            if !on || migrate {
                return Ok(());
            }
            if data.get("hooks").is_none() {
                data["hooks"] = json!({});
            }
            ensure!(
                data["hooks"].is_object() && data["hooks"].get("PreToolUse").is_none(),
                "Invalid hooks"
            );
            data["hooks"]["PreToolUse"] = json!([]);
        }
        let entries = data["hooks"]["PreToolUse"]
            .as_array_mut()
            .context("Invalid PreToolUse")?;
        if !on {
            entries.retain(|v| !matches_entry(v, &entry, exe));
            return Ok(());
        }
        let found = entries.contains(&legacy);
        for other in entries
            .iter()
            .filter(|v| !matches_entry(v, &entry, exe) && **v != legacy)
        {
            for h in other["hooks"].as_array().into_iter().flatten() {
                let Some(c) = h["command"].as_str() else {
                    continue;
                };
                ensure!(
                    c != old.to_string_lossy() && cmd != c && !other_guard(c, self.name),
                    "Existing or modified guard kept. Review hooks before installing"
                );
            }
        }
        ensure!(
            migrate || !found,
            "Shell guard installed. Run climit {} migrate hook",
            self.name
        );
        if migrate && !found {
            return Ok(());
        }
        entries.retain(|v| v != &legacy);
        if !entries.iter().any(|e| matches_entry(e, &entry, exe)) {
            entries.push(entry)
        }
        Ok(())
    }

    fn codex_status(&self, plan: &mut Plan, on: bool, migrate: bool) -> Result<()> {
        let p = self.root.join("config.toml");
        let marker = self.dir.join("native-status.json");
        let receipt = bytes(&marker)?;
        if let Some(raw) = &receipt {
            ensure!(
                serde_json::from_slice::<V>(raw)? == true,
                "Invalid status receipt"
            );
        }
        if !on && receipt.is_none() {
            return Ok(());
        }
        let before = bytes(&p)?;
        let text = std::str::from_utf8(before.as_deref().unwrap_or_default())?;
        let mut doc = parse_toml(text)?;
        let current = doc.get("tui").and_then(|t| t.get("status_line"));
        let matches = owns_line(&doc);
        if migrate {
            if !matches || line_comment(&doc) != LEGACY_MARKER || receipt.is_some() {
                return Ok(());
            }
            plan.stage(marker, receipt, Some(b"true".to_vec()));
            return Ok(());
        }
        if on {
            if receipt.is_some() && matches {
                return Ok(());
            }
            ensure!(current.is_none(), "Existing status line kept");
            if doc.get("tui").is_none() {
                doc["tui"] = Item::Table(Table::new())
            }
            doc["tui"]
                .as_table_like_mut()
                .context("Cannot edit tui table")?
                .insert("status_line", value(FIELDS.into_iter().collect::<Array>()));
        } else if matches {
            doc["tui"]
                .as_table_like_mut()
                .unwrap()
                .remove("status_line");
        }
        if on || matches {
            plan.stage(p, before, Some(doc.to_string().into_bytes()));
        }
        plan.stage(marker, receipt, on.then(|| b"true".to_vec()));
        Ok(())
    }
}

const LEGACY_MARKER: &str = "# climit: limits in the status line";
fn line_comment(doc: &DocumentMut) -> &str {
    doc.get("tui")
        .and_then(Item::as_table_like)
        .and_then(|t| t.key("status_line"))
        .and_then(|k| k.leaf_decor().prefix())
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim()
}
fn owns_line(doc: &DocumentMut) -> bool {
    let Some(value) = doc
        .get("tui")
        .and_then(|t| t.get("status_line"))
        .and_then(Item::as_value)
    else {
        return false;
    };
    let prefix = line_comment(doc);
    let suffix = value
        .decor()
        .suffix()
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim();
    (prefix.is_empty() || prefix == LEGACY_MARKER)
        && suffix.is_empty()
        && value.as_array().is_some_and(|a| {
            !a.to_string().contains('#') && a.iter().map(|x| x.as_str()).eq(FIELDS.map(Some))
        })
}

// The TOML parser's Display includes the offending source line and
// sometimes values in the message. Keep neither in the error chain.
fn parse_toml(text: &str) -> Result<DocumentMut> {
    text.parse::<DocumentMut>().map_err(|error| {
        let Some(span) = error.span() else {
            return anyhow::anyhow!("Invalid TOML in config.toml");
        };
        let prefix = text.get(..span.start).unwrap_or_default();
        let line = 1 + prefix.bytes().filter(|b| *b == b'\n').count();
        let column = 1 + prefix
            .rsplit('\n')
            .next()
            .unwrap_or_default()
            .chars()
            .count();
        anyhow::anyhow!("Invalid TOML in config.toml at line {line}, column {column}")
    })
}

fn validate_hooks(data: &V) -> Result<()> {
    if let Some(hooks) = data.get("hooks") {
        ensure!(hooks.is_object(), "Invalid hooks");
        if let Some(matches) = hooks.get("PreToolUse") {
            for entry in matches.as_array().context("Invalid PreToolUse")? {
                ensure!(entry.is_object(), "Invalid PreToolUse entry");
                if let Some(handlers) = entry.get("hooks") {
                    for handler in handlers.as_array().context("Invalid PreToolUse hooks")? {
                        ensure!(
                            handler.is_object() && handler.get("command").is_none_or(V::is_string),
                            "Invalid hook handler"
                        );
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn concurrent_edit_rolls_back_previous_files() {
        let root = tempfile::tempdir().unwrap();
        let a = root.path().join("first");
        let b = root.path().join("second");
        fs::write(&a, b"old").unwrap();
        let mut plan = Plan::default();
        plan.stage(a.clone(), Some(b"old".to_vec()), Some(b"new".to_vec()));
        plan.stage(b.clone(), None, Some(b"ours".to_vec()));
        fs::write(&b, b"external").unwrap();
        assert!(plan.commit().is_err());
        assert_eq!(fs::read(a).unwrap(), b"old");
        assert_eq!(fs::read(b).unwrap(), b"external");
    }
}

#[cfg(all(test, unix))]
#[test]
fn old_alias_requires_exact_template_and_same_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().canonicalize().unwrap();
    let cli = dir.join("climit");
    fs::write(&cli, "").unwrap();
    let alias = dir.join("it's a link");
    std::os::unix::fs::symlink(&cli, &alias).unwrap();
    let entry = |path| json!({"command":command(path, "claude", "statusline").unwrap()});
    let expected = entry(&cli);
    let mut previous = entry(&alias);
    assert!(matches_entry(&previous, &expected, &cli));
    previous["custom"] = json!(true);
    assert!(!matches_entry(&previous, &expected, &cli));
    fs::remove_file(&alias).unwrap();
    fs::write(&alias, "").unwrap();
    assert!(!matches_entry(&entry(&alias), &expected, &cli));
}
