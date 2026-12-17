mod server;
use anyhow::{Context, Result, ensure};
use clap::{Args, Parser, Subcommand};
use compute_core::*;
use compute_runtime::daemon;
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
    #[command(subcommand)]
    Session(Session),
    #[command(subcommand)]
    Desktop(Desktop),
    #[command(subcommand)]
    App(App),
    #[command(subcommand)]
    Window(Window),
    #[command(subcommand)]
    Screen(Screen),
    #[command(subcommand)]
    Observe(Observe),
    #[command(subcommand)]
    Target(Target),
    #[command(subcommand)]
    Mouse(Mouse),
    #[command(subcommand)]
    Keyboard(Keyboard),
    #[command(subcommand)]
    Clipboard(Clipboard),
    #[command(subcommand)]
    Image(Image),
    #[command(subcommand)]
    Browser(Browser),
    #[command(subcommand)]
    Integration(Integration),
    #[command(subcommand)]
    Apps(Apps),
    #[command(subcommand)]
    Model(Model),
    /// Print desktop lease activity in Prometheus text format
    Metrics,
    /// Run a program with an inherited desktop lease. Child output passes through directly.
    Exec {
        #[arg(long, default_value_t = 30000)]
        wait_ms: u64,
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        argv: Vec<std::ffi::OsString>,
    },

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
    Workflow {
        #[command(subcommand)]
        action: Workflow,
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
    #[command(subcommand)]
    Server(Server),
    /// Path, show or init configuration
    Config {
        #[arg(value_parser=["path","show","init"])]
        action: String,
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
enum Workflow {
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
}

#[derive(Args)]
struct Flags {
    /// Parameters as --name value pairs, or --params JSON
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    args: Vec<String>,
}

macro_rules! group {
    ($name:ident { $($variant:ident => $method:literal),* })=>{
        #[derive(Subcommand)]
        enum $name { $($variant(Flags),)* }
        impl $name {
            fn invoke(self, call:impl Fn(&str,Value)->Result<Value>)->Result<Value>{
                match self { $(Self::$variant(p)=>call($method,parse(&p.args)?),)* }
            }
        }
    }
}
group!(Session {
    Acquire => "session.acquire",
    Resume => "session.resume",
    Renew => "session.renew",
    Release => "session.release",
    Status => "session.status",
    Metrics => "session.metrics",
    Events => "session.events"
});
group!(Desktop {
    Status => "desktop.status",
    Wake => "desktop.wake",
    State => "desktop.state",
    Permissions => "desktop.permissions",
    OpenPermissions => "desktop.open_permissions",
    Wait => "desktop.wait"
});
group!(App {
    Active => "app.active",
    Launch => "app.launch",
    Activate => "app.activate"
});
group!(Window {
    Active => "window.active",
    List => "window.list",
    Activate => "window.activate",
    Close => "window.close",
    Bounds => "window.bounds"
});
group!(Screen {
    Snapshot => "screen.snapshot",
    Capture => "screen.capture"
});
group!(Observe {
    Events => "observe.events",
    Frames => "observe.frames"
});
group!(Target {
    Get => "target.get",
    Find => "target.find",
    Resolve => "target.resolve",
    Explain => "target.explain"
});
group!(Mouse {
    Click => "mouse.click",
    Down => "mouse.down",
    Up => "mouse.up",
    Move => "mouse.move",
    Drag => "mouse.drag",
    Scroll => "mouse.scroll"
});
group!(Keyboard {
    Press => "keyboard.press",
    Type => "keyboard.type"
});
group!(Clipboard {
    Read => "clipboard.read",
    Write => "clipboard.write",
    Paste => "clipboard.paste"
});
group!(Image {
    Info => "image.info",
    Split => "image.split"
});
group!(Integration { Invoke => "integration.invoke" });
#[derive(Subcommand)]
enum Browser {
    Open(Flags),
    Inspect(Flags),
    /// Register the local extension host for this browser family
    Setup(Flags),
    #[command(hide = true)]
    Invite(Flags),
    /// Unregister this browser's native messaging host
    Remove(Flags),
    Status(Flags),
    Profiles(Flags),
    /// Approve the code shown in the extension popup
    Pair(Flags),
    Unpair(Flags),
    Select(Flags),
    /// Start a blank isolated profile for extension setup
    Launch(Flags),
}
impl Browser {
    fn invoke(self, call: impl Fn(&str, Value) -> Result<Value>) -> Result<Value> {
        let (action, p) = match self {
            Self::Open(p) => return call("browser.open", parse(&p.args)?),
            Self::Inspect(p) => return call("browser.inspect", parse(&p.args)?),
            Self::Setup(p) => ("setup", p),
            Self::Invite(p) => ("invite", p),
            Self::Remove(p) => ("remove", p),
            Self::Status(p) => ("status", p),
            Self::Profiles(p) => ("profiles", p),
            Self::Pair(p) => ("pair", p),
            Self::Unpair(p) => ("unpair", p),
            Self::Select(p) => ("select", p),
            Self::Launch(p) => ("launch", p),
        };
        daemon::ensure_started(&std::env::current_exe()?)?;
        Ok(ok(compute_runtime::registration::local(
            action,
            parse(&p.args)?,
        )?))
    }
}
group!(Model {
    Chat => "model.chat",
    Test => "model.test"
});

#[derive(Subcommand)]
enum Server {
    /// Serve MCP on stdin/stdout for one local client without opening a port
    Stdio,
    /// Run the shared HTTP/MCP listener in the foreground
    Start {
        #[arg(long)]
        listen: Option<SocketAddr>,
    },
    Status,
    Stop,
}
#[derive(Subcommand)]
enum Apps {
    List,
    Info {
        id: String,
    },
    Refresh,
    /// Register a trusted package from its app.toml manifest
    Install {
        manifest: PathBuf,
    },
}
fn apps(action: Apps) -> Result<Value> {
    let mut settings = Settings::load()?;
    let root = home()?;
    if let Apps::Install { manifest } = action {
        let (id, path) = compute_platform::catalog::install(&root, &manifest, &settings)?;
        settings.apps.insert(id.clone(), path);
        settings.save()?;
        service::refresh(&root)?;
        return Ok(ok(json!({"installed":id})));
    }
    let catalog = compute_platform::catalog::discover(&settings);
    match action {
        Apps::Info { id } => Ok(ok(json!(catalog.get(&id).context("Unknown application")?))),
        Apps::Refresh => {
            service::refresh(&root)?;
            Ok(ok(json!(catalog)))
        }
        _ => Ok(ok(json!(catalog))),
    }
}
fn parse(args: &[String]) -> Result<Value> {
    let mut p = json!({});
    let count = args.len();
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
            ensure!(
                count == if flag.contains('=') { 1 } else { 2 },
                "choose --params or individual arguments"
            );
            p = serde_json::from_str(raw)?;
            ensure!(p.is_object(), "params must be an object");
            continue;
        }
        let name = key.replace('-', "_");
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
                | "product"
                | "profile"
                | "code"
                | "selector"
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
        if m == "model.test" {
            Settings::load()?.require_full()?;
            return Ok(ok(compute_inference::test(
                &Settings::load()?,
                p["profile"].as_str(),
                None,
            )?));
        }
        protocol::Command::parse(m, &p)?;
        let cfg = Settings::load()?;
        let control = matches!(
            m,
            "ping" | "schema" | "capabilities" | "daemon.stop" | "session.release"
        ) || m == "desktop.permissions" && p["request"] != true;
        if !control {
            cfg.configured()?;
        }
        if !cli.no_start {
            daemon::ensure_started(&exe)?;
        }
        let owned = token.is_none()
            && !matches!(m, "ping" | "daemon.stop" | "schema" | "capabilities")
            && (m != "desktop.permissions" || p["request"] == true)
            && !m.starts_with("session.");
        let key = if owned {
            Some(daemon::acquire(session, "cli", 0)?)
        } else {
            token.clone()
        };
        let mut request = Request::new(session, m, p, key.clone());
        if !control {
            request.policy = Some(cfg.policy_id());
        }
        let r = daemon::send(&request);
        if owned {
            daemon::release(session, key.as_ref().unwrap())?;
        }
        r
    };

    match cli.command {
        Cmd::Exec { wait_ms, argv } => {
            Settings::load()?.require_full()?;
            if !cli.no_start {
                daemon::ensure_started(&exe)?;
            }
            let owned = token.is_none();
            let key = match token {
                Some(k) => {
                    data(daemon::send(&Request::new(
                        session,
                        "session.renew",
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
            "stop" => daemon::send(&Request::new(session, "daemon.stop", json!({}), None)),
            _ => Ok(ok(daemon::ping()?)),
        },
        Cmd::Config { action } => {
            let path = home()?.join("config.toml");
            match action.as_str() {
                "path" => Ok(ok(json!({"path":path}))),
                "init" => {
                    ensure!(!path.try_exists()?, "configuration exists");
                    Settings::default().save()?;
                    Ok(ok(json!({"path":path})))
                }

                _ => Ok(ok(json!(Settings::load()?))),
            }
        }
        Cmd::Apps(action) => apps(action),
        Cmd::Server(Server::Stdio) => {
            server::stdio()?;
            Ok(Value::Null)
        }
        Cmd::Server(Server::Status) => Ok(ok(service::status(&home()?)?)),
        Cmd::Server(Server::Stop) => Ok(ok(service::stop(&home()?)?)),
        Cmd::Server(Server::Start { listen }) => {
            server::serve(listen)?;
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
        Cmd::Workflow { action } => match action {
            Workflow::Schema { app } => {
                let mut j = job(&app)?;
                j.schema = true;
                j.run(false)
            }
            Workflow::Run {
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
                let state =
                    operation(id, &action, &json!({"approval_id":approval_id,"note":note}))?;
                if state["data"]["status"] != "running" || start.elapsed().as_secs() >= wait {
                    break Ok(state);
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
        Cmd::Metrics => {
            let v = data(call("session.metrics", json!({}))?)?;
            if cli.json {
                return Ok(ok(v));
            }
            print!("{}", metrics(session, &v));
            Ok(Value::Null)
        }
        Cmd::Batch { keep_going } => {
            let steps: Value = serde_json::from_reader(io::stdin().take(32 * 1024 * 1024))?;
            call("batch", json!({"steps":steps,"stop_on_error":!keep_going}))
        }
        Cmd::Ping => call("ping", json!({})),
        Cmd::Schema => call("schema", json!({})),
        Cmd::Capabilities => call("capabilities", json!({})),
        Cmd::Doctor => Ok(ok(
            json!({"version":env!("CARGO_PKG_VERSION"),"platform":std::env::consts::OS,"home":home()?,"settings":Settings::load().is_ok(),"daemon":daemon::ping().ok(),"permissions":compute_platform::permissions(false).ok()}),
        )),
        Cmd::Session(action) => action.invoke(call),
        Cmd::Desktop(action) => action.invoke(call),
        Cmd::App(action) => action.invoke(call),
        Cmd::Window(action) => action.invoke(call),
        Cmd::Screen(action) => action.invoke(call),
        Cmd::Observe(action) => action.invoke(call),
        Cmd::Target(action) => action.invoke(call),
        Cmd::Mouse(action) => action.invoke(call),
        Cmd::Keyboard(action) => action.invoke(call),
        Cmd::Clipboard(action) => action.invoke(call),
        Cmd::Image(action) => action.invoke(call),
        Cmd::Integration(action) => action.invoke(call),
        Cmd::Browser(action) => action.invoke(call),
        Cmd::Model(action) => action.invoke(call),
        Cmd::Call(p) => call(&p.method, parse(&p.args)?),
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
        v["remaining_ms"].as_u64().unwrap_or(0) as f64 / 1000.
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
    let settings = Settings::load()?;
    settings.require_full()?;
    let policy = settings.policy_id();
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
        if let Err(error) = Settings::load().and_then(|s| s.check_policy(Some(&policy))) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        if renewed.elapsed() >= Duration::from_secs(60) {
            let req = Request::new(session, "session.renew", json!({}), Some(key.to_owned()));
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
    let cli = Cli::try_parse().unwrap_or_else(|e| {
        if e.use_stderr()
            && std::env::args_os()
                .take_while(|arg| arg != "--")
                .any(|arg| arg == "--json")
        {
            println!("{}", error("invalid_input", e));
            std::process::exit(2);
        }
        e.exit()
    });
    // Only JSON-RPC messages may be written to an MCP client's stdout.
    let json = cli.json && !matches!(cli.command, Cmd::Server(Server::Stdio));
    let r = execute(cli).unwrap_or_else(|e| {
        error(
            e.downcast_ref::<ComputeError>()
                .map(ComputeError::code)
                .unwrap_or("compute_error"),
            format!("{e:#}"),
        )
    });
    if r.is_null() {
        return ExitCode::SUCCESS;
    }
    let success = r["ok"] == true && r["data"]["failed"].as_u64().unwrap_or(0) == 0;
    if json {
        println!("{r}")
    } else if r["ok"] == true {
        println!("{:#}", r["data"])
    } else {
        eprintln!(
            "Error: {}",
            r["error"]["message"].as_str().unwrap_or("command failed")
        );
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
        assert_eq!(v, json!({"x":-5,"text":"012","dry_run":true,"at_offset":3}));
    }
    #[test]
    fn duplicate_option() {
        assert!(parse(&["--flag".into(), "--flag".into()]).is_err())
    }
    #[test]
    fn prometheus_labels() {
        let s = metrics(
            "demo",
            &json!({"active":true,"remaining_ms":1250,"counts":{"a\"b\nc\\d":1}}),
        );
        assert!(s.contains("compute_lease_seconds_remaining 1.25"));
        assert!(s.contains(r#"kind="a\"b\nc\\d""#));
    }
    #[test]
    fn every_protocol_method_has_a_cli_command() {
        for name in protocol::METHODS {
            let path = name.replace('_', "-");
            Cli::try_parse_from(std::iter::once("compute").chain(path.split('.')))
                .unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
    #[test]
    fn interface() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }
}
