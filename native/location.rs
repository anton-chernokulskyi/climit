use anyhow::Result;
use std::path::{Path, PathBuf};

pub fn integration_path(path: &Path) -> PathBuf {
    // Keep Windows paths in their normal form, without verbatim UNC prefixes.
    #[cfg(unix)]
    let resolved = path.canonicalize();
    #[cfg(unix)]
    let path = resolved.as_deref().unwrap_or(path);

    // Keg upgrades change Cellar paths. Only trust opt if it selects this CLI.
    if let Some(cellar) = path.ancestors().nth(4).filter(|p| p.ends_with("Cellar")) {
        if let Some(root) = cellar.parent() {
            let stable = root.join("opt/climit-cli/bin/climit");
            if stable.canonicalize().is_ok_and(|p| p == path) {
                return stable;
            }
        }
    }
    path.to_owned()
}

#[cfg(any(target_os = "macos", test))]
fn temporary(path: &Path, disk_image: impl FnOnce(&Path) -> Result<bool>) -> Result<bool> {
    if path.iter().any(|part| part == "AppTranslocation") {
        return Ok(true);
    }
    if let Ok(relative) = path.strip_prefix("/Volumes") {
        if let Some(name) = relative.iter().next() {
            return disk_image(&Path::new("/Volumes").join(name));
        }
    }
    Ok(false)
}

#[cfg(target_os = "macos")]
pub fn require_permanent(path: &Path) -> Result<()> {
    use std::process::{Command, Stdio};
    // Inspect the mount only on explicit enable. External drives are valid installs.
    let transient = temporary(&path.canonicalize()?, |mount| {
        let mut info = Command::new("/usr/sbin/diskutil");
        info.args(["info", "-plist"]).arg(mount);
        let plist = crate::process::run(info, Stdio::null(), 3000, 131072)?;
        let mut input = tempfile::tempfile()?;
        use std::io::{Seek, Write};
        input.write_all(&plist)?;
        input.rewind()?;
        let mut extract = Command::new("/usr/bin/plutil");
        extract.args(["-extract", "BusProtocol", "raw", "-"]);
        let protocol = crate::process::run(extract, input.into(), 1500, 256)?;
        Ok(String::from_utf8(protocol)?.trim() == "Disk Image")
    })
    .map_err(|_| {
        anyhow::anyhow!("Cannot verify this volume. Move Climit to Applications and reopen it.")
    })?;
    anyhow::ensure!(!transient, "Move Climit to Applications and reopen it before enabling integrations or launch at login.");
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn require_permanent(_: &Path) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn temporary_locations() {
        let check =
            |p: &str| temporary(Path::new(p), |m| Ok(m == Path::new("/Volumes/Climit 2"))).unwrap();
        assert!(check("/Volumes/Climit 2/Climit.app/Contents/MacOS/climit"));
        assert!(check(
            "/private/var/folders/x/AppTranslocation/UUID/d/Climit.app"
        ));
        assert!(!check("/Volumes/Backup/Applications/Climit.app"));
        assert!(!check("/Applications/Climit.app"));
    }
    #[cfg(unix)]
    #[test]
    fn opt_survives_keg_change() {
        use std::{fs, os::unix::fs::symlink};
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        let opt = base.join("opt/climit-cli");
        let alias = base.join("bin/climit");
        fs::create_dir(base.join("bin")).unwrap();
        fs::create_dir(base.join("opt")).unwrap();
        symlink(opt.join("bin/climit"), &alias).unwrap();
        for v in ["1", "2"] {
            let keg = base.join("Cellar/climit-cli").join(v);
            fs::create_dir_all(keg.join("bin")).unwrap();
            let exe = keg.join("bin/climit");
            fs::write(&exe, v).unwrap();
            assert_eq!(integration_path(&exe), exe);
            if opt.exists() {
                fs::remove_file(&opt).unwrap();
            }
            symlink(keg, &opt).unwrap();
            assert_eq!(integration_path(&alias), opt.join("bin/climit"));
            assert_eq!(integration_path(&exe), integration_path(&alias));
        }
    }
}
