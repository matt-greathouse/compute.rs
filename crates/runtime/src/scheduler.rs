//! One native thread owns clipboard/input state. Control and inference have independent queues.
use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, SyncSender},
};
use tokio::sync::oneshot;

struct Work {
    request: Request,
    queued: Instant,
    result: oneshot::Sender<Value>,
}
#[derive(Clone)]
pub(super) struct Scheduler {
    desktop: SyncSender<Work>,
    control: SyncSender<Work>,
    model: SyncSender<Work>,
    stopping: Arc<AtomicBool>,
    started: Instant,
}
impl Scheduler {
    pub fn new(root: &Path) -> Result<Self> {
        let stopping = Arc::new(AtomicBool::new(false));
        let queue = |name: &str, size: usize| -> Result<SyncSender<Work>> {
            let (tx, rx) = mpsc::sync_channel::<Work>(size);
            let mut engine = Engine::new(root.to_owned())?;
            let stop = stopping.clone();
            std::thread::Builder::new()
                .name(name.into())
                .spawn(move || {
                    for work in rx {
                        if work.result.is_closed() || stop.load(Ordering::Acquire) {
                            continue;
                        }
                        let result = if work.queued.elapsed() > Duration::from_secs(60) {
                            error("timeout", "queue deadline expired")
                        } else {
                            engine.handle(&work.request)
                        };
                        let _ = work.result.send(result);
                    }
                })?;
            Ok(tx)
        };
        Ok(Self {
            desktop: queue("desktop", 16)?,
            control: queue("control", 16)?,
            model: queue("inference", 8)?,
            stopping,
            started: Instant::now(),
        })
    }
    pub fn stop(&self) {
        self.stopping.store(true, Ordering::Release)
    }
    fn single(&self, request: Request) -> Value {
        let tx = match request.method.as_str() {
            "ping" | "daemon.stop" => &self.control,
            name if name.starts_with("session.") => &self.control,
            "model.chat" => &self.model,
            _ => &self.desktop,
        };
        let (result, rx) = oneshot::channel();
        if tx
            .try_send(Work {
                request,
                queued: Instant::now(),
                result,
            })
            .is_err()
        {
            return error("queue_full", "executor unavailable or busy");
        }
        rx.blocking_recv()
            .unwrap_or_else(|_| error("unavailable", "executor stopped"))
    }
    pub fn dispatch(&self, req: Request) -> Value {
        if req.method == "batch"
            && req.version == protocol::VERSION
            && valid_name(&req.session)
            && req.params.is_object()
        {
            if let Err(e) = protocol::Command::parse("batch", &req.params) {
                return failure(e);
            }
            return match batch(&req, self.started, |step| self.single(step)) {
                Ok(data) => ok(data),
                Err(e) => error("invalid_input", e),
            };
        }
        self.single(req)
    }
}

#[test]
fn rejects_cancelled_or_expired_actions_before_dispatch() {
    let root = tempfile::tempdir().unwrap();
    let q = Scheduler::new(root.path()).unwrap();
    let mut req = Request::new("test", "desktop.wait", json!({"delay_ms":1}), None);
    req.deadline_ms = Some(now() - 10);
    assert_eq!(q.dispatch(req.clone())["error"]["code"], "timeout");
    let id = uuid::Uuid::new_v4();
    let op = root.path().join("operations").join(id.to_string());
    std::fs::create_dir_all(&op).unwrap();
    std::fs::write(op.join("cancel"), "").unwrap();
    req.operation_id = Some(id);
    req.deadline_ms = None;
    assert_eq!(q.dispatch(req)["error"]["code"], "operation_cancelled");
    q.stop();
}
