// One renderer for actual handoffs and the editor's side-effect-free preview.
use super::*;
use serde::{Deserialize, Serialize};

const LIMIT: u64 = 8192;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum Prompt {
    Default,
    Custom { text: String },
    External { path: String },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Load,
    Preview { prompt: Prompt },
    Save { prompt: Prompt, revision: String },
}

fn builtin(cli: &Path) -> String {
    format!(
        "Climit handoff requested. {TEMPLATE} Save the summary to {{summary_path}} or pipe Markdown to the executable {cli:?} with arguments `handoff save {{id}}` from the same project. If sandbox permissions prevent saving, give the summary to the user directly."
    )
}

fn validate(text: &str) -> Result<()> {
    ensure!(!text.trim().is_empty(), "Enter a prompt before saving.");
    ensure!(text.len() <= LIMIT as usize, "The prompt exceeds 8 KiB.");
    ensure!(!text.contains('\0'), "Use a UTF-8 text file.");
    Ok(())
}

impl Prompt {
    fn configured(config: &V) -> Result<Self> {
        let options = &config["handoff"];
        if let Some(path) = options.get("prompt_file") {
            return Ok(Self::External {
                path: path.as_str().context("Expected a prompt file path")?.into(),
            });
        }
        if let Some(text) = options.get("prompt_text") {
            return Ok(Self::Custom {
                text: text.as_str().context("Expected prompt text")?.into(),
            });
        }
        Ok(Self::Default)
    }

    fn template(&self, cli: &Path) -> Result<String> {
        let text = match self {
            Self::Default => return Ok(builtin(cli)),
            Self::Custom { text } => text.clone(),
            Self::External { path } => {
                let file = absolute(&json!(path))?;
                ensure!(file.is_file(), "Choose an existing prompt file.");
                let mut text = String::new();
                fs::File::open(file)?
                    .take(LIMIT + 1)
                    .read_to_string(&mut text)
                    .context("Use a readable UTF-8 file up to 8 KiB.")?;
                text
            }
        };
        validate(&text)?;
        Ok(text)
    }
}

fn expand(template: &str, id: &str, path: &str) -> String {
    template.replace("{id}", id).replace("{summary_path}", path)
}

pub(super) fn instruction(options: &V, event: &V) -> String {
    let cli = env::current_exe().unwrap_or_else(|_| PathBuf::from("climit"));
    let template = Prompt::configured(options)
        .and_then(|prompt| prompt.template(&cli))
        .unwrap_or_else(|_| builtin(&cli));
    expand(
        &template,
        event["id"].as_str().unwrap(),
        event["summary_path"].as_str().unwrap(),
    )
}

fn revision(bytes: Option<&[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.unwrap_or_default()))
}

pub fn handle(action: Action, cli: &Path) -> Result<V> {
    let base = home()?;
    safe_dir(&base)?;
    let config = base.join("config.json");
    no_link(&config)?;
    let (old, mut options) = integration::load_json(&config, true)?;
    ensure!(
        options.get("handoff").is_none_or(V::is_object),
        "Expected a handoff object in config.json."
    );
    match action {
        Action::Load => (),
        Action::Preview { prompt } => {
            let output = match options["handoff"].get("output_dir") {
                Some(path) => absolute(path)?,
                None => base.join("handoffs"),
            };
            let id = "example-record";
            let path = output.join("example-project").join(id).join("summary.md");
            return Ok(json!(expand(
                &prompt.template(cli)?,
                id,
                &path.to_string_lossy()
            )));
        }
        Action::Save {
            prompt,
            revision: expected,
        } => {
            ensure!(
                revision(old.as_deref()) == expected,
                "Settings changed. Reopen Handoff before saving."
            );
            prompt.template(cli)?;
            let handoff = options
                .as_object_mut()
                .unwrap()
                .entry("handoff")
                .or_insert(json!({}))
                .as_object_mut()
                .unwrap();
            handoff.remove("prompt_file");
            handoff.remove("prompt_text");
            match prompt {
                Prompt::Default => (),
                Prompt::Custom { text } => {
                    handoff.insert("prompt_text".into(), json!(text));
                }
                Prompt::External { path } => {
                    handoff.insert("prompt_file".into(), json!(path));
                }
            }
            if handoff.is_empty() {
                options.as_object_mut().unwrap().remove("handoff");
            }
            let bytes = serde_json::to_vec_pretty(&options)?;
            no_link(&config)?;
            ensure!(
                integration::load_json(&config, true)?.0 == old,
                "Settings changed. Reopen Handoff before saving."
            );
            atomic(&config, &bytes)?;
            return Ok(json!({"revision":revision(Some(&bytes))}));
        }
    }
    let prompt = Prompt::configured(&options)?;
    let warning = prompt.template(cli).err().map(|e| e.to_string());
    Ok(
        json!({"prompt":prompt, "builtin":builtin(cli), "revision":revision(old.as_deref()), "warning":warning}),
    )
}
