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
        let mut schemas = BTreeMap::new();
        for (name, path) in &config.apps {
            let mut job = Job::new(path);
            job.schema = true;
            job.timeout = 15;
            schemas.insert(name.clone(), data(job.run(false)?)?);
        }
        let mut server = Self {
            tools: vec![],
            apps: config.apps,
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
        let mut job = Job::new(self.apps.get(app).context("unknown app")?);
        ensure!(
            self.schemas[app]["commands"].get(command).is_some(),
            "unknown command"
        );
        job.command = Some(command.into());
        job.input = input;
        job.run(background)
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
            json!({"isError":true,"content":[{"type":"text","text":r["error"]["message"]}]}),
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
async fn handler(
    State(server): State<Arc<Server>>,
    h: HeaderMap,
    m: Method,
    uri: Uri,
    bytes: Bytes,
) -> Response {
    if !server.permits(&h) {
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
    let b: Value = if bytes.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice(&bytes) {
            Ok(v) => v,
            Err(_) => {
                return response(
                    StatusCode::BAD_REQUEST,
                    if rpc {
                        json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"parse error"}})
                    } else {
                        error("invalid_input", "expected JSON")
                    },
                );
            }
        }
    };
    if rpc && (!b.is_object() || b["jsonrpc"] != "2.0" || !b["method"].is_string()) {
        return response(
            StatusCode::BAD_REQUEST,
            json!({"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"invalid request"}}),
        );
    }
    if rpc && b.get("id").is_none() {
        return StatusCode::ACCEPTED.into_response();
    }
    let id = b["id"].clone();
    let outcome = tokio::task::spawn_blocking(move || {
        if rpc {
            server.rpc(&b)
        } else {
            server.route(&m, &uri, b)
        }
    })
    .await;
    match outcome {
        Ok(Ok(value)) if rpc => {
            Json(json!({"jsonrpc":"2.0","id":id,"result":value})).into_response()
        }
        Ok(Err(err)) if rpc => {
            let message = err.to_string();
            let code = if matches!(
                err.downcast_ref::<ComputeError>(),
                Some(ComputeError::RpcMethodNotFound)
            ) {
                -32601
            } else {
                -32602
            };
            Json(json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}}))
                .into_response()
        }
        Ok(Ok(value)) => {
            let status = if value["ok"] == false {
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
            response(status, error(code, err))
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
pub fn serve(app: Option<String>, addr: Option<SocketAddr>) -> Result<()> {
    let mut s = Settings::load()?;
    let addr = addr.unwrap_or(s.listen.parse()?);
    if let Some(path) = app {
        s.apps = BTreeMap::from([("app".into(), path)])
    }
    let token = match credential("server-token") {
        Ok(t) => t,
        Err(e) => return Err(e.context("cannot check server token")),
    };
    let server = Arc::new(Server::new(s, addr, token)?);
    let router = Router::new().fallback(handler).with_state(server);
    tokio::runtime::Runtime::new()?.block_on(async move {
        let listener = tokio::net::TcpListener::bind(addr).await?;
        if let Some(path) = std::env::var_os("COMPUTE_READY_FILE") {
            std::fs::File::create_new(path)?;
        }
        eprintln!("Compute listening at http://{addr}");
        axum::serve(listener, router)
            .with_graceful_shutdown(async {
                let _ = tokio::signal::ctrl_c().await;
            })
            .await?;
        Ok(())
    })
}
#[cfg(test)]
mod tests {
    use super::*;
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
