use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

const TOKEN: &str = "server-token";

// Portable installs can move and the sidecar need not be on PATH. Only publish
// its location in this OS user's Compute profile, never in client settings.
pub(super) fn register_cli() -> Result<()> {
    use sha2::{Digest, Sha256};
    let path = cli()?;
    let mut hash = Sha256::new();
    std::io::copy(&mut std::fs::File::open(&path)?, &mut hash)?;
    write_json(
        &home()?.join("desktop-cli.json"),
        &json!({"path":path, "sha256":format!("{:x}", hash.finalize())}),
    )
}

fn configured_token() -> Result<(&'static str, Option<String>)> {
    let overridden = std::env::var_os("COMPUTE_SERVER_TOKEN").is_some();
    let value = credential(TOKEN)?.filter(|v| !v.trim().is_empty());
    let source = match (overridden, value.is_some()) {
        (true, true) => "environment",
        (true, false) => "empty-environment",
        (false, true) => "stored",
        (false, false) => "none",
    };
    Ok((source, value))
}

#[tauri::command]
pub(super) async fn connection() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(|| -> Result<Value> {
        let live = compute_core::service::status(&home()?)?;
        let source = configured_token().map(|(s, _)| s).unwrap_or("unavailable");
        Ok(json!({"live":live,"source":source}))
    })
    .await
    .map_err(report)?
    .map_err(report)
}

#[tauri::command]
pub(super) fn copy_token() -> Result<(), String> {
    let (source, token) = configured_token().map_err(report)?;
    if source != "stored" {
        return Err("No saved token is available to copy.".into());
    }
    compute_platform::execute("clipboard.write", &json!({"text":token})).map_err(report)?;
    Ok(())
}

#[tauri::command]
pub(super) fn copy_address(address: String) -> Result<(), String> {
    let addr = address
        .strip_prefix("http://")
        .and_then(|s| s.strip_suffix("/mcp"))
        .and_then(|s| s.parse::<SocketAddr>().ok())
        .ok_or("Invalid MCP address")?;
    compute_platform::execute(
        "clipboard.write",
        &json!({"text":format!("http://{addr}/mcp")}),
    )
    .map_err(report)?;
    Ok(())
}

fn new_token() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("Cannot generate a token: {e}"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn needs_token(network: bool, action: &str, source: &str) -> Result<bool> {
    match action {
        "generate" => ensure!(
            source == "none",
            "A token is already configured or managed by the environment."
        ),
        "rotate" => ensure!(source == "stored", "Only a saved token can be regenerated."),
        "keep" => {}
        _ => anyhow::bail!("Invalid token action"),
    }
    if network {
        ensure!(
            matches!(source, "stored" | "environment" | "none"),
            "Network access requires a token. Check COMPUTE_SERVER_TOKEN and the system credential store."
        );
    }
    Ok(action != "keep" || (network && source == "none"))
}

pub(super) fn persist(current: &Settings, draft: &Settings, action: &str) -> Result<()> {
    let network = !draft.listen.parse::<SocketAddr>()?.ip().is_loopback();
    // Ordinary preference changes must never touch the credential store.
    if action == "keep" && (!network || draft.listen == current.listen) {
        return draft.save();
    }
    let (source, old) = configured_token()?;
    if !needs_token(network, action, source)? {
        return draft.save();
    }
    if action == "rotate" {
        ensure!(
            compute_core::service::status(&home()?)?["status"] == "stopped",
            "Stop the server before regenerating its token."
        );
    }
    let entry = secret(TOKEN)?;
    entry.set_password(&new_token()?)?;
    if let Err(e) = draft.save() {
        match old {
            Some(value) => entry.set_password(&value),
            None => entry.delete_credential(),
        }
        .context("Could not restore the previous token after a failed save")?;
        return Err(e);
    }
    Ok(())
}

#[tauri::command]
pub(super) async fn test_server(draft: Settings) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<String> {
        draft.validate()?;
        let live = compute_core::service::status(&home()?)?;
        // A CLI --listen override takes precedence until the next restart.
        if live["status"] == "running"
            && (live["listen"] == draft.listen || Settings::load()?.listen == draft.listen)
        {
            let mut addr = live["listen"]
                .as_str()
                .context("No active address")?
                .parse::<SocketAddr>()?;
            if addr.ip().is_unspecified() {
                addr.set_ip(if addr.is_ipv4() {
                    std::net::Ipv4Addr::LOCALHOST.into()
                } else {
                    std::net::Ipv6Addr::LOCALHOST.into()
                });
            }
            TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
            return Ok("The running server accepted a connection.".into());
        }
        let addr = draft.listen.parse::<SocketAddr>()?;
        let generate =
            !addr.ip().is_loopback() && needs_token(true, "keep", configured_token()?.0)?;
        let socket = TcpListener::bind(addr).with_context(|| {
            format!("Can't use {addr}. Check the address or choose another port.")
        })?;
        drop(socket);
        Ok(if generate {
            "Port available. Saving will generate a token."
        } else {
            "Port available. No changes saved."
        }
        .into())
    })
    .await
    .map_err(report)?
    .map_err(|e| format!("{e:#}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn token_policy() {
        assert!(!needs_token(false, "keep", "none").unwrap());
        assert!(needs_token(false, "generate", "none").unwrap());
        assert!(needs_token(true, "keep", "none").unwrap());
        for source in ["stored", "environment"] {
            assert!(!needs_token(true, "keep", source).unwrap());
            assert!(needs_token(false, "generate", source).is_err());
        }
        assert!(needs_token(false, "rotate", "stored").unwrap());
        assert!(needs_token(false, "rotate", "environment").is_err());
        assert!(needs_token(true, "keep", "empty-environment").is_err());
        assert!(needs_token(true, "keep", "unavailable").is_err());
        assert_ne!(new_token().unwrap(), new_token().unwrap());
    }
}
