use anyhow::{Context, Result, ensure};
use clap::{Args, Parser, Subcommand};
use compute_core::*;
use compute_daemon as daemon;
use compute_scripting::{Job, operation};
use serde_json::{Value, json};
use std::{
    io::{self, Read},
    net::SocketAddr,
    path::PathBuf,
    process::ExitCode,
};
use uuid::Uuid;

#[derive(Parser)]
#[command(
    name = "compute",
    version,
    about = "Control your desktop and run Lua applications"
)]
struct Cli {
    #[arg(
        long,
        global = true,
        default_value = "default",
        env = "COMPUTE_SESSION"
    )]
    session: String,
    #[arg(long, global = true, env = "COMPUTE_TOKEN", hide_env_values = true)]
    token: Option<String>,
    #[arg(long, global = true)]
    json: bool,
    #[arg(long, global = true)]
    no_start: bool,
    #[command(subcommand)]
    command: Cmd,
}
#[derive(Subcommand)]
enum Cmd {
    /// Start, stop or inspect the local daemon
    Daemon {
        #[arg(value_parser=["run","start","stop","status"])]
        action: String,
    },
    /// Manage exclusive desktop access
    Session(Params),
    /// Print desktop lease activity in Prometheus text format
    Metrics,
    /// Run a program with an inherited desktop lease. Child output passes through directly.
    Exec {
        #[arg(long, default_value_t = 30000)]
        wait_ms: u64,
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        argv: Vec<std::ffi::OsString>,
    },
    /// Snapshot, screenshot, state, wake, wait or inspect permissions
    Desktop(Params),
    /// Click, move, drag, scroll, type or press a chord
    Input(Params),
    /// Read, write or paste
    Clipboard(Params),
    Window(Params),
    Target(Params),
    Observe(Params),
    Image(Params),
    Browser(Params),
    /// Invoke any method by protocol name
    Call(Params),
    /// Execute JSON steps from stdin
    Batch {
        #[arg(long)]
        keep_going: bool,
    },
    /// Execute a Lua file in a supervised process
    Run {
        script: String,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        agent_stdio: bool,
        #[arg(long, default_value_t = 600)]
        timeout: u64,
        #[arg(long = "var")]
        vars: Vec<String>,
        #[arg(last = true)]
        args: Vec<String>,
    },
    /// Discover or execute a registered app or a local Lua file
    App {
        #[command(subcommand)]
        action: App,
    },
    /// Get, result, cancel, approve or deny
    Operation {
        action: String,
        id: Uuid,
        #[arg(long)]
        approval_id: Option<String>,
        /// Poll get or result until the operation ends or the specified seconds elapse
        #[arg(long, default_value_t = 0)]
        wait: u64,
        #[arg(long)]
        note: Option<String>,
    },
    /// Serve configured applications or a single file at /v1 and /mcp
    Serve {
        app: Option<String>,
        #[arg(long)]
        listen: Option<SocketAddr>,
    },
    /// Path, show, init or test model configuration
    Config {
        #[arg(value_parser=["path","show","init","test"])]
        action: String,
        #[arg(long)]
        profile: Option<String>,
    },
    Doctor,
    Schema,
    Capabilities,
    Ping,
    #[command(hide = true)]
    Worker {
        dir: PathBuf,
    },
    #[command(hide = true)]
    Supervise {
        id: Uuid,
    },
}
#[derive(Args)]
struct Params {
    method: String,
    /// Named options, e.g. --target @e1 or --x 40 --y 50
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    args: Vec<String>,
}
#[derive(Subcommand)]
enum App {
    Schema {
        app: String,
    },
    Run {
        app: String,
        command: String,
        #[arg(long)]
        dry_run: bool,
        #[arg(long = "async")]
        background: bool,
        #[arg(long, default_value_t = 600)]
        timeout: u64,
        #[arg(long)]
        input: Option<String>,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    Launch {
        query: String,
    },
    Active,
    ActivatePid {
        pid: u32,
    },
}
fn camel(k: &str) -> String {
    let mut iter = k.split('-');
    let mut name = iter.next().unwrap_or("").to_owned();
    for part in iter {
        let mut chars = part.chars();
        if let Some(c) = chars.next() {
            name.extend(c.to_uppercase());
            name.push_str(chars.as_str());
        }
    }
    name
}
fn parse(args: &[String]) -> Result<Value> {
    let mut p = json!({});
    let mut args = args.iter().peekable();
    while let Some(a) = args.next() {
        let flag = a.strip_prefix("--").context("use --name value arguments")?;
        let (key, raw) = if let Some((k, v)) = flag.split_once('=') {
            (k, v)
        } else if args.peek().is_some_and(|s| !s.starts_with("--")) {
            (flag, args.next().unwrap().as_str())
        } else {
            (flag, "true")
        };
        if key == "params" {
            p = serde_json::from_str(raw)?;
            ensure!(p.is_object(), "params must be an object");
            continue;
        }
        let name = camel(key);
        ensure!(p.get(&name).is_none(), "duplicate argument {name}");
        p[name] = if matches!(
            key,
            "text"
                | "name"
                | "keys"
                | "title"
                | "message"
                | "id"
                | "path"
                | "target"
                | "query"
                | "value"
        ) {
            json!(raw)
        } else {
            serde_json::from_str(raw).unwrap_or_else(|_| json!(raw))
        };
    }
    Ok(p)
}
fn job(app: &str) -> Result<Job> {
    if app.ends_with(".lua") || app == "builtin:desktop" {
        Ok(Job::new(app))
    } else {
        Job::configured(app)
    }
}
fn execute(cli: Cli) -> Result<Value> {
    let exe = std::env::current_exe()?;
    let session = &cli.session;
    ensure!(valid_name(session), "invalid session");
    let token = cli.token;
    let call = |m: &str, p: Value| -> Result<Value> {
        if !cli.no_start {
            daemon::ensure_started(&exe)?;
        }
        let owned = token.is_none()
            && !matches!(m, "ping" | "shutdown" | "schema" | "capabilities")
            && (m != "permissions" || p["request"] == true)
            && !m.starts_with("control_session_");
        let key = if owned {
            Some(daemon::acquire(session, "cli", 0)?)
        } else {
            token.clone()
        };
        let r = daemon::send(&Request::new(session, m, p, key.clone()));
        if owned {
            daemon::release(session, key.as_ref().unwrap())?;
        }
        r
    };
    let group = |prefix: &str, params: Params| {
        let m = params.method.replace('-', "_");
        let name = match (prefix, m.as_str()) {
            ("input", "move" | "drag" | "down" | "up") => format!("mouse_{m}"),
            ("desktop", "session_state" | "wake") => format!("desktop_{m}"),
            ("browser", "open") => "open_url".to_string(),
            ("desktop" | "input" | "", _) => m,
            _ => format!("{prefix}_{m}"),
        };
        call(&name, parse(&params.args)?)
    };
    match cli.command {
        Cmd::Exec { wait_ms, argv } => {
            if !cli.no_start {
                daemon::ensure_started(&exe)?;
            }
            let owned = token.is_none();
            let key = match token {
                Some(k) => {
                    data(daemon::send(&Request::new(
                        session,
                        "control_session_renew",
                        json!({}),
                        Some(k.clone()),
                    ))?)?;
                    k
                }
                None => daemon::acquire(session, "exec", wait_ms)?,
            };
            let status = child_with_lease(session, &key, &argv);
            if owned {
                daemon::release(session, &key)?;
            }
            ensure!(status?.success(), "child command failed");
            Ok(Value::Null)
        }
        Cmd::Worker { dir } => {
            compute_scripting::worker(&dir)?;
            Ok(Value::Null)
        }
        Cmd::Supervise { id } => {
            let j: Job = serde_json::from_reader(io::stdin())?;
            j.finish(id)?;
            Ok(Value::Null)
        }
        Cmd::Daemon { action } => match action.as_str() {
            "run" => {
                daemon::serve()?;
                Ok(Value::Null)
            }
            "start" => Ok(ok(daemon::ensure_started(&exe)?)),
            "stop" => daemon::send(&Request::new(session, "shutdown", json!({}), None)),
            _ => Ok(ok(daemon::ping()?)),
        },
        Cmd::Config { action, profile } => {
            let path = home()?.join("config.toml");
            match action.as_str() {
                "path" => Ok(ok(json!({"path":path}))),
                "init" => {
                    ensure!(!path.try_exists()?, "configuration exists");
                    Settings::default().save()?;
                    Ok(ok(json!({"path":path})))
                }
                "test" => Ok(ok(compute_inference::chat(
                    &Settings::load()?,
                    &json!({"profile":profile,"messages":[{"role":"user","content":"Reply with OK"}],"max_tokens":10}),
                    None,
                )?)),
                _ => Ok(ok(json!(Settings::load()?))),
            }
        }
        Cmd::Serve { app, listen } => {
            compute_server::serve(app, listen)?;
            Ok(Value::Null)
        }
        Cmd::Run {
            script,
            dry_run,
            agent_stdio,
            timeout,
            vars,
            args,
        } => {
            let mut j = Job::new(&script);
            j.agent_stdio = agent_stdio;
            j.dry_run = dry_run;
            j.timeout = timeout;
            j.args = args;
            j.session = session.clone();
            j.token = token;
            for v in vars {
                let (k, v) = v.split_once('=').context("expected --var name=value")?;
                j.vars[k] = json!(v)
            }
            j.run(false)
        }
        Cmd::App { action } => match action {
            App::Launch { query } => call("app_launch", json!({"query":query})),
            App::Active => call("app_active", json!({})),
            App::ActivatePid { pid } => call("app_activate_pid", json!({"pid":pid})),
            App::Schema { app } => {
                let mut j = job(&app)?;
                j.schema = true;
                j.run(false)
            }
            App::Run {
                app,
                command,
                dry_run,
                background,
                timeout,
                input,
                args,
            } => {
                let mut j = job(&app)?;
                j.session = session.clone();
                j.token = token;
                j.timeout = timeout;
                j.command = Some(command);
                j.dry_run = dry_run;
                j.input = match input {
                    Some(s) => {
                        ensure!(args.is_empty(), "choose --input or named fields");
                        serde_json::from_str(&s)?
                    }
                    None => parse(&args)?,
                };
                j.run(background)
            }
        },
        Cmd::Operation {
            action,
            id,
            approval_id,
            note,
            wait,
        } => {
            ensure!(
                wait == 0 || matches!(action.as_str(), "get" | "result"),
                "--wait applies to get and result"
            );
            let start = std::time::Instant::now();
            loop {
                let state = operation(id, &action, &json!({"approvalId":approval_id,"note":note}))?;
                if state["data"]["status"] != "running" || start.elapsed().as_secs() >= wait {
                    break Ok(state);
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
        Cmd::Metrics => {
            let v = data(call("control_session_metrics", json!({}))?)?;
            if cli.json {
                return Ok(ok(v));
            }
            print!("{}", metrics(session, &v));
            Ok(Value::Null)
        }
        Cmd::Batch { keep_going } => {
            let steps: Value = serde_json::from_reader(io::stdin().take(32 * 1024 * 1024))?;
            call("batch", json!({"steps":steps,"stopOnError":!keep_going}))
        }
        Cmd::Ping => call("ping", json!({})),
        Cmd::Schema => call("schema", json!({})),
        Cmd::Capabilities => call("capabilities", json!({})),
        Cmd::Doctor => Ok(ok(
            json!({"version":env!("CARGO_PKG_VERSION"),"platform":std::env::consts::OS,"home":home()?,"settings":Settings::load().is_ok(),"daemon":daemon::ping().ok(),"permissions":compute_platform::permissions(false).ok()}),
        )),
        Cmd::Session(p) => group("control_session", p),
        Cmd::Input(p) => group("input", p),
        Cmd::Desktop(p) => group("desktop", p),
        Cmd::Window(p) => group("window", p),
        Cmd::Browser(p) => group("browser", p),
        Cmd::Image(p) => group("image", p),
        Cmd::Target(p) => group("target", p),
        Cmd::Observe(p) => group("observe", p),
        Cmd::Clipboard(p) => group("clipboard", p),
        Cmd::Call(p) => group("", p),
    }
}
fn metrics(session: &str, v: &Value) -> String {
    fn escape(s: &str) -> String {
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
    }
    let mut out = format!(
        "# TYPE compute_desktop_active gauge\ncompute_desktop_active {}\n# TYPE compute_lease_seconds_remaining gauge\ncompute_lease_seconds_remaining {}\n# TYPE compute_events_total counter\n",
        u8::from(v["active"] == true),
        v["remainingMs"].as_u64().unwrap_or(0) as f64 / 1000.
    );
    if let Some(counts) = v["counts"].as_object() {
        for (kind, n) in counts {
            out.push_str(&format!(
                "compute_events_total{{session=\"{}\",kind=\"{}\"}} {}\n",
                escape(session),
                escape(kind),
                n
            ));
        }
    }
    out
}
fn child_with_lease(
    session: &str,
    key: &str,
    argv: &[std::ffi::OsString],
) -> Result<std::process::ExitStatus> {
    use std::time::{Duration, Instant};
    let mut child = std::process::Command::new(&argv[0])
        .args(&argv[1..])
        .env("COMPUTE_SESSION", session)
        .env("COMPUTE_TOKEN", key)
        .spawn()?;
    let mut renewed = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if renewed.elapsed() >= Duration::from_secs(60) {
            let req = Request::new(
                session,
                "control_session_renew",
                json!({}),
                Some(key.to_owned()),
            );
            if let Err(err) = daemon::send(&req).and_then(data) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(err.context("lease renewal failed"));
            }
            renewed = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn main() -> ExitCode {
    // A long-lived daemon must not retain the calling process's redirected pipes.
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::{Foundation::*, System::Console::*};
        for id in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            let h = GetStdHandle(id);
            if !h.is_null() && h != INVALID_HANDLE_VALUE {
                SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_max_level(tracing::Level::WARN)
        .init();
    let cli = Cli::parse();
    let json = cli.json;
    let r = execute(cli).unwrap_or_else(|e| error("compute_error", format!("{e:#}")));
    if r.is_null() {
        return ExitCode::SUCCESS;
    }
    let success = r["ok"] == true && r["data"]["failed"].as_u64().unwrap_or(0) == 0;
    if json {
        println!("{r}")
    } else if r["ok"] == true {
        println!("{:#}", r["data"])
    } else {
        eprintln!("Error: {}", r["error"].as_str().unwrap_or("command failed"));
    }
    if success {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arguments() {
        let v =
            parse(&["--x", "-5", "--text", "012", "--dry-run", "--at-offset=3"].map(String::from))
                .unwrap();
        assert_eq!(v, json!({"x":-5,"text":"012","dryRun":true,"atOffset":3}));
    }
    #[test]
    fn duplicate_option() {
        assert!(parse(&["--flag".into(), "--flag".into()]).is_err())
    }
    #[test]
    fn prometheus_labels() {
        let s = metrics(
            "demo",
            &json!({"active":true,"remainingMs":1250,"counts":{"a\"b\nc\\d":1}}),
        );
        assert!(s.contains("compute_lease_seconds_remaining 1.25"));
        assert!(s.contains(r#"kind="a\"b\nc\\d""#));
    }
    #[test]
    fn interface() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }
}
