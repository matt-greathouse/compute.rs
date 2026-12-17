use super::*;
include!(concat!(env!("OUT_DIR"), "/extensions.rs"));

fn unpack(dir: &std::path::Path, gecko: bool, token: &str) -> Result<PathBuf> {
    let files = if gecko { FIREFOX } else { CHROMIUM };
    ensure!(
        !files.is_empty(),
        "Build the browser extensions and rebuild the desktop app."
    );
    private_dir(dir)?;
    for (name, bytes) in files {
        let path = dir.join(name);
        if std::fs::read(&path).as_deref().ok() != Some(*bytes) {
            atomic(&path, bytes)?
        }
    }
    write_json(&dir.join("connect.json"), &json!({"invitation":token}))?;
    Ok(if gecko {
        dir.join("manifest.json")
    } else {
        dir.to_owned()
    })
}

fn cli_action(browser: &str, action: &str, profile: Option<&str>, install: bool) -> Result<Value> {
    let mut cmd = Command::new(cli()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.args(["--json", "browser", action, "--browser", browser]);
    if let Some(name) = profile {
        ensure!(valid_name(name), "Invalid profile");
        cmd.arg(format!("--profile={name}"));
    }
    if install {
        cmd.arg("--install");
    }
    let output = cmd.stdin(Stdio::null()).output()?;
    data(
        serde_json::from_slice(&output.stdout)
            .context("Browser management failed. Rebuild the CLI.")?,
    )
}

#[tauri::command]
pub(super) async fn browser_manager(
    app: AppHandle,
    browser: String,
    action: String,
    profile: Option<String>,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<Value> {
        use compute_platform::catalog;
        ensure!(
            catalog::BROWSERS.contains(&browser.as_str()),
            "Unknown browser"
        );
        let name = profile.as_deref();
        match action.as_str() {
            "status" | "select" | "unpair" => cli_action(&browser, &action, name, false),
            "launch" => {
                cli_action(&browser, "launch", Some("isolated"), false)?;
                cli_action(&browser, "status", None, false)
            }
            "install" => {
                let cfg = Settings::load()?;
                cfg.configured()?;
                ensure!(
                    cfg.enabled(&browser),
                    "Enable this browser and save your changes first."
                );
                ensure!(
                    catalog::executable(&cfg, &browser).is_some(),
                    "Locate the browser in Apps first."
                );
                let destination = match name {
                    Some("personal") => "personal",
                    Some("isolated") => {
                        if cfg.full() {
                            "isolated"
                        } else {
                            "isolated-limited"
                        }
                    }
                    _ => anyhow::bail!("Unknown installation destination"),
                };
                let gecko = !catalog::chromium(&browser);
                ensure!(
                    !CHROMIUM.is_empty() && !FIREFOX.is_empty(),
                    "Build the browser extensions and rebuild the desktop app."
                );
                let mut status = cli_action(&browser, "setup", None, false)?;
                ensure!(
                    status["registered"] == true,
                    "Unable to connect this browser to compute.rs."
                );
                let invitation = cli_action(&browser, "invite", name, false)?;
                let dir = home()?.join("extensions").join(&browser).join(destination);
                let path = unpack(&dir, gecko, field(&invitation, "invitation")?)?;
                status["install_path"] = json!(path);
                if cli_action(&browser, "launch", name, true).is_err() {
                    status["open_failed"] = json!(true);
                }
                // The installation screen also provides a copyable path, including on
                // desktops that have no associated file manager.
                let _ = app
                    .opener()
                    .open_path(dir.to_string_lossy().to_string(), None::<&str>);
                Ok(status)
            }
            _ => anyhow::bail!("Unknown browser management action"),
        }
    })
    .await
    .map_err(report)?
    .map_err(report)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn staged_bundles_have_the_expected_entry_points() -> Result<()> {
        if CHROMIUM.is_empty() && FIREFOX.is_empty() {
            return Ok(());
        }
        let tmp = tempfile::tempdir()?;
        for (family, gecko) in [("chromium", false), ("firefox", true)] {
            let dir = tmp.path().join(family);
            let path = unpack(&dir, gecko, "first")?;
            assert_eq!(
                path,
                if gecko {
                    dir.join("manifest.json")
                } else {
                    dir.clone()
                }
            );
            assert_eq!(
                read_json(&dir.join("manifest.json"))?["manifest_version"],
                3
            );
            for (file, bytes) in if gecko { FIREFOX } else { CHROMIUM } {
                assert_eq!(std::fs::read(dir.join(file))?, *bytes);
            }
            unpack(&dir, gecko, "renewed")?;
            assert_eq!(
                read_json(&dir.join("connect.json"))?["invitation"],
                "renewed"
            );
        }
        Ok(())
    }
}
