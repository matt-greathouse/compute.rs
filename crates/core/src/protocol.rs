//! Version 2 wire types. The registry drives decoding, discovery and dispatch.
use super::{ComputeError, Result, Value};
use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};

pub const VERSION: u8 = 2;
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Left,
    Middle,
    Right,
}
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Chord {
    Name(String),
    Keys(Vec<String>),
}
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct Target(pub String);
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Bounds {
    Size {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
    Edges {
        left: f64,
        top: f64,
        right: f64,
        bottom: f64,
    },
}
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub id: Option<Value>,
    pub method: String,
    pub params: Option<Value>,
}
macro_rules! params {
    ($name:ident { $($field:ident:$ty:ty),* })=>{
        #[derive(Debug,Serialize,Deserialize,JsonSchema)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            $(#[serde(skip_serializing_if="Option::is_none")] pub $field:Option<$ty>,)*
        }
    }
}
params! { Empty {} }
params! { Session {
    owner: String,
    purpose: String,
    ttl_ms: u64,
    max_runtime_ms: u64,
    token: String,
    limit: u32,
    scope: String,
    wait_ms: u64,
    daemon_session: String
} }
params! { Batch {
    steps: Vec<Step>,
    stop_on_error: bool
} }
params! { Window {
    name: String,
    pid: u32,
    id: String,
    app: String,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    force: bool,
    focus_pid: u32,
    focus_app: String,
    focus: String,
    observe: bool
} }
params! { Desktop {
    pane: String,
    request: bool,
    force: bool,
    focus_pid: u32,
    focus_app: String,
    focus: String,
    observe: bool
} }
params! { Wait {
    poll_ms: u64,
    delay_ms: u64,
    timeout_ms: u64,
    stable_screen_ms: u64,
    frontmost: String
} }
params! { Screen {
    max_nodes: u32,
    max_depth: u32,
    interactive_only: bool,
    path: String,
    region: Bounds,
    max_dimension: u32,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    frontmost_window: bool,
    frontmost_window_only: bool,
    focus_pid: u32,
    focus_app: String,
    focus: String,
    observe: bool
} }
params! { Pointer {
    browser_target: BrowserTarget,
    hover_safe: bool,
    target: Target,
    rect: Bounds,
    rect_click_x_fraction: f64,
    rect_click_y_fraction: f64,
    x: f64,
    y: f64,
    at: Target,
    from: Target,
    to: Target,
    from_x: i32,
    from_y: i32,
    to_x: i32,
    to_y: i32,
    button: Button,
    count: u8,
    click_count: u8,
    motion: String,
    instant: bool,
    steps: u16,
    hold_ms: u64,
    duration_ms: u64,
    park_before_click: bool,
    park_x_fraction: f64,
    park_y_fraction: f64,
    park_duration_ms: u64,
    click_hold_ms: u64,
    pre_click_settle_ms: u64,
    dx: i32,
    dy: i32,
    delta_x: i32,
    delta_y: i32,
    at_offset_x: i32,
    at_offset_y: i32,
    anchor: bool,
    humanize: bool,
    max_gesture_delta: u32,
    max_scroll_gesture_delta: u32,
    center_anchor: bool,
    jitter: f64,
    samples: u16,
    focus_pid: u32,
    focus_app: String,
    focus: String,
    observe: bool
} }
params! { Keyboard {
    humanize: bool,
    jitter: f64,
    browser_target: BrowserTarget,
    keys: Chord,
    text: String,
    paste: bool,
    hold_ms: u64,
    target: Target,
    at: Target,
    focus_pid: u32,
    focus_app: String,
    focus: String,
    observe: bool
} }
params! { Lookup {
    target: Target,
    query: String,
    field: String,
    x: i32,
    y: i32,
    rect: Bounds,
    rect_click_x_fraction: f64,
    rect_click_y_fraction: f64,
    focus_pid: u32,
    focus_app: String,
    focus: String,
    observe: bool
} }
params! { Observe {
    limit: u32,
    event: Value
} }
params! { Image {
    path: String,
    prefix: String,
    chunk_height: u32,
    overlap: u32,
    out_dir: String,
    output_dir: String
} }
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BrowserTarget {
    pub target_id: String,
    pub document: String,
    pub selector: Option<String>,
}
params! { Integration {
    fields: std::collections::BTreeMap<String, String>,
    op: String,
    selector: String,
    app: String,
    action: String,
    query: String,
    url: String,
    target_id: String
} }
params! { Browser {
    fields: std::collections::BTreeMap<String, String>,
    op: String,
    selector: String,
    url: String,
    script: String,
    browser: String,
    profile: String,
    port: u16,
    launch: bool,
    read_only: bool,
    new_window: bool,
    native_window: bool,
    new_instance: bool,
    target_id: String,
    target_url_prefix: String,
    target_title: String,
    target_focused: bool,
    browser_context_id: String,
    focus_pid: u32,
    focus_app: String,
    focus: String,
    observe: bool
} }
params! { Chat {
    messages: Vec<Value>,
    profile: String,
    provider: String,
    model: String,
    temperature: f64,
    timeout_ms: u64,
    tools: Vec<Value>,
    tool_choice: Value,
    parallel_tool_calls: bool,
    max_tokens: u32,
    max_completion_tokens: u32,
    top_p: f64,
    response_format: Value,
    reasoning: Value,
    stop: Value,
    seed: i64
} }
macro_rules! registry {
    ($($variant:ident($args:ty) => $name:literal,)*)=>{
        pub const METHODS:&[&str]=&[$($name,)*];
        #[derive(Debug,Serialize,Deserialize)]
        #[serde(tag="method", content="params")]
        pub enum Command { $(#[serde(rename=$name)] $variant(Box<$args>),)* }
        impl Command {
            pub fn parse(name:&str,params:&Value)->Result<Self>{
                match name{
                    $($name=>Ok(Self::$variant(serde_json::from_value(params.clone()).map_err(|e|ComputeError::InvalidInput(e.to_string()))?)),)*
                    _=>Err(ComputeError::UnknownMethod(name.to_owned()).into())
                }
            }
            pub fn method(&self)->&'static str{
                match self {$(Self::$variant(_)=>$name,)*}
            }
            pub fn schema(name:&str)->Option<schemars::Schema>{
                match name { $($name=>Some(schema_for!($args)),)* _=>None }
            }
            pub fn schemas()->serde_json::Map<String,Value>{
                METHODS.iter().map(|&name|(name.into(),Self::schema(name).unwrap().into())).collect()
            }
        }
    }
}
registry! {
    Ping(Empty) => "ping",
    Capabilities(Empty) => "capabilities",
    Schema(Empty) => "schema",
    DaemonStop(Empty) => "daemon.stop",
    Batch(Batch) => "batch",
    SessionAcquire(Session) => "session.acquire",
    SessionResume(Session) => "session.resume",
    SessionRenew(Session) => "session.renew",
    SessionRelease(Session) => "session.release",
    SessionStatus(Session) => "session.status",
    SessionMetrics(Session) => "session.metrics",
    SessionEvents(Session) => "session.events",
    DesktopStatus(Desktop) => "desktop.status",
    DesktopWake(Desktop) => "desktop.wake",
    DesktopState(Desktop) => "desktop.state",
    DesktopPermissions(Desktop) => "desktop.permissions",
    DesktopOpenPermissions(Desktop) => "desktop.open_permissions",
    AppActive(Window) => "app.active",
    AppLaunch(Window) => "app.launch",
    AppActivate(Window) => "app.activate",
    WindowActive(Window) => "window.active",
    WindowList(Window) => "window.list",
    WindowActivate(Window) => "window.activate",
    WindowClose(Window) => "window.close",
    WindowBounds(Window) => "window.bounds",
    ScreenSnapshot(Screen) => "screen.snapshot",
    ScreenCapture(Screen) => "screen.capture",
    ObserveEvents(Observe) => "observe.events",
    ObserveFrames(Observe) => "observe.frames",
    TargetGet(Lookup) => "target.get",
    TargetFind(Lookup) => "target.find",
    TargetResolve(Lookup) => "target.resolve",
    TargetExplain(Lookup) => "target.explain",
    MouseClick(Pointer) => "mouse.click",
    MouseDown(Pointer) => "mouse.down",
    MouseUp(Pointer) => "mouse.up",
    MouseMove(Pointer) => "mouse.move",
    MouseDrag(Pointer) => "mouse.drag",
    MouseScroll(Pointer) => "mouse.scroll",
    KeyboardPress(Keyboard) => "keyboard.press",
    KeyboardType(Keyboard) => "keyboard.type",
    ClipboardRead(Keyboard) => "clipboard.read",
    ClipboardWrite(Keyboard) => "clipboard.write",
    ClipboardPaste(Keyboard) => "clipboard.paste",
    ImageInfo(Image) => "image.info",
    ImageSplit(Image) => "image.split",
    IntegrationInvoke(Integration) => "integration.invoke",
    BrowserOpen(Browser) => "browser.open",
    BrowserInspect(Browser) => "browser.inspect",
    DesktopWait(Wait) => "desktop.wait",
    ModelChat(Chat) => "model.chat",
}
#[test]
fn registry_is_complete() {
    let all = Command::schemas();
    assert_eq!(all.len(), METHODS.len());
    for &method in METHODS {
        let cmd = Command::parse(method, &serde_json::json!({})).unwrap();
        assert_eq!(cmd.method(), method);
    }
    for p in [
        serde_json::json!({"button":"other"}),
        serde_json::json!({"focus_pid":"1"}),
        serde_json::json!({"holdMs":7}),
    ] {
        assert!(Command::parse("mouse.click", &p).is_err())
    }
}
