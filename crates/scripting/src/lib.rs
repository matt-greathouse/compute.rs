mod bindings;
mod schema;
use anyhow::{Context, Result, bail, ensure};
use compute_core::*;
use compute_platform::recording::Recording;
use compute_runtime::daemon;
use mlua::LuaSerdeExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};
use uuid::Uuid;
const DESKTOP: &str = include_str!("../../../apps/desktop.lua");
const MODULES: &[(&str, &str)] = &[
    ("base", include_str!("../lua/base.lua")),
    ("request", include_str!("../lua/request.lua")),
    ("session", include_str!("../lua/session.lua")),
    ("app", include_str!("../lua/app.lua")),
    ("browser", include_str!("../lua/browser.lua")),
    ("desktop", include_str!("../lua/desktop.lua")),
    ("models", include_str!("../lua/models.lua")),
    ("tools", include_str!("../lua/tools.lua")),
    ("agent", include_str!("../lua/agent.lua")),
    ("actions", include_str!("../lua/actions.lua")),
];
fn default_timeout() -> u64 {
    600
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Job {
    pub script: String,
    #[serde(default)]
    pub policy: Option<String>,
    pub session: String,
    pub command: Option<String>,
    pub schema: bool,
    pub dry_run: bool,
    pub agent_stdio: bool,
    pub args: Vec<String>,
    pub input: Value,
    pub vars: Value,
    pub token: Option<String>,
    #[serde(default = "default_timeout")]
    pub timeout: u64,
}
impl Job {
    pub fn new(path: &str) -> Self {
        Self {
            script: path.into(),
            policy: None,
            session: "default".into(),
            command: None,
            schema: false,
            dry_run: false,
            agent_stdio: false,
            args: vec![],
            input: json!({}),
            vars: json!({}),
            token: None,
            timeout: 600,
        }
    }
    pub fn configured(name: &str) -> Result<Self> {
        let settings = Settings::load()?;
        settings.configured()?;
        let apps = compute_platform::catalog::discover(&settings);
        let app = apps.get(name).context("Unknown application")?;
        permit(app.available, &format!("{name}: {}", app.reason))?;
        Ok(Self::new(&app.script))
    }
}
mod operation;
mod supervisor;
mod worker;
use operation::terminal;
pub use operation::{operation, operation_dir};
pub use worker::worker;
