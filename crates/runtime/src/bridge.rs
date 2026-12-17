//! A private, duplex endpoint separate from the public command registry.
//! Only the local CLI can initiate an admin frame. The host wraps the first
//! frame as Hello and all remaining frames are replies on that connection.
use super::*;
use compute_browser_host as host;
use compute_core::browser::{BrowserRequest, Hello, Query, Tab};
use interprocess::local_socket::{
    ListenerOptions,
    tokio::{Stream, prelude::*},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::{Mutex, mpsc as sync},
};
use subtle::ConstantTimeEq;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::mpsc,
    time::timeout,
};
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(4);
type Job = (BrowserRequest, sync::SyncSender<Result<Value>>);
struct Client {
    hello: Hello,
    code: String,
    since: Instant,
    generation: String,
    send: mpsc::Sender<Job>,
}
static LIVE: Mutex<BTreeMap<String, Client>> = Mutex::new(BTreeMap::new());
// Only a local management action can issue a ticket. The extension presents
// it once, on an explicit Connect gesture, never on automatic reconnect.
struct Invitation {
    token: Uuid,
    issued: Instant,
    policy: String,
}
static EDIT: Mutex<BTreeMap<(String, bool), Invitation>> = Mutex::new(BTreeMap::new());
#[derive(Serialize, Deserialize, Default)]
struct Links {
    epoch: String,
    profiles: BTreeMap<String, Link>,
    selected: BTreeMap<String, String>,
}
#[derive(Serialize, Deserialize)]
struct Link {
    browser: String,
    profile: String,
    secret: String,
    isolated: bool,
    limited: bool,
    directory: String,
}
impl Links {
    fn read(root: &Path) -> Result<Self> {
        let p = root.join("browser-links.json");
        if !p.try_exists()? {
            return Ok(Self::default());
        }
        Ok(serde_json::from_slice(&std::fs::read(p)?)?)
    }
    fn save(&mut self, root: &Path) -> Result<()> {
        self.epoch = Uuid::new_v4().to_string();
        atomic(&root.join("browser-links.json"), &serde_json::to_vec(self)?)
    }
    fn selected<'a>(&'a self, b: &str) -> &'a str {
        self.selected
            .get(b)
            .map(String::as_str)
            .unwrap_or("isolated")
    }
    fn find(&self, cfg: &Settings, b: &str, profile: &str) -> Option<(&String, &Link)> {
        self.profiles.iter().find(|(_, l)| {
            l.browser == b
                && l.profile == profile
                && (!l.isolated || (l.limited != cfg.full() && l.directory == cfg.browser_profile))
        })
    }
    fn add(&mut self, cfg: &Settings, browser: &str, profile: &str, hello: &Hello) -> Result<()> {
        ensure!(
            !self.profiles.contains_key(&hello.profile)
                && self.find(cfg, browser, profile).is_none(),
            "This browser is already connected. Disconnect it before replacing it."
        );
        ensure!(
            native::catalog::chromium(browser) == (hello.family == "chromium"),
            "Wrong browser family"
        );
        self.profiles.insert(
            hello.profile.clone(),
            Link {
                browser: browser.to_owned(),
                profile: profile.to_owned(),
                secret: hello.secret.clone(),
                isolated: profile == "isolated",
                limited: !cfg.full(),
                directory: cfg.browser_profile.clone(),
            },
        );
        Ok(())
    }
    fn revoke(&mut self, id: &str) {
        self.profiles.remove(id);
        // Keep the selection so an offline or revoked profile never falls back.
    }
}
fn authenticated(c: &Client, l: &Link) -> bool {
    native::catalog::chromium(&l.browser) == (c.hello.family == "chromium")
        && bool::from(c.hello.secret.as_bytes().ct_eq(l.secret.as_bytes()))
}
fn accept_invitation(root: &Path, hello: &Hello, token: &str) -> Result<()> {
    let mut invitations = EDIT.lock().unwrap();
    let Some((browser, isolated)) = invitations
        .iter()
        .find_map(|(key, ticket)| (ticket.token.to_string() == token).then(|| key.clone()))
    else {
        return Ok(());
    };
    let key = (browser.clone(), isolated);
    let ticket = &invitations[&key];
    let cfg = Settings::at(root)?;
    if ticket.issued.elapsed() >= Duration::from_secs(900)
        || ticket.policy != cfg.policy_id()
        || native::catalog::chromium(&browser) != (hello.family == "chromium")
    {
        return Ok(());
    }
    let mut links = Links::read(root)?;
    if links.profiles.contains_key(&hello.profile) {
        return Ok(());
    }
    let name = if isolated {
        if links.find(&cfg, &browser, "isolated").is_some() {
            return Ok(());
        }
        "isolated".to_owned()
    } else {
        let mut name = "personal".to_owned();
        let mut number = 2;
        while links.find(&cfg, &browser, &name).is_some() {
            name = format!("personal-{number}");
            number += 1;
        }
        name
    };
    links.add(&cfg, &browser, &name, hello)?;
    links.selected.insert(browser, name);
    links.save(root)?;
    invitations.remove(&key);
    Ok(())
}
fn admin(root: &Path, p: &Value) -> Result<Value> {
    let mut invitations = EDIT.lock().unwrap();
    let cfg = Settings::at(root)?;
    let mut links = Links::read(root)?;
    let b = p["browser"].as_str().unwrap_or(&cfg.browser);
    ensure!(
        native::catalog::BROWSERS.contains(&b),
        "unsupported browser"
    );
    let mut live = LIVE.lock().unwrap();
    let name = p["profile"].as_str().unwrap_or("isolated");
    ensure!(valid_name(name), "invalid profile name");
    match field(p, "action")? {
        "invite" => {
            cfg.configured()?;
            ensure!(cfg.enabled(b), "Enable this browser in Apps first.");
            ensure!(
                matches!(name, "personal" | "isolated"),
                "Invalid install destination"
            );
            let token = Uuid::new_v4();
            invitations.insert(
                (b.to_owned(), name == "isolated"),
                Invitation {
                    token,
                    issued: Instant::now(),
                    policy: cfg.policy_id(),
                },
            );
            return Ok(json!({"invitation":token}));
        }
        "pair" => {
            cfg.configured()?;
            let code = field(p, "code")?;
            let (id, c) = live
                .iter()
                .find(|(_, c)| {
                    !c.code.is_empty()
                        && c.code.eq_ignore_ascii_case(code)
                        && c.since.elapsed() < Duration::from_secs(300)
                })
                .context("Code invalid or expired. Reconnect the extension.")?;
            links.add(&cfg, b, name, &c.hello)?;
            let paired_id = id.clone();
            links.save(root)?;
            if let Some(client) = live.get_mut(&paired_id) {
                client.code.clear()
            }
        }
        "unpair" => {
            let id = links
                .find(&cfg, b, name)
                .context("Unknown profile")?
                .0
                .clone();
            links.revoke(&id);
            links.save(root)?;
        }
        "select" => {
            ensure!(
                name == "isolated" || links.find(&cfg, b, name).is_some(),
                "Unknown profile"
            );
            links.selected.insert(b.into(), name.into());
            links.save(root)?;
        }
        "profiles" | "status" => {}
        _ => bail!("Unknown browser management action"),
    }
    let rows: Vec<_> = links
        .profiles
        .iter()
        .filter(|(_, l)| {
            l.browser == b
                && (!l.isolated || (l.limited != cfg.full() && l.directory == cfg.browser_profile))
        })
        .map(|(id, l)| {
            let connected = live.get(id).is_some_and(|c| authenticated(c, l));
            json!({"profile":l.profile,"isolated":l.isolated,"connected":connected})
        })
        .collect();
    Ok(json!({"browser":b,"selected":links.selected(b),"profiles":rows,"access":cfg.access}))
}

#[derive(Clone)]
pub(crate) struct Connection {
    pub browser: String,
    pub profile: String,
    pub isolated: bool,
    pub generation: String,
    epoch: String,
    send: mpsc::Sender<Job>,
}
pub(crate) fn connect(
    root: &Path,
    cfg: &Settings,
    b: &str,
    profile: Option<&str>,
) -> Result<Connection> {
    permit(
        native::catalog::BROWSERS.contains(&b) && cfg.enabled(b),
        "Browser disabled or unsupported.",
    )?;
    let links = Links::read(root)?;
    permit(
        links.epoch == cfg.browser_epoch,
        "Browser permissions changed.",
    )?;
    let name = profile.unwrap_or_else(|| links.selected(b));
    let (id, l) = links.find(cfg, b, name).with_context(|| {
        format!(
            "Install the {b} extension in Settings → Apps, then choose Connect in the extension."
        )
    })?;
    let live = LIVE.lock().unwrap();
    let c = live.get(id).filter(|c| authenticated(c, l)).context(
        "Browser extension disconnected. Open the selected profile and resume compute.rs.",
    )?;
    Ok(Connection {
        browser: b.into(),
        profile: l.profile.clone(),
        isolated: l.isolated,
        generation: c.generation.clone(),
        epoch: links.epoch,
        send: c.send.clone(),
    })
}
impl Connection {
    pub fn query(
        &self,
        op: Query,
        tab: Option<&Tab>,
        selector: Option<String>,
        point: Option<[f64; 2]>,
    ) -> Result<Value> {
        self.query_fields(op, tab, selector, point, None)
    }
    pub fn query_fields(
        &self,
        op: Query,
        tab: Option<&Tab>,
        selector: Option<String>,
        point: Option<[f64; 2]>,
        fields: Option<BTreeMap<String, String>>,
    ) -> Result<Value> {
        let (tx, rx) = sync::sync_channel(1);
        self.send
            .try_send((
                BrowserRequest {
                    version: 1,
                    id: Uuid::new_v4().to_string(),
                    op,
                    tab: tab.map(|t| t.id),
                    expected_url: tab.map(|t| t.url.clone()),
                    selector,
                    fields,
                    point,
                },
                tx,
            ))
            .map_err(|_| anyhow::anyhow!("Browser disconnected or busy"))?;
        rx.recv_timeout(WAIT)
            .context("Browser extension did not reply")?
    }
    pub fn tabs(&self) -> Result<Vec<Tab>> {
        Ok(serde_json::from_value(self.query(
            Query::Tabs,
            None,
            None,
            None,
        )?)?)
    }
    pub fn target(&self, tab: &Tab) -> String {
        format!("{}-{}", self.generation, tab.id)
    }
    pub fn current(&self, cfg: &Settings) -> bool {
        !self.send.is_closed() && cfg.browser_epoch == self.epoch
    }
}

async fn read(s: &mut (impl tokio::io::AsyncRead + Unpin)) -> Result<Value> {
    let mut header = [0u8; 4];
    s.read_exact(&mut header).await?;
    let n = u32::from_ne_bytes(header) as usize;
    ensure!((1..=host::MAX).contains(&n), "bad message size");
    let mut bytes = vec![0; n];
    s.read_exact(&mut bytes).await?;
    Ok(serde_json::from_slice(&bytes)?)
}
async fn write(s: &mut (impl tokio::io::AsyncWrite + Unpin), v: &Value) -> Result<()> {
    let bytes = serde_json::to_vec(v)?;
    ensure!(bytes.len() <= host::MAX, "oversized message");
    timeout(WAIT, async {
        s.write_all(&(bytes.len() as u32).to_ne_bytes()).await?;
        s.write_all(&bytes).await
    })
    .await??;
    Ok(())
}
struct Session(String);
impl Drop for Session {
    fn drop(&mut self) {
        LIVE.lock().unwrap().remove(&self.0);
    }
}
fn status(root: &Path, id: &str) -> Result<Value> {
    let links = Links::read(root)?;
    let cfg = Settings::at(root)?;
    let live = LIVE.lock().unwrap();
    let c = live.get(id).context("Disconnected")?;
    if let Some(l) = links.profiles.get(id) {
        ensure!(authenticated(c, l), "Credential mismatch");
        let active = !l.isolated || (l.limited != cfg.full() && l.directory == cfg.browser_profile);
        return Ok(
            json!({"state":"connected","profile":l.profile,"browser":l.browser,"access":cfg.access,
            "enabled":cfg.enabled(&l.browser)&&active,"sites":cfg.allowed_sites}),
        );
    }
    if c.code.is_empty() {
        return Ok(json!({"state":"revoked"}));
    }
    ensure!(c.since.elapsed() < Duration::from_secs(300), "Code expired");
    Ok(json!({"state":"pending","code":c.code}))
}
async fn serve(mut s: Stream, root: PathBuf) -> Result<()> {
    let first = timeout(WAIT, read(&mut s)).await??;
    if let Some(p) = first.get("local") {
        let r = match admin(&root, p) {
            Ok(v) => ok(v),
            Err(e) => failure(e),
        };
        return write(&mut s, &r).await;
    }
    let mut hello: Hello = serde_json::from_value(first["hello"].clone())?;
    ensure!(
        hello.version == 1
            && matches!(hello.family.as_str(), "chromium" | "firefox")
            && Uuid::parse_str(&hello.profile).is_ok()
            && Uuid::parse_str(&hello.secret).is_ok(),
        "Bad hello"
    );
    if let Some(token) = hello.invitation.take() {
        accept_invitation(&root, &hello, &token)?;
    }
    let id = hello.profile.clone();
    let (send, mut jobs) = mpsc::channel(8);
    {
        let mut live = LIVE.lock().unwrap();
        ensure!(!live.contains_key(&id), "Duplicate profile connection");
        live.insert(
            id.clone(),
            Client {
                hello,
                code: Uuid::new_v4().simple().to_string()[..10].to_owned(),
                since: Instant::now(),
                generation: Uuid::new_v4().simple().to_string(),
                send,
            },
        );
    }
    let _session = Session(id.clone());
    let (mut input, mut output) = tokio::io::split(s);
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let mut previous = Value::Null;
    loop {
        // Keep the same read future alive across timer ticks, even on partial frames.
        let message = read(&mut input);
        tokio::pin!(message);
        let mut flight = None;
        let deadline = tokio::time::sleep(WAIT);
        tokio::pin!(deadline);
        let reply = loop {
            tokio::select! {
                r=&mut message=>break r?,
                _=tick.tick()=>{
                    let state=status(&root,&id)?;
                    if state!=previous{
                        if state["state"]=="revoked" || previous["state"]=="connected" && state["state"]!="connected"{
                            write(&mut output,&json!({"state":"revoked"})).await?;
                            return Ok(())
                        }
                        write(&mut output,&state).await?;
                        previous=state;
                    }
                }
                Some((request,tx))=jobs.recv(),if flight.is_none()=>{
                    let state=status(&root,&id)?;
                    ensure!(state["state"]=="connected" && state["enabled"]==true,"Connection no longer active");
                    if previous!=state{
                        write(&mut output,&state).await?;
                        previous=state;
                    }
                    write(&mut output,&json!(request)).await?;
                    deadline.as_mut().reset(tokio::time::Instant::now()+WAIT);
                    flight=Some((request.id,tx));
                }
                _=&mut deadline,if flight.is_some()=>bail!("Extension timed out"),
            }
        };
        if reply["disconnect"] == true {
            let _guard = EDIT.lock().unwrap();
            let mut links = Links::read(&root)?;
            if let Some(l) = links.profiles.get(&id)
                && authenticated(&LIVE.lock().unwrap()[&id], l)
            {
                links.revoke(&id);
                links.save(&root)?;
            }
            return Ok(());
        }
        let (expected, tx) = flight.context("Unsolicited extension response")?;
        ensure!(
            reply["id"] == expected && reply["version"] == 1,
            "Invalid reply"
        );
        let result = if reply["ok"] == true {
            Ok(reply["value"].clone())
        } else {
            Err(anyhow::anyhow!(
                "Page unavailable or inspection denied by the browser"
            ))
        };
        let _ = tx.send(result);
    }
}
pub fn listen(root: &Path, short: Option<&Path>) -> Result<()> {
    #[cfg(windows)]
    let token = {
        let _ = short;
        Uuid::new_v4().to_string()
    };
    #[cfg(unix)]
    let token = {
        let path = short.unwrap_or(root).join("web.sock");
        if path.try_exists()? {
            std::fs::remove_file(&path)?
        }
        path.to_str().context("Invalid socket path")?.to_owned()
    };
    atomic(&root.join("browser.endpoint"), token.as_bytes())?;
    let listener = ListenerOptions::new()
        .name(host::endpoint(root)?)
        .create_tokio()?;
    let root = root.to_owned();
    tokio::spawn(async move {
        let cap = std::sync::Arc::new(tokio::sync::Semaphore::new(64));
        while let Ok(stream) = listener.accept().await {
            let Ok(permit) = cap.clone().try_acquire_owned() else {
                continue;
            };
            let root = root.clone();
            tokio::spawn(async move {
                let _permit = permit;
                let _ = serve(stream, root).await;
            });
        }
    });
    Ok(())
}

pub fn manage(root: &Path, params: Value) -> Result<Value> {
    use interprocess::local_socket::{Stream, prelude::*};
    let mut stream = Stream::connect(host::endpoint(root)?)?;
    host::write_frame(&mut stream, &serde_json::to_vec(&json!({"local":params}))?)?;
    data(serde_json::from_slice(&host::read_frame(&mut stream)?)?)
}
