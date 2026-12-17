use anyhow::{Context, Result, bail, ensure};
use axum::{
    Json, Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, Method, StatusCode, Uri},
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use compute_core::*;
use compute_scripting::{Job, operation};
use serde_json::{Value, json};
use std::{collections::BTreeMap, net::SocketAddr, path::Path, sync::Arc};
use subtle::ConstantTimeEq;
use uuid::Uuid;

struct Server {
    tools: Vec<(String, String, String, Value)>,
    unavailable: std::collections::BTreeSet<String>,
    policy: String,
    apps: BTreeMap<String, String>,
    schemas: BTreeMap<String, Value>,
    origins: Vec<String>,
    token: Option<String>,
    addr: SocketAddr,
}
impl Server {
    fn new(config: Settings, addr: SocketAddr, token: Option<String>) -> Result<Self> {
        let token = token.filter(|v| !v.trim().is_empty());
        ensure!(
            addr.ip().is_loopback() || token.is_some(),
            "set COMPUTE_SERVER_TOKEN before binding outside loopback"
        );
        config.configured()?;
        let mut unavailable = std::collections::BTreeSet::new();
        let mut schemas = BTreeMap::new();
        let mut apps = BTreeMap::new();
        for (name, app) in compute_platform::catalog::discover(&config) {
            if !app.available {
                unavailable.insert(name);
                continue;
            }
            let mut job = Job::new(&app.script);
            job.schema = true;
            job.timeout = 15;
            job.policy = Some(config.policy_id());
            match job.run(false).and_then(data) {
                Ok(schema) => {
                    schemas.insert(name.clone(), schema);
                    apps.insert(name, app.script);
                }
                Err(e) if name != "desktop" => eprintln!("Skipping {name}: {e}"),
                Err(e) => return Err(e),
            }
        }
        let mut server = Self {
            tools: vec![],
            unavailable,
            policy: config.policy_id(),
            apps,
            schemas,
            origins: config.origins,
            token,
            addr,
        };
        server.tools = server.tools();
        Ok(server)
    }
    fn permits(&self, h: &HeaderMap) -> bool {
        let Some(host) = h.get("host").and_then(|v| v.to_str().ok()) else {
            return false;
        };
        if self.addr.ip().is_loopback()
            && host != self.addr.to_string()
            && host != format!("localhost:{}", self.addr.port())
        {
            return false;
        }
        if let Some(origin) = h.get("origin") {
            let Ok(origin) = origin.to_str() else {
                return false;
            };
            if !self.origins.iter().any(|v| v == origin) && origin != format!("http://{host}") {
                return false;
            }
        }
        if let Some(token) = &self.token {
            let supplied = h
                .get("authorization")
                .map(|v| v.as_bytes())
                .unwrap_or_default();
            return bool::from(supplied.ct_eq(format!("Bearer {token}").as_bytes()));
        }
        true
    }
    fn run(&self, app: &str, command: &str, input: Value, background: bool) -> Result<Value> {
        permit(
            !self.unavailable.contains(app),
            "App unavailable. Check installation and permissions in Compute Settings.",
        )?;
        let mut job = Job::new(self.apps.get(app).context("unknown app")?);
        ensure!(
            self.schemas[app]["commands"].get(command).is_some(),
            "unknown command"
        );
        job.policy = Some(self.policy.clone());
        job.command = Some(command.into());
        job.input = input;
        let mut response = job.run(background)?;
        if response["ok"] == true && app == "desktop" && command == "observe" && !background {
            let result = &mut response["data"]["result"];
            if result.is_object() {
                let target = if result["__ac_mcp_result"] == true {
                    &mut result["structured"]
                } else {
                    result
                };
                if let Some(id) = target["suggested_app"].as_str() {
                    let tools: Vec<_> = self
                        .tools
                        .iter()
                        .filter(|t| t.1 == id)
                        .map(|t| &t.0)
                        .collect();
                    target["suggested_tools"] = json!(tools);
                }
            }
        }
        Ok(response)
    }
    fn route(&self, m: &Method, uri: &Uri, b: Value) -> Result<Value> {
        let parts = uri.path().trim_matches('/').split('/').collect::<Vec<_>>();
        let bg = uri
            .query()
            .is_some_and(|q| q.split('&').any(|s| s == "async=true"));
        match (m.as_str(), parts.as_slice()) {
            ("GET", ["v2", "health"]) => Ok(ok(
                json!({"status":"ready","apps":self.apps.keys().collect::<Vec<_>>()}),
            )),
            ("GET", ["v2", "apps"]) => Ok(ok(json!(self.schemas))),
            ("GET", ["v2", "apps", name]) => {
                Ok(ok(self.schemas.get(*name).context("unknown app")?.clone()))
            }
            ("POST", ["v2", "apps", app, cmd]) => self.run(app, cmd, b, bg),
            ("GET", ["v2", "operations", id]) => operation(id.parse()?, "get", &b),
            ("GET", ["v2", "operations", id, "result"]) => operation(id.parse()?, "result", &b),
            (
                "POST",
                [
                    "v2",
                    "operations",
                    id,
                    action @ ("cancel" | "approve" | "deny"),
                ],
            ) => operation(id.parse()?, action, &b),
            _ => bail!(ComputeError::RouteNotFound),
        }
    }
    fn tools(&self) -> Vec<(String, String, String, Value)> {
        let mut tools = vec![];
        for (name, schema) in &self.schemas {
            if let Some(commands) = schema["commands"].as_object() {
                for (cmd, spec) in commands {
                    let n = format!("{name}.{cmd}");
                    let mut schema = spec["input"].clone();
                    schema["properties"]["_async"] = json!({"type":"boolean","description":"Return an operation ID for background execution"});
                    tools.push((
                        n.clone(),
                        name.clone(),
                        cmd.clone(),
                        json!({"name":n,"description":spec["description"],"inputSchema":schema}),
                    ));
                }
            }
        }
        for action in ["get", "result", "cancel", "approve", "deny"] {
            let n = format!("operation.{action}");
            tools.push((n.clone(),"".into(),action.into(),json!({"name":n,"description":format!("{action} an operation"),"inputSchema":{"type":"object","properties":{"id":{"type":"string"},"approval_id":{"type":"string"},"note":{"type":"string"}},"required":["id"]}})))
        }
        tools
    }
    fn rpc(&self, msg: &Value) -> Result<Value> {
        let p = &msg["params"];
        match field(msg, "method")? {
            "initialize" => {
                let v = p["protocolVersion"]
                    .as_str()
                    .filter(|v| matches!(*v, "2025-03-26" | "2025-06-18"))
                    .unwrap_or("2025-11-25");
                Ok(
                    json!({"protocolVersion":v,"capabilities":{"tools":{}},"serverInfo":{"name":"compute","version":env!("CARGO_PKG_VERSION")}}),
                )
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools":self.tools.iter().map(|t|&t.3).collect::<Vec<_>>()})),
            "tools/call" => {
                let name = field(p, "name")?;
                if name
                    .split_once('.')
                    .is_some_and(|(id, _)| self.unavailable.contains(id))
                {
                    return tool_result(error(
                        "permission_denied",
                        "App unavailable. Check installation and permissions in Compute Settings.",
                    ));
                }
                let (_, app, cmd, _) = self
                    .tools
                    .iter()
                    .find(|v| v.0 == name)
                    .context("unknown tool")?;
                let mut args = p.get("arguments").cloned().unwrap_or_else(|| json!({}));
                let bg = args
                    .as_object_mut()
                    .context("expected arguments object")?
                    .remove("_async")
                    == Some(Value::Bool(true));
                let response = if app.is_empty() {
                    operation(field(&args, "id")?.parse::<Uuid>()?, cmd, &args)?
                } else {
                    self.run(app, cmd, args, bg)?
                };
                tool_result(response)
            }
            _ => bail!(ComputeError::RpcMethodNotFound),
        }
    }
}
fn public(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.retain(|k, _| {
                !k.starts_with("__ac_") && !matches!(k.as_str(), "script" | "trace" | "token")
            });
            for child in m.values_mut() {
                public(child)
            }
        }
        Value::Array(a) => a.iter_mut().for_each(public),
        Value::String(s)
            if s.starts_with('/')
                || s.starts_with("\\\\")
                || s.as_bytes().get(1) == Some(&b':') =>
        {
            *v = Value::Null
        }
        _ => {}
    }
}
fn tool_result(r: Value) -> Result<Value> {
    if r["ok"] != true {
        return Ok(
            json!({"isError":true,"structuredContent":{"error":r["error"]},"content":[{"type":"text","text":r["error"]["message"]}]}),
        );
    }
    let raw = r["data"].get("result").unwrap_or(&r["data"]);
    let custom = raw["__ac_mcp_result"] == true;
    let mut value = if custom {
        raw["structured"].clone()
    } else {
        raw.clone()
    };
    public(&mut value);
    let text = if custom {
        raw["text"].clone()
    } else {
        json!(value.to_string())
    };
    let mut content = vec![json!({"type":"text","text":text})];
    if custom && let Some(items) = raw["images"].as_array() {
        for item in items.iter().take(8) {
            let path = Path::new(field(item, "path")?);
            ensure!(
                path.is_file() && path.metadata()?.len() <= 16_777_216,
                "image unavailable"
            );
            let bytes = std::fs::read(path)?;
            let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                "image/png"
            } else if bytes.starts_with(b"\xff\xd8\xff") {
                "image/jpeg"
            } else {
                bail!("invalid image")
            };
            content.push(json!({"type":"image","data":STANDARD.encode(bytes),"mimeType":mime}));
        }
    }
    Ok(json!({"isError":false,"content":content,"structuredContent":value}))
}
fn response(status: StatusCode, b: Value) -> Response {
    (status, Json(b)).into_response()
}
fn rpc_error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}
fn rpc_request(bytes: &[u8]) -> Result<Value, Value> {
    let msg: Value = serde_json::from_slice(bytes)
        .map_err(|_| rpc_error(&Value::Null, -32700, "parse error"))?;
    if msg["jsonrpc"] != "2.0"
        || !msg["method"].is_string()
        || msg
            .get("id")
            .is_some_and(|id| !id.is_string() && !id.is_number())
    {
        return Err(rpc_error(&Value::Null, -32600, "invalid request"));
    }
    Ok(msg)
}
fn rpc_response(id: &Value, result: Result<Value>) -> Value {
    match result {
        Ok(value) => json!({"jsonrpc":"2.0","id":id,"result":value}),
        Err(err) => {
            let code = if matches!(
                err.downcast_ref::<ComputeError>(),
                Some(ComputeError::RpcMethodNotFound)
            ) {
                -32601
            } else {
                -32602
            };
            rpc_error(id, code, &err.to_string())
        }
    }
}
pub fn stdio() -> Result<()> {
    use std::io::{self, BufRead, Write};

    // The catalog is shared with HTTP, but this process owns only its pipes.
    // Never acquire the HTTP service lock, open a socket or read a bearer token.
    let live = Live::new(
        Settings::load()?,
        SocketAddr::from(([127, 0, 0, 1], 0)),
        None,
    )?;
    let mut output = io::stdout().lock();
    for line in io::stdin().lock().split(b'\n') {
        let response = match rpc_request(&line?) {
            Ok(msg) => {
                let Some(id) = msg.get("id") else { continue };
                rpc_response(id, live.current().and_then(|server| server.rpc(&msg)))
            }
            Err(error) => error,
        };
        serde_json::to_writer(&mut output, &response)?;
        output.write_all(b"\n")?;
        output.flush()?;
    }
    Ok(())
}
async fn handler(
    State(live): State<Arc<Live>>,
    h: HeaderMap,
    m: Method,
    uri: Uri,
    bytes: Bytes,
) -> Response {
    if !live.initial.permits(&h) {
        return response(
            StatusCode::FORBIDDEN,
            error("access_denied", "invalid authorization, host or origin"),
        );
    }
    let rpc = uri.path() == "/mcp";
    if rpc
        && h.get("mcp-protocol-version")
            .is_some_and(|v| !matches!(v.to_str(), Ok("2025-03-26" | "2025-06-18" | "2025-11-25")))
    {
        return response(
            StatusCode::BAD_REQUEST,
            error("invalid_version", "Unsupported MCP protocol version"),
        );
    }
    if m == Method::POST
        && !bytes.is_empty()
        && !h
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|s| {
                s.split(';')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .eq_ignore_ascii_case("application/json")
            })
    {
        return response(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            error("content_type", "Send application/json"),
        );
    }
    if rpc && m != Method::POST {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let b: Value = if rpc {
        match rpc_request(&bytes) {
            Ok(msg) if msg.get("id").is_none() => return StatusCode::ACCEPTED.into_response(),
            Ok(msg) => msg,
            Err(error) => return response(StatusCode::BAD_REQUEST, error),
        }
    } else if bytes.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice(&bytes) {
            Ok(v) => v,
            Err(_) => {
                return response(
                    StatusCode::BAD_REQUEST,
                    error("invalid_input", "expected JSON"),
                );
            }
        }
    };
    let id = b["id"].clone();
    let outcome = tokio::task::spawn_blocking(move || {
        let server = live.current()?;
        if rpc {
            server.rpc(&b)
        } else {
            server.route(&m, &uri, b)
        }
    })
    .await;
    match outcome {
        Ok(result) if rpc => Json(rpc_response(&id, result)).into_response(),
        Ok(Ok(value)) => {
            let status = if value["error"]["code"] == "permission_denied" {
                StatusCode::FORBIDDEN
            } else if value["ok"] == false {
                StatusCode::UNPROCESSABLE_ENTITY
            } else if value["data"]["status"] == "running" && value["data"].get("started").is_none()
            {
                StatusCode::ACCEPTED
            } else {
                StatusCode::OK
            };
            response(status, value)
        }
        Ok(Err(err)) => {
            let status = if matches!(
                err.downcast_ref::<ComputeError>(),
                Some(ComputeError::RouteNotFound)
            ) {
                StatusCode::NOT_FOUND
            } else {
                StatusCode::BAD_REQUEST
            };
            let code = err
                .downcast_ref::<ComputeError>()
                .map(ComputeError::code)
                .unwrap_or("request_failed");
            response(
                if code == "permission_denied" {
                    StatusCode::FORBIDDEN
                } else {
                    status
                },
                error(code, err),
            )
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
// The listener keeps its original authentication settings. A new request always
// checks the current app policy before using a cached schema or tool.
struct Live {
    initial: Arc<Server>,
    snapshot: std::sync::Mutex<(Vec<u8>, Arc<Server>)>,
}
fn revision() -> Result<Vec<u8>> {
    Ok(std::fs::read(home()?.join("catalog.revision")).unwrap_or_default())
}
impl Live {
    fn new(settings: Settings, addr: SocketAddr, token: Option<String>) -> Result<Self> {
        let rev = revision()?;
        let initial = Arc::new(Server::new(settings, addr, token)?);
        Ok(Self {
            snapshot: std::sync::Mutex::new((rev, initial.clone())),
            initial,
        })
    }
    fn current(&self) -> Result<Arc<Server>> {
        let mut snapshot = self
            .snapshot
            .lock()
            .map_err(|_| anyhow::anyhow!("Catalog unavailable"))?;
        let mut settings = Settings::load()?;
        settings.configured()?;
        let revision = revision()?;
        if settings.policy_id() != snapshot.1.policy || revision != snapshot.0 {
            settings.origins = self.initial.origins.clone();
            let next = Server::new(settings, self.initial.addr, self.initial.token.clone())?;
            *snapshot = (revision, Arc::new(next));
        }
        Ok(snapshot.1.clone())
    }
}
pub fn serve(addr: Option<SocketAddr>) -> Result<()> {
    let s = Settings::load()?;
    s.configured()?;
    let owner = service::Owner::acquire(&home()?)?;
    let addr = addr.unwrap_or(s.listen.parse()?);
    let token = credential("server-token").context("cannot check server token")?;
    let live = Arc::new(Live::new(s, addr, token)?);
    let auth = if live.initial.token.is_none() {
        "none"
    } else if std::env::var_os("COMPUTE_SERVER_TOKEN").is_some() {
        "environment"
    } else {
        "stored"
    };
    let router = Router::new().fallback(handler).with_state(live);
    tokio::runtime::Runtime::new()?.block_on(async move {
        let listener=tokio::net::TcpListener::bind(addr).await?;
        owner.publish("running",&listener.local_addr()?.to_string(),auth)?;
        eprintln!("Compute listening at http://{addr}");
        let stop = async {
            loop {
                tokio::select! {
                  _=tokio::signal::ctrl_c()=>break,
                  _=tokio::time::sleep(std::time::Duration::from_millis(150))=>if owner.stopping(){break}
                }
            }
        };
        let serve=axum::serve(listener,router).into_future();
        tokio::select!{ result=serve=>result?, _=stop=>{} }
        Ok(())
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn network_requires_a_nonempty_token_before_app_discovery() {
        for token in [None, Some(String::from("   "))] {
            let result = Server::new(Settings::default(), "0.0.0.0:8787".parse().unwrap(), token);
            assert!(
                result
                    .err()
                    .unwrap()
                    .to_string()
                    .contains("COMPUTE_SERVER_TOKEN")
            );
        }
    }
    #[test]
    fn path_filter() {
        let mut v =
            json!({"image":"C:\\private.png","safe":{"__ac_path":"x","x":"keep"},"token":"abc"});
        public(&mut v);
        assert_eq!(v, json!({"image":null,"safe":{"x":"keep"}}))
    }
    #[test]
    fn policy() {
        let s = Server {
            tools: vec![],
            unavailable: Default::default(),
            policy: String::new(),
            apps: Default::default(),
            schemas: Default::default(),
            token: Some("key".into()),
            origins: vec![],
            addr: "127.0.0.1:8787".parse().unwrap(),
        };
        let mut h = HeaderMap::new();
        h.insert("host", "localhost:8787".parse().unwrap());
        assert!(!s.permits(&h));
        h.insert("authorization", "Bearer key".parse().unwrap());
        assert!(s.permits(&h));
        h.insert("origin", "https://example.org".parse().unwrap());
        assert!(!s.permits(&h));
    }
}
