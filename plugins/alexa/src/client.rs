//! Explicit per-operation client. No ambient scope, global registry or auth copy.
use http::Request;
use http_body_util::Full;
use moli_net::{
    Body,
    owned_http::{self, Control, Error, Permission, Reply},
};
use moli_runtime::orders::REPLY_MARGIN;
use moli_runtime::{BoxFuture, CommandRequest, DriverShutdown, SendPermit};
use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

pub(crate) trait Backend: Send + Sync {
    fn request<'a>(
        &'a self,
        host: &'a str,
        request: Request<Full<Body>>,
        control: Arc<Control>,
        limit: Duration,
        max: usize,
    ) -> BoxFuture<'a, Result<Reply, Error>>;
}
pub(crate) struct Web;
impl Backend for Web {
    fn request<'a>(
        &'a self,
        host: &'a str,
        request: Request<Full<Body>>,
        control: Arc<Control>,
        limit: Duration,
        max: usize,
    ) -> BoxFuture<'a, Result<Reply, Error>> {
        Box::pin(owned_http::request(
            host, 443, true, request, control, limit, max,
        ))
    }
}
pub(crate) struct Epoch {
    pub id: u64,
    live: AtomicBool,
    shutdown: DriverShutdown,
}
impl Epoch {
    pub fn new(id: u64, shutdown: DriverShutdown) -> Arc<Self> {
        Arc::new(Self {
            id,
            live: AtomicBool::new(true),
            shutdown,
        })
    }
    pub fn close(&self) {
        self.live.store(false, Ordering::Release);
    }
    pub fn live(&self) -> bool {
        !self.shutdown.requested() && self.live.load(Ordering::Acquire)
    }
}
/// The request stays with its owner; this lease carries its exact live permit.
pub(crate) struct Operation {
    pub epoch: Arc<Epoch>,
    permit: Option<SendPermit>,
    stopped: AtomicBool,
    accepted: AtomicBool,
    current: Mutex<Option<(bool, Arc<Control>)>>,
}
impl Operation {
    pub fn command(request: &CommandRequest, epoch: Arc<Epoch>) -> Arc<Self> {
        let by = request
            .deadline
            .checked_sub(REPLY_MARGIN)
            .unwrap_or(request.deadline);
        Arc::new(Self {
            epoch,
            permit: Some(request.send_permit(by)),
            stopped: AtomicBool::new(false),
            accepted: AtomicBool::new(false),
            current: Mutex::new(None),
        })
    }
    pub fn technical(epoch: Arc<Epoch>) -> Arc<Self> {
        Arc::new(Self {
            epoch,
            permit: None,
            stopped: AtomicBool::new(false),
            accepted: AtomicBool::new(false),
            current: Mutex::new(None),
        })
    }
    fn alive(&self) -> bool {
        self.epoch.live() && !self.stopped.load(Ordering::Acquire)
    }
    pub fn wanted(&self) -> bool {
        self.alive() && self.permit.as_ref().is_none_or(SendPermit::wanted)
    }
    pub fn emitted(&self) -> bool {
        self.permit.as_ref().is_some_and(SendPermit::emitted)
    }
    pub fn publish_accepted(&self) {
        self.accepted.store(true, Ordering::Release);
    }
    pub fn accepted(&self) -> bool {
        self.accepted.load(Ordering::Acquire)
    }
    pub fn transport_terminal(&self) -> bool {
        let current = self
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        current.is_some_and(|(_, c)| c.snapshot().terminal)
    }
    pub fn reply_by(&self) -> Option<Instant> {
        self.permit.as_ref().map(SendPermit::deadline)
    }
    pub fn full(&self) -> bool {
        let current = self
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        current.is_some_and(|(business, c)| business && c.snapshot().frame_full)
    }
    pub fn status(&self) -> Option<http::StatusCode> {
        let current = self
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        current.and_then(|(_, c)| c.snapshot().response_status)
    }
    pub fn retire(&self) {
        self.stopped.store(true, Ordering::Release);
        let current = self
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some((_, control)) = current {
            control.retire();
        }
    }
    pub fn after_join(&self) {
        let current = self
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some((_, control)) = current {
            control.after_join();
        }
    }
}
#[derive(Clone)]
pub(crate) struct Client {
    backend: Arc<dyn Backend>,
    pub operation: Arc<Operation>,
    business: bool,
}
impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AlexaOwnedClient").finish_non_exhaustive()
    }
}
impl Client {
    pub fn new(backend: Arc<dyn Backend>, operation: Arc<Operation>) -> Self {
        Self {
            backend,
            operation,
            business: true,
        }
    }
    /// Validation/read/auth setup cannot mark a later physical preview Full.
    pub fn preparation(&self) -> Self {
        Self {
            business: false,
            ..self.clone()
        }
    }
    pub async fn web(
        &self,
        host: &str,
        request: Request<Full<Body>>,
        limit: Duration,
        max: usize,
    ) -> anyhow::Result<(http::StatusCode, Body)> {
        let (status, _, body) = self.web_headers(host, request, limit, max).await?;
        Ok((status, body))
    }
    pub async fn web_headers(
        &self,
        host: &str,
        request: Request<Full<Body>>,
        limit: Duration,
        max: usize,
    ) -> anyhow::Result<(http::StatusCode, http::HeaderMap, Body)> {
        let op = Arc::clone(&self.operation);
        let wanted = Arc::downgrade(&op);
        let native = Arc::downgrade(&op);
        let alive = Arc::downgrade(&op);
        let business = self.business;
        let permission = Permission {
            wanted: Arc::new(move || wanted.upgrade().is_some_and(|op| op.wanted())),
            begin_send: Arc::new(move || {
                native.upgrade().is_some_and(|op| {
                    op.alive()
                        && if business {
                            op.permit.as_ref().is_none_or(SendPermit::begin_send)
                        } else {
                            op.permit.as_ref().is_none_or(SendPermit::wanted)
                        }
                })
            }),
            continuing: Arc::new(move || alive.upgrade().is_some_and(|op| op.alive())),
        };
        let by = op.reply_by().unwrap_or_else(|| Instant::now() + limit);
        let control = Control::new(by, permission);
        *op.current.lock().unwrap_or_else(PoisonError::into_inner) =
            Some((business, Arc::clone(&control)));
        // Caller departure after Full does not cancel acquisition, but the original
        // R still bounds this command's exchange; technical limits stay unchanged.
        let bounded = op.reply_by().map_or(limit, |r| {
            limit.min(r.saturating_duration_since(Instant::now()))
        });
        let reply = self
            .backend
            .request(host, request, control, bounded, max)
            .await?;
        Ok((reply.status, reply.headers, reply.body))
    }
}
