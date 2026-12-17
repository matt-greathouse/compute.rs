//! Register a stable copy of the sidecar, including for portable AppImages.
use super::*;
use compute_browser_host as host;
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
};
fn manifest(path: &Path, chrome: bool) -> Value {
    let mut v = json!({"name":host::NAME,"description":"compute.rs browser bridge","path":path,"type":"stdio"});
    if chrome {
        v["allowed_origins"] = json!([host::CHROME])
    } else {
        v["allowed_extensions"] = json!([host::GECKO])
    }
    v
}
fn install(root: &Path) -> Result<PathBuf> {
    let dir = root.join("native-host");
    private_dir(&dir)?;
    let ext = std::env::consts::EXE_SUFFIX;
    let bytes =
        fs::read(std::env::current_exe()?.with_file_name(format!("compute-browser-host{ext}")))
            .context("Install compute-browser-host beside compute")?;
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    let dest = dir.join(format!("bridge-{:016x}{ext}", hash.finish()));
    if !dest.exists() {
        atomic(&dest, &bytes)?
    }
    ensure!(fs::read(&dest)? == bytes, "Native host copy mismatch");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dest, fs::Permissions::from_mode(0o700))?;
    }
    Ok(dest)
}
#[cfg(windows)]
fn registry(b: &str) -> String {
    let vendor = match b {
        "chrome" | "brave" => r"Google\Chrome",
        "edge" => r"Microsoft\Edge",
        "chromium" => "Chromium",
        _ => "Mozilla",
    };
    format!(
        r"HKCU\Software\{vendor}\NativeMessagingHosts\{}",
        host::NAME
    )
}
#[cfg(windows)]
fn reg(args: &[&str]) -> Result<std::process::Output> {
    use std::os::windows::process::CommandExt;
    let exe = PathBuf::from(std::env::var_os("SystemRoot").context("Missing SystemRoot")?)
        .join("System32/reg.exe");
    Ok(std::process::Command::new(exe)
        .args(args)
        .creation_flags(0x08000000)
        .output()?)
}
#[cfg(windows)]
fn paths(root: &Path, _cfg: &Settings, b: &str) -> Result<Vec<PathBuf>> {
    Ok(vec![root.join("native-host").join(
        if native::catalog::chromium(b) {
            "chromium.json"
        } else {
            "firefox.json"
        },
    )])
}
#[cfg(unix)]
fn paths(root: &Path, cfg: &Settings, b: &str) -> Result<Vec<PathBuf>> {
    let home = PathBuf::from(std::env::var_os("HOME").context("Missing HOME")?);
    let mac = cfg!(target_os = "macos");
    let base = if mac {
        home.join("Library/Application Support")
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
    };
    let file = format!("{}.json", host::NAME);
    if !native::catalog::chromium(b) {
        return Ok(vec![
            if mac {
                base.join("Mozilla/NativeMessagingHosts")
            } else {
                home.join(".mozilla/native-messaging-hosts")
            }
            .join(file),
        ]);
    }
    let dir = match b {
        "chrome" => {
            if mac {
                "Google/Chrome"
            } else {
                "google-chrome"
            }
        }
        "brave" => "BraveSoftware/Brave-Browser",
        "edge" => {
            if mac {
                "Microsoft Edge"
            } else {
                "microsoft-edge"
            }
        }
        _ => {
            if mac {
                "Chromium"
            } else {
                "chromium"
            }
        }
    };
    let mut out = vec![base.join(dir).join("NativeMessagingHosts").join(&file)];
    for mode in ["full", "limited"] {
        let mut s = cfg.clone();
        s.access = mode.into();
        out.push(
            browser::isolated(root, &s, b)
                .join("NativeMessagingHosts")
                .join(&file),
        )
    }
    Ok(out)
}
fn registered(root: &Path, cfg: &Settings, b: &str) -> Result<bool> {
    let paths = paths(root, cfg, b)?;
    #[cfg(windows)]
    {
        let output = reg(&["query", &registry(b), "/ve"])?;
        if !output.status.success()
            || !String::from_utf8_lossy(&output.stdout)
                .to_lowercase()
                .contains(&paths[0].to_string_lossy().to_lowercase())
        {
            return Ok(false);
        }
    }
    Ok(paths.iter().all(|p| {
        read_json(p).is_ok_and(|v| {
            let Some(exe) = v["path"].as_str().map(Path::new) else {
                return false;
            };
            exe.parent() == Some(&root.join("native-host"))
                && exe.is_file()
                && v == manifest(exe, native::catalog::chromium(b))
        })
    }))
}
pub fn local(action: &str, mut p: Value) -> Result<Value> {
    let root = home()?;
    let cfg = Settings::at(&root)?;
    let b = p["browser"].as_str().unwrap_or(&cfg.browser).to_owned();
    ensure!(
        native::catalog::BROWSERS.contains(&b.as_str()),
        "Unsupported browser"
    );
    let paths = paths(&root, &cfg, &b)?;
    if action == "setup" {
        let v = manifest(&install(&root)?, native::catalog::chromium(&b));
        for path in &paths {
            private_dir(path.parent().context("manifest path")?)?;
            write_json(path, &v)?;
        }
        #[cfg(windows)]
        ensure!(
            reg(&[
                "add",
                &registry(&b),
                "/ve",
                "/t",
                "REG_SZ",
                "/d",
                paths[0].to_str().context("host path")?,
                "/f"
            ])?
            .status
            .success(),
            "Registry update failed"
        );
    }
    if action == "remove" {
        #[cfg(windows)]
        if registered(&root, &cfg, &b)? {
            ensure!(
                reg(&["delete", &registry(&b), "/ve", "/f"])?
                    .status
                    .success(),
                "Registry removal failed"
            );
        }
        #[cfg(unix)]
        for path in paths {
            if path.is_file()
                && read_json(&path)?["path"]
                    .as_str()
                    .and_then(|v| Path::new(v).parent())
                    == Some(root.join("native-host").as_path())
            {
                fs::remove_file(path)?
            }
        }
    }
    if action == "launch" {
        let isolated = p["profile"].as_str().unwrap_or("isolated") == "isolated";
        let install = p["install"] == true;
        ensure!(isolated || install, "Open personal profiles manually");
        return browser::launch(&root, &cfg, &b, isolated, install);
    }
    p["action"] = json!(if matches!(action, "setup" | "remove") {
        "status"
    } else {
        action
    });
    let mut v = bridge::manage(&root, p)?;
    v["registered"] = json!(registered(&root, &cfg, &b)?);
    Ok(v)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn family_specific_permissions() {
        let exe = Path::new("bridge");
        let chrome = manifest(exe, true);
        let zen = manifest(exe, false);
        assert_eq!(chrome["allowed_origins"], json!([host::CHROME]));
        assert_eq!(zen["allowed_extensions"], json!([host::GECKO]));
        assert!(chrome["allowed_extensions"].is_null() && zen["allowed_origins"].is_null());
    }
    #[cfg(windows)]
    #[test]
    fn browser_registry_locations() {
        assert_eq!(registry("zen"), registry("firefox"));
        assert!(registry("chrome").contains(r"Google\Chrome"));
        assert_ne!(registry("chrome"), registry("edge"));
    }
}
