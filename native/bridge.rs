//! One local request per invocation. Both the desktop and the Linux CLI use
//! these operations, so credentials and provider files stay in their own OS.
use super::*;
use serde::{Deserialize, Serialize};
use std::io::Read;

const PROTOCOL: u8 = 1;
const MAX_REQUEST: u64 = 64 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Probe,
    HandoffRoot {},
    Prompt {
        action: handoff::prompt::Action,
    },
    Snapshot {
        name: String,
        force: bool,
    },
    Change {
        name: String,
        key: String,
        value: V,
    },
    Records {
        folder: Option<String>,
        id: Option<String>,
    },
}

impl Request {
    pub fn local(self, cli: &Path) -> Result<V> {
        match self {
            Self::Prompt { action } => handoff::prompt::handle(action, cli),
            Self::HandoffRoot {} => Ok(json!(handoff::open_root()?)),
            Self::Probe => Ok(json!(VERSION)),
            Self::Records { folder, id } => handoff::browse(folder.as_deref(), id.as_deref()),
            Self::Snapshot { name, force } => {
                let p = Profile::new(&name)?;
                let mut s = p.snapshot("", None, force).unwrap_or_else(
                    |e| json!({"state":"unknown","error":e.to_string(),"settings":p.config().ok()}),
                );
                s["detected"] = json!(p.detected());
                s["installed"] = p.installed(cli);
                Ok(s)
            }
            Self::Change { name, key, value } => {
                let p = Profile::new(&name)?;
                match key.as_str() {
                    "defaults" => p.reset_controls()?,
                    "weekly" => p.set_weekly(value)?,
                    "hook" | "status" => {
                        let on = value.as_bool().context("Expected a switch value")?;
                        ensure!(!on || cli.is_file(), "CLI missing from app folder");
                        p.integrate(cli, &key, on)?
                    }
                    _ => p.change(&key, value)?,
                }
                Ok(V::Null)
            }
        }
    }
}

pub fn serve() -> Result<()> {
    let mut bytes = vec![];
    std::io::stdin()
        .take(MAX_REQUEST + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX_REQUEST, "Request too large");
    let request: Request = serde_json::from_slice(&bytes)?;
    let result = request.local(&env::current_exe()?);
    let response = match result {
        Ok(data) => json!({"protocol":PROTOCOL,"data":data}),
        Err(e) => json!({"protocol":PROTOCOL,"error":e.to_string()}),
    };
    println!("{response}");
    Ok(())
}

#[cfg(feature = "desktop")]
pub mod wsl {
    use super::*;
    use std::{
        io::Seek,
        process::{Command, Stdio},
    };

    fn validate(name: &str) -> Result<()> {
        ensure!(
            !name.is_empty()
                && name.len() <= 256
                && name.trim() == name
                && !name.starts_with('-')
                && !matches!(name, "." | "..")
                && name
                    .chars()
                    .all(|c| c.is_alphanumeric() || " ._-".contains(c)),
            "Invalid WSL distribution name"
        );
        Ok(())
    }

    pub fn explorer_path(name: &str, path: &str) -> Result<PathBuf> {
        validate(name)?;
        let relative = path
            .strip_prefix('/')
            .context("Expected an absolute Linux directory")?;
        ensure!(
            relative.split('/').all(|part| {
                !matches!(part, "" | "." | "..")
                    && !part.ends_with([' ', '.'])
                    && !part.contains(['\\', ':', '"', '<', '>', '|', '?', '*'])
                    && !part.chars().any(char::is_control)
            }),
            "Cannot open this Linux directory in Explorer"
        );
        Ok(PathBuf::from(format!(
            r"\\wsl.localhost\{name}\{}",
            relative.replace('/', r"\")
        )))
    }

    #[test]
    fn explorer_paths_stay_in_the_selected_distribution() {
        assert_eq!(
            explorer_path("Ubuntu", "/home/user/My notes").unwrap(),
            PathBuf::from(r"\\wsl.localhost\Ubuntu\home\user\My notes")
        );
        for bad in [
            "relative",
            "/../file",
            "//other/share",
            "/C:/notes",
            "/dir\\..\\file",
            "/a/.. /b",
        ] {
            assert!(explorer_path("Ubuntu", bad).is_err());
        }
        assert!(explorer_path("../other", "/home/user").is_err());
    }

    fn decode(bytes: &[u8]) -> Result<Vec<String>> {
        // wsl.exe traditionally emits UTF-16LE when stdout is redirected.
        let text = if bytes.starts_with(&[255, 254]) || bytes.contains(&0) {
            let (pairs, rest) = bytes.as_chunks::<2>();
            ensure!(rest.is_empty(), "Truncated WSL output");
            String::from_utf16(
                &pairs
                    .iter()
                    .copied()
                    .map(u16::from_le_bytes)
                    .collect::<Vec<_>>(),
            )?
        } else {
            String::from_utf8(bytes.to_vec())?
        };
        Ok(text
            .trim_start_matches('\u{feff}')
            .lines()
            .map(str::trim)
            .filter(|s| {
                validate(s).is_ok() && !matches!(*s, "docker-desktop" | "docker-desktop-data")
            })
            .map(str::to_owned)
            .collect())
    }

    fn command() -> Result<Command> {
        ensure!(cfg!(windows), "WSL requires Windows");
        let system = PathBuf::from(env::var_os("SystemRoot").context("Missing Windows folder")?)
            .join("System32");
        ensure!(system.is_absolute(), "Invalid Windows folder");
        let mut cmd = Command::new(system.join("wsl.exe"));
        cmd.current_dir(system)
            .env("WSL_UTF8", "1")
            .env_remove("WSLENV");
        Ok(cmd)
    }

    pub fn distributions() -> Result<Vec<String>> {
        let mut cmd = command()?;
        cmd.args(["--list", "--quiet"]);
        let bytes = process::run(cmd, Stdio::null(), 5000, 65536)
            .context("Cannot list WSL distributions. Check wsl --list --quiet in PowerShell.")?;
        decode(&bytes)
    }

    pub fn call(distro: &str, request: Request) -> Result<V> {
        validate(distro)?;
        let mut cmd = command()?;
        // Never consult Windows PATH, a login shell or an agent's project.
        cmd.args([
            "--distribution",
            distro,
            "--cd",
            "~",
            "--exec",
            "./.local/bin/climit",
            "desktop-bridge",
        ]);
        let mut input = tempfile::tempfile()?;
        serde_json::to_writer(&mut input, &request)?;
        ensure!(input.stream_position()? <= MAX_REQUEST, "Request too large");
        input.rewind()?;
        let bytes=process::run(cmd,input.into(),20000,8*1024*1024)
            .with_context(|| format!("Cannot reach Climit in {distro}. Check WSL and install a compatible Linux CLI at ~/.local/bin/climit."))?;
        parse(&bytes)
    }

    fn parse(bytes: &[u8]) -> Result<V> {
        let response: V =
            serde_json::from_slice(bytes).context("Invalid response from the WSL CLI")?;
        ensure!(
            response["protocol"] == PROTOCOL,
            "Update the Climit CLI inside WSL"
        );
        if let Some(error) = response["error"].as_str() {
            anyhow::bail!("{error}")
        }
        response
            .get("data")
            .cloned()
            .context("Missing WSL response")
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn response_requires_matching_protocol_and_data() {
            assert_eq!(parse(br#"{"protocol":1,"data":null}"#).unwrap(), V::Null);
            for bad in [
                "not JSON",
                r#"{"protocol":2,"data":1}"#,
                r#"{"protocol":1}"#,
                r#"{"protocol":1,"error":"failed","data":0}"#,
            ] {
                assert!(parse(bad.as_bytes()).is_err());
            }
        }

        #[cfg(windows)]
        #[test]
        #[ignore = "requires an explicitly selected WSL distribution with the matching CLI"]
        fn live_wsl_probe() {
            let name = std::env::var("CLIMIT_TEST_DISTRO").unwrap();
            assert!(distributions().unwrap().contains(&name));
            assert_eq!(call(&name, Request::Probe).unwrap(), VERSION);
        }

        #[test]
        fn distro_names_and_encodings() {
            let names = "Ubuntu-24.04\r\nDebian Dev\r\ndocker-desktop\r\n";
            let wide: Vec<_> = format!("\u{feff}{names}")
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect();
            for bytes in [names.as_bytes(), wide.as_slice()] {
                assert_eq!(decode(bytes).unwrap(), ["Ubuntu-24.04", "Debian Dev"]);
            }
            for bad in ["", "--help", "../x", "a\nb", "x;whoami", "\\\\host", "x\""] {
                assert!(validate(bad).is_err());
            }
        }
    }
}
