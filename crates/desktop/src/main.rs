#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use anyhow::{Context, Result, ensure};
use compute_core::*;
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    process::{Command, Stdio},
    sync::Mutex,
};
use tauri::{AppHandle, Emitter, Manager, menu::MenuBuilder, tray::TrayIconBuilder};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::UpdaterExt;

mod browser;
mod connection;
mod icons;
mod service;
use service::Service;
fn cli() -> Result<PathBuf> {
    let path = std::env::current_exe()?.with_file_name(if cfg!(windows) {
        "compute.exe"
    } else {
        "compute"
    });
    ensure!(
        path.is_file(),
        "build or install the compute executable beside the desktop app"
    );
    Ok(path)
}
fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}
fn report(e: impl std::fmt::Display) -> String {
    e.to_string()
}
#[tauri::command]
fn settings() -> Result<Value, String> {
    let cfg = Settings::load().map_err(report)?;
    Ok(json!({
        "settings":cfg,
        "version":env!("CARGO_PKG_VERSION"),
        "platform":std::env::consts::OS,
        "updates":option_env!("COMPUTE_UPDATE_PUBLIC_KEY").is_some_and(|s| !s.trim().is_empty())
    }))
}
#[tauri::command]
async fn inventory() -> Result<Vec<PathBuf>, String> {
    tauri::async_runtime::spawn_blocking(compute_platform::catalog::inventory::installed)
        .await
        .map_err(report)
}
#[tauri::command]
async fn catalog(draft: Settings, refresh: bool) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<Value> {
        if refresh {
            compute_core::service::refresh(&home()?)?;
        }
        let apps = compute_platform::catalog::discover(&draft);
        let browser = compute_platform::catalog::browser_for(&draft);
        Ok(json!({"apps":apps,"browser":browser}))
    })
    .await
    .map_err(report)?
    .map_err(report)
}
#[tauri::command]
fn save(
    app: AppHandle,
    draft: Settings,
    previous: Settings,
    token_action: String,
) -> Result<(), String> {
    let inner = || -> Result<()> {
        draft.validate()?;
        let mut current = Settings::load()?;
        current.browser_epoch.clear();
        ensure!(
            current == previous,
            "Settings changed elsewhere. Reload to review them."
        );
        ensure!(
            draft.profiles == current.profiles
                && draft.providers == current.providers
                && draft.active == current.active
                && draft.proxy == current.proxy
                && draft.browser_profile == current.browser_profile
                && draft.origins == current.origins,
            "Advanced settings changed. Reload before saving."
        );
        let startup = |enabled| {
            if enabled {
                app.autolaunch().enable()
            } else {
                app.autolaunch().disable()
            }
        };
        let changed = current.start_at_login != draft.start_at_login;
        if changed {
            startup(draft.start_at_login)?;
        }
        if let Err(e) = connection::persist(&current, &draft, &token_action) {
            if changed {
                let _ = startup(current.start_at_login);
            }
            return Err(e);
        }
        Ok(())
    };
    inner().map_err(report)
}

#[tauri::command]
async fn action(app: AppHandle, name: String) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<Value> {
        match name.as_str() {
            "start" | "stop" | "restart" | "status" => {
                let status = app.state::<Service>().command(&app, &name)?;
                Ok(json!({"running":status=="running","status":status}))
            }
            "permissions" | "request" => compute_platform::permissions(name == "request"),
            "test-capture" => {
                Settings::load()?.require_full()?;
                let frame = compute_platform::frame()?;
                let message = format!(
                    "Captured {} × {}. No image saved.",
                    frame.width(),
                    frame.height()
                );
                Ok(json!({"message":message}))
            }
            "screen_capture" | "accessibility" => {
                compute_platform::execute("desktop.open_permissions", &json!({"pane":name}))
            }
            "select-executable" => {
                let path = app
                    .dialog()
                    .file()
                    .blocking_pick_file()
                    .and_then(|v| v.into_path().ok());
                let path = path
                    .map(|p| {
                        compute_platform::catalog::canonical(&p)
                            .context("Select an application executable")
                    })
                    .transpose()?;
                Ok(json!({"path":path}))
            }
            "select" => {
                let path = app
                    .dialog()
                    .file()
                    .add_filter("Trusted Lua app or manifest", &["lua", "toml"])
                    .blocking_pick_file();
                Ok(json!({"path":path.and_then(|f|f.into_path().ok())}))
            }
            "recordings" | "config" | "logs" => {
                let path = match name.as_str() {
                    "recordings" => home()?.join("recordings"),
                    "logs" => home()?.join("server.log"),
                    _ => home()?,
                };
                if name == "recordings" {
                    private_dir(&path)?
                }
                ensure!(path.exists(), "No server log yet");
                app.opener()
                    .open_path(path.to_string_lossy().to_string(), None::<&str>)?;
                Ok(json!({}))
            }
            _ => anyhow::bail!("unsupported setting action"),
        }
    })
    .await
    .map_err(report)?
    .map_err(report)
}
#[tauri::command]
async fn update(app: AppHandle, install: bool) -> Result<String, String> {
    // The plugin requires a string at startup. Only signed builds supply a usable key.
    let key = option_env!("COMPUTE_UPDATE_PUBLIC_KEY")
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or("Updates are available in signed release builds.")?;
    let updater = app
        .updater_builder()
        .pubkey(key)
        .endpoints(vec![
            "https://github.com/matt-greathouse/compute.rs/releases/latest/download/latest.json"
                .parse()
                .map_err(report)?,
        ])
        .map_err(report)?
        .build()
        .map_err(report)?;
    if let Some(update) = updater.check().await.map_err(report)? {
        if !install {
            return Ok(update.version);
        }
        update
            .download_and_install(|_, _| {}, || {})
            .await
            .map_err(report)?;
        app.restart()
    }
    Ok(String::new())
}
#[test]
fn updater_config_is_valid_at_startup() {
    let config: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    serde_json::from_value::<tauri_plugin_updater::Config>(config["plugins"]["updater"].clone())
        .expect("Tauri deserializes the updater configuration before opening Settings");
}

fn main() {
    tauri::Builder::default()
        .manage(Service::default())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_autostart::Builder::new()
                // Keep the existing login registration key across the product rename.
                .app_name("Compute")
                .args(["--background"])
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            settings,
            catalog,
            inventory,
            save,
            browser::browser_manager,
            connection::test_server,
            connection::connection,
            connection::copy_token,
            connection::copy_address,
            icons::app_icon,
            action,
            update
        ])
        .setup(|app| {
            let name = &app.package_info().name;
            let menu = MenuBuilder::new(app)
                .text("settings", "Settings…")
                .text("permissions", "Permissions…")
                .separator()
                .text("start", "Start server")
                .text("stop", "Stop server")
                .text("logs", "View server log")
                .separator()
                .text("quit", format!("Quit {name}"))
                .build()?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().context("missing icon")?.clone())
                .tooltip(name)
                .menu(&menu)
                .on_menu_event(|app, event| {
                    let id = event.id().as_ref();
                    match id {
                        "quit" => app.exit(0),
                        "start" | "stop" => {
                            let app = app.clone();
                            let id = id.to_owned();
                            tauri::async_runtime::spawn_blocking(move || {
                                if let Err(e) = app.state::<Service>().command(&app, &id) {
                                    show(&app);
                                    let _ = app.emit("notice", e.to_string());
                                }
                            });
                        }
                        "logs" => {
                            let a = app.clone();
                            tauri::async_runtime::spawn(async move {
                                if let Err(e) = action(a.clone(), "logs".into()).await {
                                    show(&a);
                                    let _ = a.emit("notice", e);
                                }
                            });
                        }
                        _ => {
                            show(app);
                            let _ = app.emit(
                                "navigate",
                                if id == "permissions" {
                                    "Permissions"
                                } else {
                                    "General"
                                },
                            );
                        }
                    }
                })
                .build(app)?;
            let registration = connection::register_cli();
            if std::env::args().any(|a| a == "--smoke-test") {
                // Exercise plugin, webview, tray and sidecar initialization without opening Settings.
                registration?;
                Settings::load()?;
                app.get_webview_window("main")
                    .context("missing Settings window")?;
                app.handle().exit(0);
            } else {
                if let Err(error) = registration {
                    eprintln!("Could not register the local plugin executable: {error}");
                }
                Service::monitor(app.handle().clone());
                if !std::env::args().any(|a| a == "--background")
                    || Settings::load().is_ok_and(|s| s.access == "unconfigured")
                {
                    show(app.handle());
                }
            }
            Ok(())
        })
        .on_window_event(|w, e| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                let _ = w.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("compute.rs failed to start");
}
