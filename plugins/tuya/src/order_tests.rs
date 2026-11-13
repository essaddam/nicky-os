//! Real legacy driver/Links and synthetic native TCP peers. No LAN or vault.
use super::*;
use moli_core::{Event, InstanceId, Origin, PointId, Value};
use moli_runtime::{CommandError, CommandPermit, CommandRequest, Hub, HubOptions, spawn_driver};
use protocol::{Codec, Version, cmd};
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering},
};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream, tcp::OwnedWriteHalf};
use tokio::sync::{Notify, Semaphore, oneshot};
use tokio::task::{JoinError, JoinHandle, JoinSet};
use tokio::time::{sleep, timeout};

const KEY: [u8; 16] = *b"0123456789abcdef";
const WAIT: Duration = Duration::from_secs(3);
const BUDGET: Duration = Duration::from_secs(4);

#[derive(Clone, Debug)]
struct Fault(String);
type FixtureResult<T> = Result<T, Fault>;

fn fault(label: &str, error: impl std::fmt::Display) -> Fault {
    Fault(format!("{label}: {error}"))
}
// Poison is reported by cleanup; recovering here keeps its owners collectable.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
async fn barrier(semaphore: &Semaphore, label: &str) -> FixtureResult<()> {
    let permit = timeout(WAIT, semaphore.acquire())
        .await
        .map_err(|e| fault(label, e))?
        .map_err(|e| fault(label, e))?;
    permit.forget();
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    Driver,
    Links,
    Io,
    Server,
    Call,
    Probe,
    Peer,
    Writer,
}
enum Handle {
    Unit(JoinHandle<()>),
    Checked(JoinHandle<FixtureResult<()>>),
    Io {
        future: Pin<Box<dyn Future<Output = Result<FixtureResult<()>, JoinError>> + Send>>,
        abort: tokio::task::AbortHandle,
    },
    // Taken only after the legacy owner has called abort_all. Store each
    // JoinError while draining, even if a watchdog interrupts join_next.
    Links {
        set: JoinSet<()>,
        errors: Vec<JoinError>,
    },
}
impl Handle {
    fn abort(&mut self) {
        match self {
            Self::Unit(h) => h.abort(),
            Self::Checked(h) => h.abort(),
            Self::Links { set, .. } => set.abort_all(),
            Self::Io { abort, .. } => abort.abort(),
        }
    }
    async fn join(&mut self) -> Result<FixtureResult<()>, JoinError> {
        match self {
            Self::Unit(h) => h.await.map(|()| Ok(())),
            Self::Checked(h) => h.await,
            Self::Io { future, .. } => future.as_mut().await,
            Self::Links { set, errors } => {
                while let Some(result) = set.join_next().await {
                    match result {
                        Ok(()) => eprintln!("FIXTURE-LINK-COLLECT complete"),
                        Err(error) if error.is_cancelled() => eprintln!(
                            "FIXTURE-LINK-COLLECT cancellation expected after legacy abort_all: {error}"
                        ),
                        Err(error) => errors.push(error),
                    }
                }
                for error in errors.iter() {
                    eprintln!("FIXTURE-LINK-COLLECT unexpected JoinError: {error}");
                }
                if errors.is_empty() {
                    Ok(Ok(()))
                } else {
                    Err(errors.remove(0))
                }
            }
        }
    }
}
struct Task {
    role: Role,
    label: String,
    handle: Handle,
    cancelled: bool,
}
#[derive(Debug)]
enum End {
    Complete,
    CancelledExpected,
    FixtureError(String),
    JoinError(String),
    Unconfirmed,
}
#[derive(Debug)]
struct Receipt {
    id: u64,
    label: String,
    role: Role,
    end: End,
    watchdog: bool,
}
#[derive(Default)]
pub(super) struct Tasks {
    next: AtomicU64,
    pending: Mutex<BTreeMap<u64, Task>>,
    receipts: Mutex<Vec<Receipt>>,
}
impl Drop for Tasks {
    fn drop(&mut self) {
        // Forced unwind only. Normal paths drain this map and inspect receipts.
        for task in lock(&self.pending).values_mut() {
            task.handle.abort();
        }
    }
}
impl Tasks {
    fn own(&self, role: Role, label: impl Into<String>, handle: Handle) -> u64 {
        let id = self.next.fetch_add(1, Ordering::AcqRel);
        lock(&self.pending).insert(
            id,
            Task {
                role,
                label: label.into(),
                handle,
                cancelled: false,
            },
        );
        id
    }
    fn spawn(
        &self,
        role: Role,
        label: impl Into<String>,
        future: impl Future<Output = FixtureResult<()>> + Send + 'static,
    ) -> u64 {
        self.own(role, label, Handle::Checked(tokio::spawn(future)))
    }
    fn value<T: Send + 'static>(
        self: &Arc<Self>,
        role: Role,
        label: impl Into<String>,
        future: impl Future<Output = FixtureResult<T>> + Send + 'static,
    ) -> OwnedValue<T> {
        let (send, receive) = oneshot::channel();
        let id = self.spawn(role, label, async move {
            let result = future.await;
            let terminal = result.as_ref().map(|_| ()).map_err(Clone::clone);
            let _ = send.send(result);
            terminal
        });
        OwnedValue {
            id,
            receive,
            tasks: Arc::clone(self),
        }
    }
    fn cancel(&self, id: u64) {
        if let Some(task) = lock(&self.pending).get_mut(&id) {
            task.cancelled = true;
            task.handle.abort();
        }
    }
    fn abort_all(&self) {
        for task in lock(&self.pending).values_mut() {
            task.cancelled = true;
            task.handle.abort();
        }
    }
    async fn collect(&self, id: u64) -> FixtureResult<()> {
        self.collect_before(id, tokio::time::Instant::now() + WAIT)
            .await
    }
    async fn collect_before(&self, id: u64, deadline: tokio::time::Instant) -> FixtureResult<()> {
        let Some(mut task) = lock(&self.pending).remove(&id) else {
            return Err(fault("collect", format!("no owned handle for task {id}")));
        };
        // Both watchdogs borrow the same handle. Elapsed never discards it.
        let first = tokio::time::timeout_at(deadline, task.handle.join()).await;
        let watchdog = first.is_err();
        let joined = if let Ok(joined) = first {
            Some(joined)
        } else {
            task.cancelled = true;
            task.handle.abort();
            tokio::time::timeout_at(deadline + WAIT, task.handle.join())
                .await
                .ok()
        };
        let unconfirmed = joined.is_none();
        let end = match joined {
            Some(Ok(Ok(()))) => End::Complete,
            Some(Ok(Err(error))) => End::FixtureError(error.0),
            Some(Err(error)) if error.is_cancelled() && task.cancelled => End::CancelledExpected,
            Some(Err(error)) => End::JoinError(error.to_string()),
            None => End::Unconfirmed,
        };
        let valid = !watchdog && matches!(&end, End::Complete | End::CancelledExpected);
        let detail = format!(
            "{} {:?}: {end:?}, watchdog={watchdog}",
            task.label, task.role
        );
        lock(&self.receipts).push(Receipt {
            id,
            label: task.label.clone(),
            role: task.role,
            end,
            watchdog,
        });
        if unconfirmed {
            lock(&self.pending).insert(id, task);
        }
        if valid { Ok(()) } else { Err(Fault(detail)) }
    }
    async fn clean(&self) -> FixtureResult<()> {
        // Parents stop before children are collected. Four bounded sweeps also
        // cover a child registered just before its parent's cancellation.
        let mut errors = Vec::new();
        // One shared normal/reap deadline; not six fresh seconds per task.
        let deadline = tokio::time::Instant::now() + WAIT;
        for _ in 0..4 {
            let mut ids: Vec<_> = lock(&self.pending)
                .iter()
                .map(|(&id, t)| (t.role, id))
                .collect();
            if ids.is_empty() {
                break;
            }
            ids.sort_unstable();
            for (role, id) in ids {
                if matches!(role, Role::Call | Role::Probe | Role::Peer | Role::Writer) {
                    self.cancel(id);
                }
                if let Err(error) = self.collect_before(id, deadline).await {
                    errors.push(error.0);
                }
            }
        }
        let receipts = lock(&self.receipts);
        for receipt in receipts.iter() {
            eprintln!(
                "FIXTURE-COLLECT #{} {} {:?}: {:?}; watchdog={}",
                receipt.id, receipt.label, receipt.role, receipt.end, receipt.watchdog
            );
            match &receipt.end {
                End::FixtureError(error) | End::JoinError(error) => {
                    errors.push(format!("{}: {error}", receipt.label));
                }
                End::Unconfirmed => {
                    errors.push(format!("{}: collection unconfirmed", receipt.label));
                }
                End::Complete | End::CancelledExpected => {}
            }
            if receipt.watchdog {
                errors.push(format!("{}: collection watchdog expired", receipt.label));
            }
        }
        if !lock(&self.pending).is_empty() {
            errors.push("task handles still owned: fixture invalid".into());
        }
        if self.pending.is_poisoned() || self.receipts.is_poisoned() {
            errors.push("task registry mutex poisoned".into());
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(Fault(errors.join("; ")))
        }
    }
}
struct OwnedValue<T> {
    id: u64,
    receive: oneshot::Receiver<FixtureResult<T>>,
    tasks: Arc<Tasks>,
}
impl<T> OwnedValue<T> {
    async fn reply(&mut self) -> FixtureResult<T> {
        timeout(Duration::from_secs(14), &mut self.receive)
            .await
            .map_err(|e| fault("reply watchdog", e))?
            .map_err(|e| fault("reply channel", e))?
    }
    async fn within(&mut self, duration: Duration) -> FixtureResult<Option<T>> {
        match timeout(duration, &mut self.receive).await {
            Err(_) => Ok(None), // bounded observation of absence, not a lost task
            Ok(result) => result
                .map_err(|e| fault("observation channel", e))?
                .map(Some),
        }
    }
    async fn abandon(self) -> FixtureResult<()> {
        self.tasks.cancel(self.id);
        self.tasks.collect(self.id).await
    }
}

#[derive(Debug)]
pub(super) struct Gate {
    entered: Semaphore,
    release: Semaphore,
    failed: AtomicBool,
}
impl Gate {
    fn new(held: bool) -> Self {
        Self {
            entered: Semaphore::new(0),
            release: Semaphore::new(if held { 0 } else { 4096 }),
            failed: AtomicBool::new(false),
        }
    }
    pub async fn pass(&self) {
        self.entered.add_permits(1);
        match self.release.acquire().await {
            Ok(permit) => permit.forget(),
            Err(_) => self.failed.store(true, Ordering::Release),
        }
    }
    async fn seen(&self) -> FixtureResult<()> {
        barrier(&self.entered, "gate entered").await
    }
    fn free(&self) {
        self.release.add_permits(4096);
    }
}

#[derive(Debug)]
struct Hold {
    held: AtomicBool,
    waker: Mutex<Option<Waker>>,
    entered: Semaphore,
}
impl Hold {
    fn new(held: bool) -> Self {
        Self {
            held: AtomicBool::new(held),
            waker: Mutex::new(None),
            entered: Semaphore::new(0),
        }
    }
    fn pending(&self, cx: &Context<'_>) -> bool {
        if !self.held.load(Ordering::Acquire) {
            return false;
        }
        *lock(&self.waker) = Some(cx.waker().clone());
        if !self.held.load(Ordering::Acquire) {
            cx.waker().wake_by_ref();
        }
        true
    }
    fn free(&self) {
        self.held.store(false, Ordering::Release);
        if let Some(waker) = lock(&self.waker).take() {
            waker.wake();
        }
    }
    async fn seen(&self) -> FixtureResult<()> {
        barrier(&self.entered, "writer entered").await
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Held {
    None,
    Before,
    Partial,
    Reply,
    Result,
    File,
    MissingFile,
    MissingKey,
    Connect,
    Handshake,
    Probe,
    CReady,
}
#[derive(Clone, Copy)]
enum Ack {
    Ok,
    Refused,
    ForeignThenRefused,
    NoRetcode,
    Contradictory,
    NonObject,
    Explicit {
        code: u32,
        success: bool,
        error: Option<i64>,
    },
    Lost,
}
#[derive(Clone, Debug)]
struct Seen {
    connection: u64,
    kind: u32,
    sequence: u32,
    value: Json,
    received: Instant,
}
enum Inject {
    State(i64, usize),
    OldAck(u32, u32),
}
struct Output {
    bytes: Vec<u8>,
    gate: OutputGate,
}
enum OutputGate {
    None,
    Ack,
    Handshake,
    Query,
}

pub(super) struct Node {
    tasks: Arc<Tasks>,
    endpoints: Mutex<Option<Arc<crate::orders::Endpoints>>>,
    pub ready_count: AtomicU64,
    pub at: SocketAddr,
    version: Version,
    pub connect: Gate,
    before: Hold,
    partial: Hold,
    partial_once: AtomicBool,
    partial_error: AtomicBool,
    ack_gate: Gate,
    pub result: Gate,
    pub c_ready: Gate,
    handshake: Gate,
    query: Gate,
    pub probe_connected: Semaphore,
    pub link_opened: Semaphore,
    local: Mutex<Option<[u8; 16]>>,
    controls: Mutex<Vec<Seen>>,
    frames: Mutex<Vec<(u64, u32, u32)>>,
    peers: Mutex<BTreeMap<u64, mpsc::Sender<Inject>>>,
    ack_mode: Mutex<Ack>,
    controls_seen: Semaphore,
    bytes: AtomicUsize,
    full: AtomicUsize,
    attempts: AtomicUsize,
    decoded_count: AtomicUsize,
    decoded_bytes: AtomicUsize,
    accepted: AtomicUsize,
    active: AtomicUsize,
    peak: AtomicUsize,
    client_active: AtomicUsize,
    client_peak: AtomicUsize,
    client_sequence: AtomicU64,
    closed_clients: Mutex<BTreeSet<u64>>,
    global_sequence: AtomicU32,
    force_sequence: AtomicU32,
    next_writer: AtomicU64,
    last_power: AtomicU64,
}
impl Node {
    fn new(tasks: Arc<Tasks>, at: SocketAddr, version: Version, held: Held) -> Arc<Self> {
        Arc::new(Self {
            tasks,
            endpoints: Mutex::new(None),
            ready_count: AtomicU64::new(0),
            at,
            version,
            connect: Gate::new(held == Held::Connect),
            before: Hold::new(held == Held::Before),
            partial: Hold::new(held == Held::Partial),
            partial_once: AtomicBool::new(held == Held::Partial),
            partial_error: AtomicBool::new(held == Held::Partial),
            ack_gate: Gate::new(held == Held::Reply),
            result: Gate::new(held == Held::Result),
            c_ready: Gate::new(held == Held::CReady),
            handshake: Gate::new(held == Held::Handshake),
            query: Gate::new(held == Held::Probe),
            probe_connected: Semaphore::new(0),
            link_opened: Semaphore::new(0),
            local: Mutex::new(None),
            controls: Mutex::new(Vec::new()),
            frames: Mutex::new(Vec::new()),
            peers: Mutex::new(BTreeMap::new()),
            ack_mode: Mutex::new(Ack::Ok),
            controls_seen: Semaphore::new(0),
            bytes: AtomicUsize::new(0),
            full: AtomicUsize::new(0),
            attempts: AtomicUsize::new(0),
            decoded_count: AtomicUsize::new(0),
            decoded_bytes: AtomicUsize::new(0),
            accepted: AtomicUsize::new(0),
            active: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
            client_active: AtomicUsize::new(0),
            client_peak: AtomicUsize::new(0),
            client_sequence: AtomicU64::new(0),
            closed_clients: Mutex::new(BTreeSet::new()),
            global_sequence: AtomicU32::new(900),
            force_sequence: AtomicU32::new(0),
            next_writer: AtomicU64::new(1),
            last_power: AtomicU64::new(0),
        })
    }

    pub fn endpoints(&self) -> Arc<crate::orders::Endpoints> {
        lock(&self.endpoints)
            .as_ref()
            .expect("root endpoint owner before any dial")
            .clone()
    }
    pub fn take_sequence(&self) -> Option<u32> {
        let sequence = self.force_sequence.swap(0, Ordering::AcqRel);
        (sequence != 0).then_some(sequence)
    }
    pub fn ready(&self) {
        self.ready_count.fetch_add(1, Ordering::AcqRel);
    }
    async fn resumed(&self, previous: u64) -> FixtureResult<()> {
        wait("new read epoch ready", || {
            self.ready_count.load(Ordering::Acquire) > previous
        })
        .await
    }
    pub fn socket(self: &Arc<Self>) -> SocketLife {
        let active = self.client_active.fetch_add(1, Ordering::AcqRel) + 1;
        self.client_peak.fetch_max(active, Ordering::AcqRel);
        SocketLife {
            node: Arc::clone(self),
            id: self.client_sequence.fetch_add(1, Ordering::AcqRel) + 1,
        }
    }
    pub fn handshake_local(&self, local: [u8; 16]) {
        *lock(&self.local) = Some(local);
    }
    pub fn decoded(&self, bytes: usize) {
        self.decoded_count.fetch_add(1, Ordering::AcqRel);
        self.decoded_bytes.fetch_add(bytes, Ordering::AcqRel);
    }
    fn controls(&self) -> Vec<Seen> {
        lock(&self.controls).clone()
    }
    fn free(&self) {
        self.connect.free();
        self.before.free();
        self.partial.free();
        self.ack_gate.free();
        self.result.free();
        self.c_ready.free();
        self.handshake.free();
        self.query.free();
    }
    async fn inject(&self, input: Inject) -> FixtureResult<()> {
        let sender = lock(&self.peers)
            .last_key_value()
            .map(|(_, s)| s.clone())
            .ok_or_else(|| fault("inject", "no owned connection"))?;
        timeout(WAIT, sender.send(input))
            .await
            .map_err(|e| fault("inject watchdog", e))?
            .map_err(|e| fault("inject channel", e))
    }
    async fn inject_to(&self, connection: u64, input: Inject) -> FixtureResult<bool> {
        let sender = lock(&self.peers).get(&connection).cloned();
        if let Some(sender) = sender {
            Ok(timeout(WAIT, sender.send(input))
                .await
                .map_err(|e| fault("old-epoch injection watchdog", e))?
                .is_ok())
        } else {
            Ok(false)
        }
    }
    fn sequence(&self, requested: u32) -> u32 {
        if self.version == Version::V35 {
            self.global_sequence.fetch_add(1, Ordering::AcqRel)
        } else {
            requested
        }
    }
}
pub(super) struct SocketLife {
    node: Arc<Node>,
    id: u64,
}
impl Drop for SocketLife {
    fn drop(&mut self) {
        lock(&self.node.closed_clients).insert(self.id);
        self.node.client_active.fetch_sub(1, Ordering::AcqRel);
    }
}

pub(super) struct Writer {
    inner: OwnedWriteHalf,
    node: Arc<Node>,
    remaining: usize,
    control: bool,
    partial_mode: bool,
    partial_announced: bool,
    written: usize,
    _generation: u64,
}
impl Writer {
    pub fn new(inner: OwnedWriteHalf, node: Arc<Node>) -> Self {
        let generation = node.next_writer.fetch_add(1, Ordering::AcqRel);
        Self {
            inner,
            node,
            remaining: 0,
            control: false,
            partial_mode: false,
            partial_announced: false,
            written: 0,
            _generation: generation,
        }
    }
}
impl AsyncWrite for Writer {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<io::Result<usize>> {
        if self.remaining == 0 {
            let prefix = data
                .get(..4)
                .and_then(|x| <[u8; 4]>::try_from(x).ok())
                .map(u32::from_be_bytes);
            let offset = if prefix == Some(0x6699) { 10 } else { 8 };
            let kind = data
                .get(offset..offset + 4)
                .and_then(|x| <[u8; 4]>::try_from(x).ok())
                .map_or(0, u32::from_be_bytes);
            self.control = matches!(kind, cmd::CONTROL | cmd::CONTROL_NEW);
            self.remaining = data.len();
            self.written = 0;
            self.partial_announced = false;
            self.partial_mode =
                self.control && self.node.partial_once.swap(false, Ordering::AcqRel);
            if self.control {
                self.node.attempts.fetch_add(1, Ordering::AcqRel);
                self.node.before.entered.add_permits(1);
            }
        }
        if self.control && self.written == 0 && self.node.before.pending(cx) {
            return Poll::Pending;
        }
        if self.partial_mode && self.written > 0 {
            if !self.partial_announced {
                self.node.partial.entered.add_permits(1);
                self.partial_announced = true;
            }
            if self.node.partial.pending(cx) {
                return Poll::Pending;
            }
            if self.node.partial_error.load(Ordering::Acquire) {
                self.remaining = 0;
                return Poll::Ready(Err(io::ErrorKind::BrokenPipe.into()));
            }
        }
        let limit = if self.partial_mode && self.written == 0 {
            data.len().min(8)
        } else {
            data.len()
        };
        match Pin::new(&mut self.inner).poll_write(cx, &data[..limit]) {
            Poll::Ready(Ok(n)) => {
                self.remaining -= n;
                self.written += n;
                if self.control {
                    self.node.bytes.fetch_add(n, Ordering::AcqRel);
                    if self.remaining == 0 {
                        self.node.full.fetch_add(1, Ordering::AcqRel);
                    }
                }
                Poll::Ready(Ok(n))
            }
            other => other,
        }
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

struct PeerLife {
    node: Arc<Node>,
    id: u64,
}
impl Drop for PeerLife {
    fn drop(&mut self) {
        lock(&self.node.peers).remove(&self.id);
        self.node.active.fetch_sub(1, Ordering::AcqRel);
    }
}
fn state(node: &Node, value: i64, padding: usize) -> FixtureResult<Json> {
    let power = u64::try_from(value).map_err(|e| fault("synthetic power", e))?;
    node.last_power.store(power, Ordering::Release);
    Ok(json!({"dps":{"1":true,"18":value},"padding":"x".repeat(padding)}))
}
fn transport_closed(error: &io::Error) -> bool {
    let closed = matches!(
        error.kind(),
        io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset | io::ErrorKind::UnexpectedEof
    );
    if closed {
        eprintln!("FIXTURE-TRANSPORT-CLOSED {:?}", error.kind());
    }
    closed
}
async fn peer_writer(
    mut write: OwnedWriteHalf,
    mut output: mpsc::Receiver<Output>,
    remote: Arc<Node>,
) -> FixtureResult<()> {
    while let Some(next) = output.recv().await {
        match next.gate {
            OutputGate::None => {}
            OutputGate::Ack => remote.ack_gate.pass().await,
            OutputGate::Handshake => remote.handshake.pass().await,
            OutputGate::Query => remote.query.pass().await,
        }
        // Closing an epoch can close TCP before its queued synthetic reply.
        if let Err(error) = write.write_all(&next.bytes).await {
            if transport_closed(&error) {
                return Ok(());
            }
            return Err(fault("peer writer", error));
        }
    }
    Ok(())
}
fn reply_packet(
    codec: &Codec,
    node: &Node,
    frame: &protocol::Frame,
    mode: Ack,
) -> FixtureResult<Vec<u8>> {
    let bytes = match mode {
        Ack::Explicit {
            code,
            success,
            error,
        } => {
            let mut body = json!({"success":success});
            if let Some(error) = error {
                body["error"] = json!(error);
            }
            codec.fixture_reply(frame.seqno, frame.cmd, Some(code), Some(&body))
        }
        Ack::Contradictory | Ack::NonObject => {
            let value = if matches!(mode, Ack::Contradictory) {
                json!({"error":7,"success":false})
            } else {
                json!([])
            };
            codec.fixture_reply(frame.seqno, frame.cmd, Some(0), Some(&value))
        }
        Ack::Ok | Ack::Refused | Ack::NoRetcode => {
            let code = match mode {
                Ack::Ok => Some(0),
                Ack::Refused => Some(7),
                _ => None,
            };
            codec.fixture_reply(node.sequence(frame.seqno), frame.cmd, code, None)
        }
        Ack::Lost | Ack::ForeignThenRefused => {
            return Err(fault("peer reply packet", "mode requires its own sequence"));
        }
    };
    Ok(bytes)
}
async fn peer(stream: TcpStream, node: Arc<Node>, id: u64, _life: PeerLife) -> FixtureResult<()> {
    let (mut read, write) = stream.into_split();
    let (outputs, output) = mpsc::channel::<Output>(128);
    let remote = Arc::clone(&node);
    let writer = node.tasks.spawn(
        Role::Writer,
        format!("peer {id} writer"),
        peer_writer(write, output, remote),
    );
    let (inject, mut inputs) = mpsc::channel(128);
    lock(&node.peers).insert(id, inject);
    let mut codec = Codec::new(node.version, KEY);
    let mut buf = Vec::new();
    let remote_nonce = *b"REMOTEnonce67890";
    let observed = async { 'connection: loop {
        let mut chunk = [0; 2048];
        tokio::select! {
            read = read.read(&mut chunk) => {
                let n = match read {
                    Ok(n) => n,
                    Err(error) if transport_closed(&error) => break,
                    Err(error) => return Err(fault("peer read", error)),
                };
                if n == 0 { break; }
                buf.extend_from_slice(&chunk[..n]);
                while let Some(frame) = codec.fixture_outgoing(&mut buf).map_err(|e| fault("peer decode", e))? {
                    lock(&node.frames).push((id, frame.cmd, frame.seqno));
                    let bytes = match frame.cmd {
                        cmd::SESS_KEY_NEG_START => {
                            let local = (*lock(&node.local)).ok_or_else(|| fault("peer handshake", "nonce not observed before write"))?;
                            let bytes = codec.fixture_handshake(frame.seqno, local, remote_nonce);
                            outputs.send(Output { bytes, gate: OutputGate::Handshake }).await.map_err(|e| fault("peer output", e))?;
                            continue;
                        }
                        cmd::SESS_KEY_NEG_FINISH => {
                            let local = (*lock(&node.local)).ok_or_else(|| fault("peer handshake", "missing local nonce"))?;
                            codec.fixture_establish(local, remote_nonce);
                            continue;
                        }
                        cmd::DP_QUERY | cmd::DP_QUERY_NEW | cmd::UPDATEDPS => {
                            let power = i64::try_from(node.last_power.load(Ordering::Acquire)).map_err(|e| fault("peer power", e))?;
                            let value = state(&node, power, 0)?;
                            let bytes = codec.fixture_reply(node.sequence(frame.seqno), cmd::STATUS, Some(0), Some(&value));
                            outputs.send(Output { bytes, gate: if id == 1 { OutputGate::Query } else { OutputGate::None } }).await.map_err(|e| fault("peer output", e))?;
                            continue;
                        }
                        cmd::HEART_BEAT => codec.fixture_reply(node.sequence(frame.seqno), cmd::HEART_BEAT, Some(0), None),
                        cmd::CONTROL | cmd::CONTROL_NEW => {
                            let value = codec.open_json(&frame.payload).map_err(|e| fault("peer CONTROL", e))?
                                .ok_or_else(|| fault("peer CONTROL", "missing JSON"))?;
                            lock(&node.controls).push(Seen { connection: id, kind: frame.cmd, sequence: frame.seqno, value, received: Instant::now() });
                            node.controls_seen.add_permits(1);
                            let mode = *lock(&node.ack_mode);
                            match mode {
                                Ack::Lost => break 'connection,
                                Ack::ForeignThenRefused => {
                                    let foreign = codec.fixture_reply(frame.seqno.wrapping_add(100), frame.cmd, Some(0), None);
                                    outputs.send(Output { bytes: foreign, gate: OutputGate::Ack }).await.map_err(|e| fault("peer output", e))?;
                                    let own = codec.fixture_reply(frame.seqno, frame.cmd, Some(7), None);
                                    outputs.send(Output { bytes: own, gate: OutputGate::None }).await.map_err(|e| fault("peer output", e))?;
                                    continue;
                                }
                                mode => {
                                    let bytes=reply_packet(&codec,&node,&frame,mode)?;
                                    outputs.send(Output{bytes,gate:OutputGate::Ack}).await.map_err(|e|fault("peer output",e))?;
                                    continue;
                                }
                            }
                        }
                        other => return Err(fault("peer command", other)),
                    };
                    outputs.send(Output { bytes, gate: OutputGate::None }).await.map_err(|e| fault("peer output", e))?;
                }
            }
            injected = inputs.recv() => {
                let Some(injected) = injected else { break };
                let bytes = match injected {
                    Inject::State(value, padding) => {
                        let value = state(&node, value, padding)?;
                        codec.fixture_reply(node.sequence(0), cmd::STATUS, Some(0), Some(&value))
                    },
                    Inject::OldAck(sequence, kind) => codec.fixture_reply(node.sequence(sequence), kind, Some(0), None),
                };
                outputs.send(Output { bytes, gate: OutputGate::None }).await.map_err(|e| fault("peer output", e))?;
            }
        }
    } Ok(()) }.await;
    // The registry keeps this handle even if the peer is aborted before here.
    node.tasks.cancel(writer);
    observed
}

const UP_COHORT_SIZE: usize = 32;

#[derive(Clone, Debug)]
struct PublishedEvent {
    point: PointId,
    ordinal: usize,
    value: f64,
    ts: u64,
}
#[derive(Clone, Debug)]
pub(super) struct PublicationMark {
    point: PointId,
    ordinal: u8,
    hold_id: u64,
    armed: bool,
    release_id: Option<u64>,
    held: bool,
    before_ms: u64,
}
#[derive(Clone, Debug)]
struct Publication {
    mark: PublicationMark,
    sequence: usize,
    after_ms: u64,
}
#[derive(Clone, Debug)]
struct PublicationTrace {
    id: u64,
    point: PointId,
    armed: bool,
    release_id: Option<u64>,
    release_ms: Option<u64>,
    publications: Vec<Publication>,
    events: Vec<PublishedEvent>,
}
#[derive(Default)]
struct UpProbe {
    cohort: Option<PublicationTrace>,
    error: Option<Fault>,
}

#[derive(Clone, Debug)]
struct EpochMark {
    epoch: u64,
    online: Option<bool>,
    powers: Vec<Json>,
}
pub(super) struct Wire {
    tasks: Arc<Tasks>,
    nodes: HashMap<String, Arc<Node>>,
    devices: DeviceFile,
    file_gate: Gate,
    missing_file: bool,
    missing_key: bool,
    pub hold_up: AtomicBool,
    raw_hold: AtomicBool,
    raw_armed: AtomicBool,
    raw_epochs: Mutex<Vec<EpochMark>>,
    raw_overflow: AtomicBool,
    up_probe: Mutex<UpProbe>,
    up_armed: Semaphore,
    pub up_capacity: usize,
    pub stop: Notify,
    pub stop_consumed: Semaphore,
    pub wake: Notify,
    pub ready: AtomicBool,
    pub returned: AtomicBool,
    admitted: Semaphore,
    deadlines: Mutex<Vec<Instant>>,
    addresses: Mutex<HashMap<String, Arc<watch::Sender<Address>>>>,
    pinned: Mutex<HashMap<String, bool>>,
    bridges: AtomicUsize,
}
pub(super) struct Bridge(Arc<Wire>);
impl Drop for Bridge {
    fn drop(&mut self) {
        self.0.bridges.fetch_sub(1, Ordering::AcqRel);
    }
}
pub(super) struct LinkTasks {
    set: Option<JoinSet<()>>,
    wire: Arc<Wire>,
}
impl LinkTasks {
    pub fn new(wire: Arc<Wire>) -> Self {
        Self {
            set: Some(JoinSet::new()),
            wire,
        }
    }
}
impl std::ops::Deref for LinkTasks {
    type Target = JoinSet<()>;
    fn deref(&self) -> &Self::Target {
        self.set.as_ref().expect("Link set held until Drop")
    }
}
impl std::ops::DerefMut for LinkTasks {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.set.as_mut().expect("Link set held until Drop")
    }
}
impl Drop for LinkTasks {
    fn drop(&mut self) {
        if let Some(mut set) = self.set.take() {
            // Same legacy cancellation, including supervisor drop. Only the
            // join ownership is moved; the owner does not wait or decide I/O.
            set.abort_all();
            self.wire.own_links(set);
        }
    }
}
impl Wire {
    pub fn endpoints(&self, endpoints: &Arc<crate::orders::Endpoints>) {
        for node in self.nodes.values() {
            *lock(&node.endpoints) = Some(Arc::clone(endpoints));
        }
    }
    pub fn own_io<T: Send + 'static>(&self, handle: JoinHandle<T>) {
        let abort = handle.abort_handle();
        let future = Box::pin(async move { handle.await.map(|_| Ok(())) });
        let id = self.tasks.own(
            Role::Io,
            "cancelled owned transport",
            Handle::Io { future, abort },
        );
        self.tasks.cancel(id);
    }
    pub fn io_collected<T>(&self, result: &Result<T, JoinError>, cancelled: bool) {
        let end = match result {
            Ok(_) => End::Complete,
            Err(error) if error.is_cancelled() && cancelled => End::CancelledExpected,
            Err(error) => End::JoinError(error.to_string()),
        };
        let id = self.tasks.next.fetch_add(1, Ordering::AcqRel);
        lock(&self.tasks.receipts).push(Receipt {
            id,
            label: "owned transport joined by Link".into(),
            role: Role::Io,
            end,
            watchdog: false,
        });
    }
    async fn hold_cohort(&self, point: PointId) -> FixtureResult<u64> {
        {
            let mut probe = lock(&self.up_probe);
            if self.up_probe.is_poisoned() || probe.cohort.is_some() {
                return Err(fault("Up hold request", "poisoned or repeated cohort"));
            }
            // Exactly one identified transition per fixture. No setter ACK.
            probe.cohort = Some(PublicationTrace {
                id: 1,
                point,
                armed: false,
                release_id: None,
                release_ms: None,
                publications: Vec::with_capacity(UP_COHORT_SIZE),
                events: Vec::with_capacity(UP_COHORT_SIZE),
            });
        }
        self.hold_up.store(true, Ordering::Release);
        self.wake.notify_one();
        barrier(&self.up_armed, "Up hold armed at new serve turn").await?;
        let probe = lock(&self.up_probe);
        let valid = !self.up_probe.is_poisoned()
            && self.hold_up.load(Ordering::Acquire)
            && probe
                .cohort
                .as_ref()
                .is_some_and(|c| c.id == 1 && c.armed && c.release_id.is_none());
        if valid {
            Ok(1)
        } else {
            Err(fault("Up hold ACK", "cohort not armed and held"))
        }
    }
    /// Called synchronously only at the top of serve's next loop iteration.
    pub fn up_turn(&self) {
        if !self.hold_up.load(Ordering::Acquire) {
            return;
        }
        let mut probe = lock(&self.up_probe);
        if let Some(cohort) = probe.cohort.as_mut() {
            if !cohort.armed {
                cohort.armed = true;
                self.up_armed.add_permits(1);
            }
        } else if self.raw_hold.load(Ordering::Acquire) {
            if !self.raw_armed.swap(true, Ordering::AcqRel) {
                self.up_armed.add_permits(1);
            }
        } else {
            probe
                .error
                .get_or_insert_with(|| fault("Up hold turn", "hold without cohort"));
        }
    }
    async fn hold_updates(&self) -> FixtureResult<()> {
        self.raw_hold.store(true, Ordering::Release);
        self.hold_up.store(true, Ordering::Release);
        self.wake.notify_one();
        barrier(&self.up_armed, "raw Up hold armed at new serve turn").await?;
        if !self.raw_armed.load(Ordering::Acquire) {
            return Err(fault("raw Up ACK", "not armed"));
        }
        Ok(())
    }
    fn release_updates(&self) {
        self.hold_up.store(false, Ordering::Release);
        self.raw_hold.store(false, Ordering::Release);
        self.wake.notify_one();
    }
    pub fn local_epoch(&self, epoch: u64, online: Option<bool>, values: &[(String, Value)]) {
        if !self.raw_armed.load(Ordering::Acquire) {
            return;
        }
        let mut marks = lock(&self.raw_epochs);
        if marks.len() >= 64 {
            self.raw_overflow.store(true, Ordering::Release);
            return;
        }
        marks.push(EpochMark {
            epoch,
            online,
            powers: values
                .iter()
                .filter(|(key, _)| key == "cur_power")
                .map(|(_, v)| v.to_json())
                .collect(),
        });
    }
    fn release_cohort(&self, id: u64) -> FixtureResult<u64> {
        let mut probe = lock(&self.up_probe);
        if self.up_probe.is_poisoned() {
            return Err(fault("Up release", "poisoned probe"));
        }
        let cohort = probe
            .cohort
            .as_mut()
            .filter(|c| c.id == id && c.armed && c.release_id.is_none())
            .ok_or_else(|| fault("Up release", "missing, unarmed or already released cohort"))?;
        cohort.release_id = Some(id);
        let release_ms = moli_core::now_ms(); // diagnostic only, never a timestamp oracle
        self.hold_up.store(false, Ordering::Release);
        self.wake.notify_one();
        cohort.release_ms = Some(release_ms);
        Ok(release_ms)
    }
    pub fn publication_before(
        &self,
        device: &DeviceId,
        key: &str,
        value: &Value,
    ) -> Option<PublicationMark> {
        let probe = lock(&self.up_probe);
        let cohort = probe.cohort.as_ref()?;
        let point = PointId::new(device, key);
        if point != cohort.point {
            return None;
        }
        let ordinal = (1..=32u8).find(|&n| value.as_f64() == Some(f64::from(n)))?;
        Some(PublicationMark {
            point,
            ordinal,
            hold_id: cohort.id,
            armed: cohort.armed,
            release_id: cohort.release_id,
            held: self.hold_up.load(Ordering::Acquire),
            before_ms: moli_core::now_ms(),
        })
    }
    pub fn publication_after(&self, mark: Option<PublicationMark>) {
        let Some(mark) = mark else {
            return;
        };
        let after_ms = moli_core::now_ms();
        let mut probe = lock(&self.up_probe);
        let error = match probe.cohort.as_mut().filter(|c| c.id == mark.hold_id) {
            Some(cohort) if cohort.publications.len() < UP_COHORT_SIZE => {
                let previous_after = cohort.publications.last().map(|p| p.after_ms);
                let error = if mark.before_ms > after_ms
                    || previous_after.is_some_and(|previous| previous > mark.before_ms)
                {
                    Some(fault(
                        "Up SystemTime window incoherent",
                        format!(
                            "mark={mark:?}, after={after_ms}, previous_after={previous_after:?}"
                        ),
                    ))
                } else {
                    None
                };
                let sequence = cohort.publications.len() + 1;
                cohort.publications.push(Publication {
                    mark,
                    sequence,
                    after_ms,
                });
                error
            }
            _ => Some(fault(
                "Up publication witness",
                format!("missing cohort or capacity exceeded: mark={mark:?}, after={after_ms}"),
            )),
        };
        if let Some(error) = error {
            probe.error.get_or_insert(error);
        }
    }
    fn publication_event(&self, id: u64, event: PublishedEvent) -> FixtureResult<()> {
        let mut probe = lock(&self.up_probe);
        let cohort = probe
            .cohort
            .as_mut()
            .filter(|c| c.id == id)
            .ok_or_else(|| fault("Up event", "missing cohort"))?;
        if cohort.events.len() >= UP_COHORT_SIZE {
            let error = fault(
                "Up event capacity exceeded",
                format!("id={id}, event={event:?}"),
            );
            probe.error.get_or_insert(error.clone());
            return Err(error);
        }
        cohort.events.push(event);
        if self.up_probe.is_poisoned() {
            Err(fault("Up event", "poisoned probe"))
        } else {
            Ok(())
        }
    }
    async fn publication_trace(&self, id: u64) -> FixtureResult<PublicationTrace> {
        wait("Up publication witnesses", || {
            let probe = lock(&self.up_probe);
            self.up_probe.is_poisoned()
                || probe.error.is_some()
                || probe
                    .cohort
                    .as_ref()
                    .is_none_or(|c| c.publications.len() == UP_COHORT_SIZE)
        })
        .await?;
        let probe = lock(&self.up_probe);
        if let Some(error) = &probe.error {
            return Err(error.clone());
        }
        let cohort = probe
            .cohort
            .as_ref()
            .filter(|c| {
                c.id == id
                    && c.armed
                    && c.release_id == Some(id)
                    && c.publications.len() == UP_COHORT_SIZE
                    && c.events.len() == UP_COHORT_SIZE
            })
            .ok_or_else(|| fault("Up witnesses", "incomplete cohort, events or release"))?;
        Ok(cohort.clone())
    }
    /// After the bounded collection attempt, including on error paths.
    fn publication_cleanup(&self) -> FixtureResult<()> {
        let probe = lock(&self.up_probe);
        let mut incomplete = false;
        if let Some(cohort) = &probe.cohort {
            eprintln!(
                "UP-COHORT id={} point={} armed={} release_id={:?} release_ms={:?} events={} publications={} poisoned={} error={:?}",
                cohort.id,
                cohort.point,
                cohort.armed,
                cohort.release_id,
                cohort.release_ms,
                cohort.events.len(),
                cohort.publications.len(),
                self.up_probe.is_poisoned(),
                probe.error
            );
            for index in 0..UP_COHORT_SIZE {
                if index < cohort.events.len() || index < cohort.publications.len() {
                    eprintln!(
                        "UP-PUBLICATION ordinal={} event={:?} witness={:?}",
                        index + 1,
                        cohort.events.get(index),
                        cohort.publications.get(index)
                    );
                }
            }
            incomplete = !cohort.armed
                || cohort.release_id != Some(cohort.id)
                || cohort.events.len() != UP_COHORT_SIZE
                || cohort.publications.len() != UP_COHORT_SIZE;
        }
        if self.up_probe.is_poisoned() {
            return Err(fault("Up cleanup", "poisoned probe"));
        }
        if let Some(error) = &probe.error {
            return Err(error.clone());
        }
        if incomplete {
            Err(fault(
                "Up cleanup",
                "cohort preconditions or witnesses incomplete",
            ))
        } else {
            Ok(())
        }
    }
    pub async fn file(&self) -> io::Result<Vec<u8>> {
        self.file_gate.pass().await;
        if self.missing_file {
            Err(io::ErrorKind::NotFound.into())
        } else {
            serde_json::to_vec(&self.devices).map_err(io::Error::other)
        }
    }
    pub fn key(&self, id: &str) -> Option<String> {
        (self.nodes.contains_key(id) && !self.missing_key).then(|| "0123456789abcdef".to_owned())
    }
    pub fn node(&self, id: &str) -> Option<Arc<Node>> {
        self.nodes.get(id).cloned()
    }
    pub fn received(&self, command: &CommandRequest) {
        lock(&self.deadlines).push(command.deadline);
        self.admitted.add_permits(1);
    }
    pub fn address(&self, id: &str, address: Arc<watch::Sender<Address>>, pinned: bool) {
        lock(&self.addresses).insert(id.to_owned(), address);
        lock(&self.pinned).insert(id.to_owned(), pinned);
    }
    pub fn bridge(self: &Arc<Self>) -> Bridge {
        self.bridges.fetch_add(1, Ordering::AcqRel);
        Bridge(Arc::clone(self))
    }
    pub fn own_links(&self, set: JoinSet<()>) {
        self.tasks.own(
            Role::Links,
            "legacy aborted Link set",
            Handle::Links {
                set,
                errors: Vec::new(),
            },
        );
    }
    fn found(&self, id: &str, ip: &str, version: Version) {
        let addresses = lock(&self.addresses).clone();
        let pinned = lock(&self.pinned).clone();
        super::apply_found(&addresses, &pinned, id, ip, version);
    }
    fn free(&self) {
        self.file_gate.free();
        self.hold_up.store(false, Ordering::Release);
        self.wake.notify_one();
        for node in self.nodes.values() {
            node.free();
        }
    }
}

struct Synthetic {
    config: Config,
    wire: Arc<Wire>,
}
impl Driver for Synthetic {
    fn kind(&self) -> &'static str {
        "tuya"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            for device in &self.wire.devices.devices {
                ctx.upsert_device(device.device(ctx.instance()));
            }
            super::run_fixture(&self.config, ctx, Arc::clone(&self.wire)).await
        })
    }
}
type Call = OwnedValue<Result<(), CommandError>>;

// Exists before the first listener/task, so failed construction is collectable.
#[derive(Default)]
struct Build {
    tasks: Arc<Tasks>,
    servers: Vec<oneshot::Sender<()>>,
    cancel: Option<Box<dyn FnOnce() + Send>>,
}
impl Drop for Build {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
        self.servers.clear();
        self.tasks.abort_all();
    }
}
impl Build {
    async fn clean(&mut self) -> FixtureResult<()> {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
        for stop in self.servers.drain(..) {
            let _ = stop.send(());
        }
        self.tasks.clean().await
    }
}
struct Fixture {
    hub: Hub,
    wire: Arc<Wire>,
    build: Build,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.wire.free();
    }
}

fn model(id: &str, version: Version, known: bool) -> FixtureResult<TuyaDevice> {
    serde_json::from_value(
        json!({"id":id,"name":"Fixture plug","ip":known.then_some("127.0.0.1"),"version":version,
        "dps":[{"id":1,"code":"switch_1","type":"Boolean","writable":true},
        {"id":2,"code":"countdown_1","type":"Integer","writable":true,"min":0,"max":100,"step":5},
        {"id":18,"code":"cur_power","type":"Integer","writable":false,"unit":"W","scale":0}]}),
    )
    .map_err(|e| fault("model fixture", e))
}

impl Fixture {
    async fn prepare(
        build: &mut Build,
        versions: &[Version],
        held: Held,
        budget: Duration,
        known: bool,
    ) -> FixtureResult<(Hub, Arc<Wire>)> {
        let mut nodes = HashMap::new();
        let mut devices = Vec::new();
        for (index, &version) in versions.iter().enumerate() {
            let id = format!("fixture-{index}");
            let listener = timeout(WAIT, TcpListener::bind("127.0.0.1:0"))
                .await
                .map_err(|e| fault("listener bind watchdog", e))?
                .map_err(|e| fault("listener bind", e))?;
            let node = Node::new(
                Arc::clone(&build.tasks),
                listener
                    .local_addr()
                    .map_err(|e| fault("listener endpoint", e))?,
                version,
                held,
            );
            let (stop, mut stopped) = oneshot::channel();
            let remote = Arc::clone(&node);
            let tasks = Arc::clone(&build.tasks);
            build.tasks.spawn(Role::Server, format!("{id} listener"), async move {
                let mut peers = Vec::new();
                let observed = async { loop {
                    tokio::select! {
                        _ = &mut stopped => break,
                        connection = listener.accept() => {
                            let (stream, _) = connection.map_err(|e| fault("listener accept", e))?;
                            let id = u64::try_from(remote.accepted.fetch_add(1, Ordering::AcqRel) + 1).map_err(|e| fault("connection id", e))?;
                            let active = remote.active.fetch_add(1, Ordering::AcqRel) + 1;
                            remote.peak.fetch_max(active, Ordering::AcqRel);
                            let life = PeerLife { node: Arc::clone(&remote), id };
                            peers.push(tasks.spawn(Role::Peer, format!("peer {id}"), peer(stream, Arc::clone(&remote), id, life)));
                        }
                    }
                } Ok(()) }.await;
                for id in peers { tasks.cancel(id); }
                observed
            });
            build.servers.push(stop);
            devices.push(model(&id, version, known)?);
            nodes.insert(id, node);
        }
        let wire = Arc::new(Wire {
            tasks: Arc::clone(&build.tasks),
            nodes,
            devices: DeviceFile { devices },
            file_gate: Gate::new(held == Held::File),
            missing_file: held == Held::MissingFile,
            missing_key: held == Held::MissingKey,
            hold_up: AtomicBool::new(false),
            raw_hold: AtomicBool::new(false),
            raw_armed: AtomicBool::new(false),
            raw_epochs: Mutex::new(Vec::new()),
            raw_overflow: AtomicBool::new(false),
            up_probe: Mutex::new(UpProbe::default()),
            up_armed: Semaphore::new(0),
            up_capacity: 1,
            stop: Notify::new(),
            stop_consumed: Semaphore::new(0),
            wake: Notify::new(),
            ready: AtomicBool::new(false),
            returned: AtomicBool::new(false),
            admitted: Semaphore::new(0),
            deadlines: Mutex::new(Vec::new()),
            addresses: Mutex::new(HashMap::new()),
            pinned: Mutex::new(HashMap::new()),
            bridges: AtomicUsize::new(0),
        });
        let hub = Hub::new(HubOptions {
            command_timeout: budget,
            ..HubOptions::default()
        })
        .map_err(|e| fault("fixture Hub", e))?;
        let cancellation = <_>::default();
        let config = Config {
            devices_file: PathBuf::from("/fixture/never-read.json"),
            discovery: false,
            seek: false,
            cloud_keys: PathBuf::from("/fixture/never-read-cloud"),
            cloud_region: "eu".into(),
        };
        let driver = spawn_driver(
            &hub,
            InstanceId::from("tuya"),
            Arc::new(Synthetic {
                config,
                wire: Arc::clone(&wire),
            }),
            Clone::clone(&cancellation),
        );
        build
            .tasks
            .own(Role::Driver, "driver supervisor", Handle::Unit(driver));
        build.cancel = Some(Box::new(move || cancellation.cancel()));
        Ok((hub, wire))
    }
    async fn new(
        versions: &[Version],
        held: Held,
        budget: Duration,
        known: bool,
    ) -> FixtureResult<Self> {
        let mut build = Build::default();
        let prepared = Self::prepare(&mut build, versions, held, budget, known).await;
        let (hub, wire) = match prepared {
            Ok(prepared) => prepared,
            Err(error) => return merge(Err(error), build.clean().await),
        };
        let f = Self { hub, wire, build };
        let initialized = async {
            f.wire.file_gate.seen().await?;
            if !matches!(
                held,
                Held::File | Held::MissingFile | Held::MissingKey | Held::Connect | Held::Handshake
            ) && known
            {
                f.ready().await?;
            } else if held != Held::File && held != Held::MissingFile {
                wait("root ready", || f.wire.ready.load(Ordering::Acquire)).await?;
            }
            Ok(())
        }
        .await;
        if let Err(error) = initialized {
            return merge(Err(error), f.clean().await);
        }
        Ok(f)
    }
    fn node(&self, index: usize) -> FixtureResult<Arc<Node>> {
        self.wire
            .node(&format!("fixture-{index}"))
            .ok_or_else(|| fault("fixture node", index))
    }
    async fn ready(&self) -> FixtureResult<()> {
        wait("initial power state", || {
            self.wire.devices.devices.iter().all(|d| {
                self.hub
                    .state(&PointId::from(format!("tuya:{}/cur_power", d.id)))
                    .is_some()
            })
        })
        .await
    }
    fn call(&self, index: usize, key: &str, value: Value) -> Call {
        self.guarded(index, key, value, Arc::new(AtomicBool::new(true)))
    }
    fn guarded(&self, index: usize, key: &str, value: Value, live: Arc<AtomicBool>) -> Call {
        let hub = self.hub.clone();
        let point = PointId::from(format!("tuya:fixture-{index}/{key}"));
        self.build
            .tasks
            .value(Role::Call, format!("caller {point}"), async move {
                Ok(hub
                    .command_with_permit(
                        &point,
                        value,
                        Origin::Ui,
                        None,
                        None,
                        CommandPermit::new(move |_| live.load(Ordering::Acquire)),
                    )
                    .await)
            })
    }
    async fn clean(mut self) -> FixtureResult<()> {
        self.wire.free();
        let tasks = self.build.clean().await;
        let lifetimes = wait("all socket/bridge lifetimes collected", || {
            self.wire.nodes.values().all(|n| {
                n.active.load(Ordering::Acquire) == 0
                    && n.client_active.load(Ordering::Acquire) == 0
            }) && self.wire.bridges.load(Ordering::Acquire) == 0
        })
        .await;
        let raw_invalid =
            self.wire.raw_epochs.is_poisoned() || self.wire.raw_overflow.load(Ordering::Acquire);
        let mut poisoned = self.wire.deadlines.is_poisoned()
            || self.wire.addresses.is_poisoned()
            || self.wire.pinned.is_poisoned();
        let mut gate_failed = self.wire.file_gate.failed.load(Ordering::Acquire);
        for node in self.wire.nodes.values() {
            poisoned |= node.endpoints.is_poisoned()
                || node.local.is_poisoned()
                || node.controls.is_poisoned()
                || node.frames.is_poisoned()
                || node.peers.is_poisoned()
                || node.ack_mode.is_poisoned()
                || node.before.waker.is_poisoned()
                || node.partial.waker.is_poisoned();
            gate_failed |= [
                &node.connect,
                &node.ack_gate,
                &node.result,
                &node.c_ready,
                &node.handshake,
                &node.query,
            ]
            .iter()
            .any(|gate| gate.failed.load(Ordering::Acquire));
        }
        let synchronization = if poisoned || gate_failed || raw_invalid {
            Err(fault(
                "fixture synchronization",
                format!(
                    "poisoned={poisoned}, gate_closed={gate_failed}, raw_epoch_invalid={raw_invalid}"
                ),
            ))
        } else {
            Ok(())
        };
        let publication = self.wire.publication_cleanup();
        let endpoints = if self.wire.nodes.values().all(|n| {
            lock(&n.endpoints)
                .as_ref()
                .is_none_or(|a| a.retained() == 0)
        }) {
            Ok(())
        } else {
            Err(fault(
                "endpoint leases",
                "owners/waiters remain after task collection",
            ))
        };
        merge(
            merge(merge(merge(tasks, lifetimes), synchronization), publication),
            endpoints,
        )
    }
}

fn merge<T>(observed: FixtureResult<T>, cleanup: FixtureResult<()>) -> FixtureResult<T> {
    match (observed, cleanup) {
        (Ok(value), Ok(())) => Ok(value),
        (Err(error), Ok(())) | (Ok(_), Err(error)) => Err(error),
        (Err(error), Err(cleanup)) => Err(fault(&error.0, format!("cleanup: {}", cleanup.0))),
    }
}
async fn scenario<T: 'static>(
    versions: &[Version],
    held: Held,
    budget: Duration,
    known: bool,
    observe: impl for<'a> FnOnce(&'a Fixture) -> Pin<Box<dyn Future<Output = FixtureResult<T>> + 'a>>,
) -> FixtureResult<T> {
    let fixture = Fixture::new(versions, held, budget, known).await?;
    let observed = observe(&fixture).await;
    merge(observed, fixture.clean().await)
}
fn classified<T>(result: FixtureResult<T>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!(
            "FIXTURE INVALID (not a functional red or PASS): {}",
            error.0
        ),
    }
}
async fn wait(label: &str, condition: impl Fn() -> bool) -> FixtureResult<()> {
    timeout(WAIT, async {
        while !condition() {
            sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .map_err(|e| fault(label, e))
}
async fn admitted(wire: &Wire) -> FixtureResult<()> {
    barrier(&wire.admitted, "command admitted").await
}
async fn notice(
    events: &mut tokio::sync::broadcast::Receiver<Event>,
) -> FixtureResult<Option<String>> {
    let observed = timeout(WAIT, async {
        loop {
            if let Event::Notice { notice } =
                events.recv().await.map_err(|e| fault("notice bus", e))?
            {
                return Ok(notice.message);
            }
        }
    })
    .await;
    match observed {
        Ok(value) => value.map(Some),
        Err(_) => Ok(None),
    }
}
fn dps(control: &Seen) -> &Json {
    control
        .value
        .get("dps")
        .unwrap_or(&control.value["data"]["dps"])
}
fn strict_result(version: Version, result: &Result<(), CommandError>) -> bool {
    if version == Version::V35 {
        result.as_ref().err().is_some_and(|e| {
            e.to_string()
                .contains(&moli_i18n::tr!("pilotes.tuya.sans_accuse"))
        })
    } else {
        result.is_ok()
    }
}

#[tokio::test]
async fn tuya_orders_authorized_dps() {
    let observations = classified(
        async {
            let mut observations = Vec::new();
            for version in [Version::V33, Version::V34, Version::V35] {
                observations.push(
                    scenario(&[version], Held::None, BUDGET, true, move |f| {
                        Box::pin(async move {
                            let node = f.node(0)?;
                            let boolean = f.call(0, "switch_1", Value::Bool(false)).reply().await?;
                            let integer = f.call(0, "countdown_1", Value::Int(12)).reply().await?;
                            let state = f
                                .hub
                                .state(&PointId::from("tuya:fixture-0/switch_1"))
                                .ok_or_else(|| fault("observation", "missing initial bool state"))?
                                .value;
                            Ok((version, boolean, integer, node.controls(), state))
                        })
                    })
                    .await?,
                );
            }
            Ok(observations)
        }
        .await,
    );
    for (version, boolean, integer, controls, actual) in observations {
        assert!(
            strict_result(version, &boolean),
            "RPC profile differs: {version:?} {boolean:?}"
        );
        assert!(strict_result(version, &integer));
        assert_eq!(controls.len(), 2, "one attempt for each authorized request");
        assert_eq!(dps(&controls[0])["1"], false);
        assert_eq!(
            dps(&controls[1])["2"],
            10,
            "existing integer step preserved"
        );
        assert!(controls[0].received <= controls[1].received);
        assert_eq!(
            actual,
            Value::Bool(true),
            "ACK must not invent a physical state update"
        );
    }
}

#[tokio::test]
async fn tuya_orders_abandon_before_first_byte() {
    let (zero, live_ok, controls) = classified(
        scenario(&[Version::V33], Held::Before, BUDGET, true, move |f| {
            Box::pin(async move {
                let node = f.node(0)?;
                let previous = node.ready_count.load(Ordering::Acquire);
                let call = f.call(0, "switch_1", Value::Bool(false));
                node.before.seen().await?;
                call.abandon().await?;
                let zero = node.bytes.load(Ordering::Acquire) == 0;
                node.before.free();
                node.resumed(previous).await?;
                let live_ok = f
                    .call(0, "switch_1", Value::Bool(true))
                    .reply()
                    .await?
                    .is_ok();
                Ok((zero, live_ok, node.controls()))
            })
        })
        .await,
    );
    assert!(zero && live_ok);
    assert_eq!(
        controls.len(),
        1,
        "abandoned frame must not leave after Pending"
    );
    assert_eq!(dps(&controls[0])["1"], true);
}

async fn held_before_write(case: u8) -> FixtureResult<(Result<(), CommandError>, Vec<Seen>, bool)> {
    scenario(
        &[Version::V33],
        Held::Before,
        Duration::from_millis(2200),
        case != 3,
        move |f| {
            Box::pin(async move {
                if case == 3 {
                    f.wire.found("fixture-0", "127.0.0.1", Version::V33);
                    f.ready().await?;
                }
                let node = f.node(0)?;
                let live = Arc::new(AtomicBool::new(true));
                let device = DeviceId::from("tuya:fixture-0");
                if case == 1 {
                    f.hub
                        .set_write_authority(&device, 1, true)
                        .map_err(|e| fault("authority setup", e))?;
                }
                let previous = node.ready_count.load(Ordering::Acquire);
                let mut command = f.guarded(0, "switch_1", Value::Bool(false), Arc::clone(&live));
                node.before.seen().await?;
                let mut early = None;
                match case {
                    0 => live.store(false, Ordering::Release),
                    1 => f
                        .hub
                        .set_write_authority(&device, 2, false)
                        .map_err(|e| fault("authority revoke", e))?,
                    2 => early = Some(command.reply().await?),
                    3 => f.wire.found("fixture-0", "127.0.0.2", Version::V33),
                    _ => return Err(fault("case", "unknown revoke variant")),
                }
                node.before.free();
                let reply = match early {
                    Some(reply) => reply,
                    None => command.reply().await?,
                };
                if case == 1 {
                    f.hub
                        .set_write_authority(&device, 3, true)
                        .map_err(|e| fault("authority witness", e))?;
                }
                node.resumed(previous).await?;
                let witness = f
                    .call(0, "switch_1", Value::Bool(true))
                    .reply()
                    .await?
                    .is_ok();
                Ok((reply, node.controls(), witness))
            })
        },
    )
    .await
}
async fn late_handshake() -> FixtureResult<(Result<(), CommandError>, usize)> {
    scenario(
        &[Version::V34],
        Held::Handshake,
        Duration::from_millis(2200),
        true,
        move |f| {
            Box::pin(async move {
                let node = f.node(0)?;
                node.handshake.seen().await?;
                let mut call = f.call(0, "switch_1", Value::Bool(false));
                admitted(&f.wire).await?;
                let deadline = lock(&f.wire.deadlines)
                    .first()
                    .copied()
                    .ok_or_else(|| fault("handshake case", "missing D"))?;
                tokio::time::sleep_until(tokio::time::Instant::from_std(
                    deadline
                        .checked_sub(Duration::from_millis(750))
                        .ok_or_else(|| fault("deadline fixture", "underflow"))?,
                ))
                .await;
                node.handshake.free();
                Ok((call.reply().await?, node.controls().len()))
            })
        },
    )
    .await
}
async fn late_control_handshake() -> FixtureResult<(Result<(), CommandError>, usize)> {
    scenario(
        &[Version::V35],
        Held::None,
        Duration::from_millis(2200),
        true,
        move |f| {
            Box::pin(async move {
                let node = f.node(0)?;
                while let Ok(permit) = node.handshake.release.try_acquire() {
                    permit.forget();
                }
                while let Ok(permit) = node.handshake.entered.try_acquire() {
                    permit.forget();
                }
                let mut call = f.call(0, "switch_1", Value::Bool(false));
                admitted(&f.wire).await?;
                node.handshake.seen().await?;
                let deadline = lock(&f.wire.deadlines)
                    .last()
                    .copied()
                    .ok_or_else(|| fault("late C", "no D"))?;
                tokio::time::sleep_until(tokio::time::Instant::from_std(
                    deadline
                        .checked_sub(Duration::from_millis(750))
                        .ok_or_else(|| fault("late C", "D underflow"))?,
                ))
                .await;
                node.handshake.free();
                Ok((call.reply().await?, node.controls().len()))
            })
        },
    )
    .await
}
#[tokio::test]
async fn tuya_orders_revoke_and_expire_before_write() {
    let (observations, handshake, late_c) = classified(
        async {
            let mut observations = Vec::new();
            for case in 0..4 {
                observations.push(held_before_write(case).await?);
            }
            Ok((
                observations,
                late_handshake().await?,
                late_control_handshake().await?,
            ))
        }
        .await,
    );
    for (reply, controls, witness) in observations {
        assert!(
            reply.is_err(),
            "revoked/expired/obsolete preparation must refuse"
        );
        assert!(witness);
        assert_eq!(controls.len(), 1);
        assert_eq!(
            dps(&controls[0])["1"],
            true,
            "old false frame must not leave"
        );
    }
    assert!(late_c.0.is_err());
    assert_eq!(
        late_c.1, 0,
        "C3.5 finishing after MIN_LEFT cannot authorize CONTROL"
    );
    assert!(handshake.0.is_err());
    assert_eq!(
        handshake.1, 0,
        "handshake ending with less than MIN_LEFT cannot authorize CONTROL"
    );
}

#[tokio::test]
async fn tuya_orders_slow_init_refuses_cached() {
    let observations = classified(
        async {
            let mut observations = Vec::new();
            for held in [
                Held::File,
                Held::MissingFile,
                Held::MissingKey,
                Held::Connect,
                Held::Handshake,
            ] {
                let version = if held == Held::Handshake {
                    Version::V34
                } else {
                    Version::V33
                };
                observations.push(
                    scenario(
                        &[version],
                        held,
                        Duration::from_millis(2200),
                        true,
                        move |f| {
                            Box::pin(async move {
                                let node = f.node(0)?;
                                if held == Held::Handshake {
                                    node.handshake.seen().await?;
                                }
                                let reply =
                                    f.call(0, "switch_1", Value::Bool(false)).reply().await?;
                                Ok((reply, node.bytes.load(Ordering::Acquire)))
                            })
                        },
                    )
                    .await?,
                );
            }
            Ok(observations)
        }
        .await,
    );
    for (reply, bytes) in observations {
        assert!(
            matches!(reply, Err(CommandError::Driver(_))),
            "cached caller must hear refusal before Hub timeout"
        );
        assert_eq!(bytes, 0, "negotiation is not a business command");
    }
}

async fn retained_terminal_capacity() -> FixtureResult<(bool, usize)> {
    scenario(
        &[Version::V33],
        Held::Result,
        Duration::from_secs(12),
        true,
        move |f| {
            Box::pin(async move {
                let node = f.node(0)?;
                let mut calls = vec![f.call(0, "switch_1", Value::Bool(false))];
                node.result.seen().await?;
                admitted(&f.wire).await?;
                for _ in 1..8 {
                    calls.push(f.call(0, "switch_1", Value::Bool(true)));
                    admitted(&f.wire).await?;
                }
                let mut ninth = f.call(0, "switch_1", Value::Bool(false));
                let early = ninth.within(Duration::from_millis(400)).await?;
                let refused = matches!(&early, Some(Err(_)));
                node.result.free();
                for call in &mut calls {
                    let _ = call.reply().await?;
                }
                if early.is_none() {
                    let _ = ninth.reply().await?;
                }
                Ok((refused, node.controls().len()))
            })
        },
    )
    .await
}
async fn sequence_wrap() -> FixtureResult<(Vec<Result<(), CommandError>>, Vec<Seen>)> {
    scenario(&[Version::V33], Held::Reply, BUDGET, true, move |f| {
        Box::pin(async move {
            let node = f.node(0)?;
            let before = node.ready_count.load(Ordering::Acquire);
            node.force_sequence.store(u32::MAX - 1, Ordering::Release);
            let mut a = f.call(0, "switch_1", Value::Bool(false));
            barrier(&node.controls_seen, "pre-wrap CONTROL").await?;
            let mut b = f.call(0, "switch_1", Value::Bool(true));
            admitted(&f.wire).await?;
            admitted(&f.wire).await?;
            let mut c = f.call(0, "switch_1", Value::Bool(false));
            admitted(&f.wire).await?;
            node.ack_gate.free();
            let replies = vec![a.reply().await?, b.reply().await?, c.reply().await?];
            node.resumed(before).await?;
            let _ = f.call(0, "switch_1", Value::Bool(true)).reply().await?;
            Ok((replies, node.controls()))
        })
    })
    .await
}
#[tokio::test]
async fn tuya_orders_fifo_and_eight_places() {
    let wrap = classified(sequence_wrap().await);
    assert!(wrap.0[0].is_ok() && wrap.0[1].is_ok() && wrap.0[2].is_err());
    assert_eq!(wrap.1.len(), 3);
    assert_eq!(
        (wrap.1[0].sequence, wrap.1[1].sequence),
        (u32::MAX - 1, u32::MAX)
    );
    assert_eq!(wrap.1[0].connection, wrap.1[1].connection);
    assert_ne!(
        wrap.1[1].connection, wrap.1[2].connection,
        "counter wrap closes the old socket before any reused sequence"
    );
    let (retained, sent_before_ack, refused, accepted, controls) = classified(
        async {
            let retained = retained_terminal_capacity().await?;
            scenario(
                &[Version::V33],
                Held::Reply,
                Duration::from_secs(12),
                true,
                move |f| {
                    Box::pin(async move {
                        let node = f.node(0)?;
                        let mut calls = vec![f.call(0, "switch_1", Value::Bool(false))];
                        barrier(&node.controls_seen, "first CONTROL").await?;
                        admitted(&f.wire).await?;
                        for index in 1..8 {
                            calls.push(f.call(0, "switch_1", Value::Bool(index % 2 == 1)));
                            admitted(&f.wire).await?;
                        }
                        let mut ninth = f.call(0, "switch_1", Value::Bool(false));
                        let early = ninth.within(Duration::from_millis(400)).await?;
                        let refused = matches!(&early, Some(Err(_)));
                        let full = node.full.load(Ordering::Acquire);
                        node.ack_gate.free();
                        let mut accepted = true;
                        for call in &mut calls {
                            accepted &= call.reply().await?.is_ok();
                        }
                        if early.is_none() {
                            let _ = ninth.reply().await?;
                        }
                        Ok((retained, full, refused, accepted, node.controls()))
                    })
                },
            )
            .await
        }
        .await,
    );
    assert_eq!(sent_before_ack, 1, "only one CONTROL may await its ACK");
    assert!(
        refused,
        "transfer and active results count inside eight slots"
    );
    assert!(accepted);
    assert_eq!(controls.len(), 8);
    let values: Vec<_> = controls
        .iter()
        .map(|c| dps(c)["1"].as_bool().unwrap())
        .collect();
    assert_eq!(values, (0..8).map(|i| i % 2 == 1).collect::<Vec<_>>());
    assert!(
        retained.0,
        "typed result not yet collected still owns its credit"
    );
    assert_eq!(retained.1, 8);
}

async fn ambiguous_replies() -> FixtureResult<Vec<Result<(), CommandError>>> {
    let mut replies = Vec::new();
    for version in [Version::V33, Version::V34] {
        for mode in [Ack::NoRetcode, Ack::Contradictory, Ack::NonObject] {
            replies.push(
                scenario(&[version], Held::None, BUDGET, true, move |f| {
                    Box::pin(async move {
                        let node = f.node(0)?;
                        *lock(&node.ack_mode) = mode;
                        let result = f.call(0, "switch_1", Value::Bool(false)).reply().await?;
                        if node.controls().len() != 1 {
                            return Err(fault("ambiguous stimulus", "CONTROL not decoded"));
                        }
                        Ok(result)
                    })
                })
                .await?,
            );
        }
    }
    Ok(replies)
}
#[tokio::test]
async fn tuya_orders_ack_only_for_current() {
    let (observations, lost, ambiguous) = classified(
        async {
            let mut observations = Vec::new();
            for version in [Version::V33, Version::V34, Version::V35] {
                observations.push(
                    scenario(&[version], Held::None, BUDGET, true, move |f| {
                        Box::pin(async move {
                            let node = f.node(0)?;
                            *lock(&node.ack_mode) = if version == Version::V35 {
                                Ack::NoRetcode
                            } else {
                                Ack::ForeignThenRefused
                            };
                            let result = f.call(0, "switch_1", Value::Bool(false)).reply().await?;
                            Ok((version, result, node.controls().len()))
                        })
                    })
                    .await?,
                );
            }
            let lost = scenario(&[Version::V33], Held::None, BUDGET, true, move |f| {
                Box::pin(async move {
                    let node = f.node(0)?;
                    *lock(&node.ack_mode) = Ack::Lost;
                    let result = f.call(0, "switch_1", Value::Bool(false)).reply().await?;
                    Ok((result, node.controls().len()))
                })
            })
            .await?;
            Ok((observations, lost, ambiguous_replies().await?))
        }
        .await,
    );
    assert!(
        ambiguous.iter().all(Result::is_err),
        "absent or contradictory return evidence must remain uncertain"
    );
    for (version, result, count) in observations {
        assert_eq!(count, 1);
        assert!(
            result.is_err(),
            "foreign ACK/absent return code cannot become success"
        );
        if version == Version::V35 {
            assert!(strict_result(version, &result));
        } else {
            assert!(
                result
                    .unwrap_err()
                    .to_string()
                    .contains(&moli_i18n::tr!("pilotes.tuya.refuse", code = 7))
            );
        }
    }
    assert_eq!(lost.1, 1);
    assert!(lost.0.is_err());
    assert!(
        !lost
            .0
            .unwrap_err()
            .to_string()
            .contains(&moli_i18n::tr!("pilotes.ordres.non_envoye")),
        "lost ACK after Full is uncertain"
    );
}

async fn late_result(
    version: Version,
    refuse: bool,
) -> FixtureResult<(bool, Option<String>, usize)> {
    scenario(&[version], Held::Reply, BUDGET, true, move |f| Box::pin(async move {
        let node = f.node(0)?;
        if refuse { *lock(&node.ack_mode) = Ack::Refused; }
        let mut events = f.hub.subscribe();
        let call = f.call(0, "switch_1", Value::Bool(false));
        barrier(&node.controls_seen, "Full before caller leaves").await?;
        call.abandon().await?;
        node.ack_gate.free();
        let (success, late) = if version != Version::V35 && !refuse {
            let observed = timeout(WAIT, async {
                loop {
                    if f.hub.journal(32).iter().any(|entry| entry.outcome == moli_core::Outcome::Ok && matches!(&entry.action,
                        moli_core::Action::Command { point, value: Value::Bool(false), .. } if point.as_str() == "tuya:fixture-0/switch_1")) { break; }
                    sleep(Duration::from_millis(2)).await;
                }
            }).await.is_ok();
            (observed, None)
        } else { (false, notice(&mut events).await?) };
        Ok((success, late, node.controls().len()))
    })).await
}
#[tokio::test]
async fn tuya_orders_result_after_caller_left() {
    let (success, refusal, strict) = classified(
        async {
            Ok((
                late_result(Version::V33, false).await?,
                late_result(Version::V34, true).await?,
                late_result(Version::V35, false).await?,
            ))
        }
        .await,
    );
    assert!(
        success.0,
        "RPC acquired under R must remain journaled after caller departure"
    );
    assert_eq!((success.2, refusal.2, strict.2), (1, 1, 1));
    assert!(
        refusal
            .1
            .expect("late refusal notice")
            .contains(&moli_i18n::tr!("pilotes.tuya.refuse", code = 7))
    );
    let unknown = strict.1.expect("3.5 late uncertainty notice");
    assert!(unknown.contains(&moli_i18n::tr!("pilotes.tuya.sans_accuse")));
    assert!(!unknown.contains(&moli_i18n::tr!("pilotes.ordres.non_envoye")));
}

#[tokio::test]
async fn tuya_orders_partial_write_and_reconnect() {
    let (partial_bytes, result, witness_ok, controls, attempts) = classified(
        scenario(&[Version::V33], Held::Partial, BUDGET, false, move |f| {
            Box::pin(async move {
                f.wire.found("fixture-0", "127.0.0.1", Version::V33);
                f.ready().await?;
                let node = f.node(0)?;
                let mut first = f.call(0, "switch_1", Value::Bool(false));
                node.partial.seen().await?;
                let partial_bytes = node.bytes.load(Ordering::Acquire);
                let connections = node.accepted.load(Ordering::Acquire);
                f.wire.found("fixture-0", "127.0.0.2", Version::V33);
                node.partial.free();
                let result = first.reply().await?;
                wait("new connection after Partial", || {
                    node.accepted.load(Ordering::Acquire) > connections
                })
                .await?;
                wait("new read after Partial", || {
                    node.ready_count.load(Ordering::Acquire) >= 2
                })
                .await?;
                let witness = f
                    .call(0, "switch_1", Value::Bool(true))
                    .reply()
                    .await?
                    .is_ok();
                Ok((
                    partial_bytes,
                    result,
                    witness,
                    node.controls(),
                    node.attempts.load(Ordering::Acquire),
                ))
            })
        })
        .await,
    );
    assert!(partial_bytes > 0);
    assert!(result.is_err() && witness_ok);
    assert!(
        !result
            .unwrap_err()
            .to_string()
            .contains(&moli_i18n::tr!("pilotes.ordres.non_envoye"))
    );
    assert_eq!(
        attempts, 2,
        "partial old request is never attempted on the new connection"
    );
    assert_eq!(controls.len(), 1);
    assert_eq!(dps(&controls[0])["1"], true);
}

struct Rotation {
    results: [Result<(), CommandError>; 2],
    controls: Vec<Seen>,
    frames: Vec<(u64, u32, u32)>,
    peak: usize,
    old_closed: bool,
    injected: bool,
    early: bool,
}
async fn rotation_35() -> FixtureResult<Rotation> {
    scenario(&[Version::V35], Held::Reply, BUDGET, true, move |f| {
        Box::pin(async move {
            let node = f.node(0)?;
            let mut a = f.call(0, "switch_1", Value::Bool(false));
            barrier(&node.controls_seen, "first 3.5 CONTROL").await?;
            node.ack_gate.release.add_permits(1);
            let ra = a.reply().await?;
            let old = node
                .controls()
                .first()
                .cloned()
                .ok_or_else(|| fault("rotation stimulus", "missing first CONTROL"))?;
            wait("read turn after first C3.5", || {
                node.ready_count.load(Ordering::Acquire) >= 2
            })
            .await?;
            let mut b = f.call(0, "switch_1", Value::Bool(true));
            barrier(&node.controls_seen, "second 3.5 CONTROL").await?;
            let old_closed = lock(&node.closed_clients).contains(&old.connection);
            let injected = node
                .inject_to(old.connection, Inject::OldAck(old.sequence, old.kind))
                .await?;
            let early = b.within(Duration::from_millis(200)).await?;
            node.ack_gate.free();
            let early_completed = early.is_some();
            let rb = match early {
                Some(result) => result,
                None => b.reply().await?,
            };
            let frames = lock(&node.frames).clone();
            Ok(Rotation {
                results: [ra, rb],
                controls: node.controls(),
                frames,
                peak: node.client_peak.load(Ordering::Acquire),
                old_closed,
                injected,
                early: early_completed,
            })
        })
    })
    .await
}
async fn two_links() -> FixtureResult<(bool, Vec<Seen>, Vec<Seen>)> {
    scenario(
        &[Version::V33, Version::V33],
        Held::Connect,
        BUDGET,
        true,
        move |f| {
            Box::pin(async move {
                let a = f.node(0)?;
                let b = f.node(1)?;
                b.connect.free();
                wait("second device state", || {
                    f.hub
                        .state(&PointId::from("tuya:fixture-1/cur_power"))
                        .is_some()
                })
                .await?;
                let mut call = f.call(1, "switch_1", Value::Bool(false));
                let independent = call.within(Duration::from_secs(1)).await?;
                let ok = matches!(&independent, Some(Ok(())));
                a.connect.free();
                f.ready().await?;
                if independent.is_none() {
                    let _ = call.reply().await?;
                }
                let witness = f
                    .call(0, "switch_1", Value::Bool(true))
                    .reply()
                    .await?
                    .is_ok();
                Ok((ok && witness, a.controls(), b.controls()))
            })
        },
    )
    .await
}
async fn probe_race() -> FixtureResult<(usize, bool)> {
    scenario(&[Version::V33], Held::Probe, BUDGET, false, move |f| {
        Box::pin(async move {
            let node = f.node(0)?;
            let remote = Arc::clone(&node);
            let mut probe = f.build.tasks.value(Role::Probe, "seek probe", async move {
                Ok(seek::probe_fixture(remote.at, "fixture-0", KEY, Version::V33, remote).await)
            });
            barrier(&node.probe_connected, "probe connected").await?;
            f.wire.found("fixture-0", "127.0.0.1", Version::V33);
            // A real shared arbiter must cancel/reap the probe before Link owns TCP.
            let opened = timeout(Duration::from_secs(4), node.link_opened.acquire())
                .await
                .map_err(|e| fault("Link opening watchdog", e))?
                .map_err(|e| fault("Link opening barrier", e))?;
            opened.forget();
            let peak = node.client_peak.load(Ordering::Acquire);
            node.query.free();
            let _identified = probe.reply().await?;
            f.ready().await?;
            let witness = f
                .call(0, "switch_1", Value::Bool(true))
                .reply()
                .await?
                .is_ok();
            Ok((peak, witness))
        })
    })
    .await
}
#[tokio::test]
async fn tuya_orders_native_versions_and_two_links() {
    let (rotation, independent, probe) = classified(
        async {
            Ok((
                rotation_35().await?,
                two_links().await?,
                probe_race().await?,
            ))
        }
        .await,
    );
    assert!(independent.0, "one held device must not serialize another");
    assert_eq!(independent.1[0].value["devId"], "fixture-0");
    assert_eq!(independent.2[0].value["devId"], "fixture-1");
    assert_eq!(
        probe.0, 1,
        "probe and Link sockets share endpoint ownership for their entire lifetime"
    );
    assert!(probe.1);
    eprintln!(
        "OLD-EPOCH closed={} injection_enqueued={} early={}",
        rotation.old_closed, rotation.injected, rotation.early
    );
    assert!(
        rotation.old_closed && !rotation.early,
        "old C is closed before new C and its ACK cannot end B before B's reply"
    );
    assert_eq!(rotation.peak, 1);
    assert_eq!(rotation.controls.len(), 2);
    assert!(
        rotation
            .results
            .iter()
            .all(|r| strict_result(Version::V35, r)),
        "H35 is not activated by a synthetic responder"
    );
    let a = &rotation.controls[0];
    let b = &rotation.controls[1];
    assert_ne!(
        a.connection, b.connection,
        "one CONTROL total per C3.5, even after ACK"
    );
    for control in &rotation.controls {
        let kinds: Vec<_> = rotation
            .frames
            .iter()
            .filter(|(id, _, _)| *id == control.connection)
            .map(|(_, kind, _)| *kind)
            .collect();
        assert!(kinds.iter().all(|k| matches!(
            *k,
            cmd::SESS_KEY_NEG_START | cmd::SESS_KEY_NEG_FINISH | cmd::CONTROL_NEW
        )));
        assert_eq!(kinds.iter().filter(|&&k| k == cmd::CONTROL_NEW).count(), 1);
    }
    let pos_a = rotation
        .frames
        .iter()
        .position(|&(id, k, _)| id == a.connection && k == cmd::CONTROL_NEW)
        .unwrap();
    let pos_b = rotation
        .frames
        .iter()
        .position(|&(id, k, _)| id == b.connection && k == cmd::CONTROL_NEW)
        .unwrap();
    let between = &rotation.frames[pos_a + 1..pos_b];
    assert!(
        between
            .iter()
            .any(|(_, k, _)| matches!(*k, cmd::DP_QUERY | cmd::DP_QUERY_NEW)),
        "read turn before next C"
    );
    assert!(
        between.iter().any(|(_, k, _)| *k == cmd::UPDATEDPS),
        "power refresh is not starved by rotations"
    );
}

async fn stopped(held: Held) -> FixtureResult<(bool, Result<(), CommandError>, usize, usize)> {
    scenario(&[Version::V33], held, BUDGET, true, move |f| {
        Box::pin(async move {
            let node = f.node(0)?;
            let mut call = f.call(0, "switch_1", Value::Bool(false));
            match held {
                Held::Before => node.before.seen().await?,
                Held::Partial => node.partial.seen().await?,
                _ => barrier(&node.controls_seen, "Full before stop").await?,
            }
            f.wire.stop.notify_one();
            // B2: observed in Fixture::next immediately before it returns None.
            barrier(&f.wire.stop_consumed, "normal stop consumed").await?;
            let early = f.wire.returned.load(Ordering::Acquire);
            node.free();
            let result = call.reply().await?;
            Ok((
                early,
                result,
                node.controls().len(),
                node.bytes.load(Ordering::Acquire),
            ))
        })
    })
    .await
}
async fn stopped_up() -> FixtureResult<(bool, PublicationTrace)> {
    scenario(&[Version::V33], Held::None, BUDGET, true, move |f| {
        Box::pin(async move {
            let node = f.node(0)?;
            let id = f
                .wire
                .hold_cohort(PointId::from("tuya:fixture-0/cur_power"))
                .await?;
            let mut events = f.hub.subscribe();
            let decoded = node.decoded_count.load(Ordering::Acquire);
            for value in 1..=32 {
                node.inject(Inject::State(value, 3800)).await?;
            }
            wait("Up shutdown pressure", || {
                node.decoded_count.load(Ordering::Acquire) >= decoded + 2
            })
            .await?;
            f.wire.stop.notify_one();
            barrier(&f.wire.stop_consumed, "Up stop consumed").await?;
            let early = f.wire.returned.load(Ordering::Acquire);
            f.wire.release_cohort(id)?;
            collect_publications(f, &mut events, id).await?;
            wait("normal Up drain returned", || {
                f.wire.returned.load(Ordering::Acquire)
            })
            .await?;
            Ok((early, f.wire.publication_trace(id).await?))
        })
    })
    .await
}
#[tokio::test]
async fn tuya_orders_shutdown_and_retained_result() {
    let (zero, partial, full, up) = classified(
        async {
            Ok((
                stopped(Held::Before).await?,
                stopped(Held::Partial).await?,
                stopped(Held::Reply).await?,
                stopped_up().await?,
            ))
        }
        .await,
    );
    assert!(
        !partial.0 && partial.1.is_err() && partial.2 == 0 && partial.3 > 0,
        "Partial stop retains and collects the owned writer"
    );
    assert!(
        !partial
            .1
            .unwrap_err()
            .to_string()
            .contains(&moli_i18n::tr!("pilotes.ordres.non_envoye"))
    );
    assert!(!up.0, "normal stop cannot return while Up is retained");
    classified(verify_publications(&up.1));
    assert_eq!((zero.2, zero.3), (0, 0));
    assert!(
        zero.1
            .unwrap_err()
            .to_string()
            .contains(&moli_i18n::tr!("pilotes.ordres.non_envoye")),
        "Zero known only after writer collection"
    );
    assert!(
        !full.0,
        "normal stop consumed during Full must retain and acquire the handed result"
    );
    assert!(
        full.1.is_ok(),
        "live caller hears the genuine attributed ACK under R"
    );
    assert_eq!(full.2, 1);
    assert!(full.3 > 0);
}

async fn receive_during_write() -> FixtureResult<bool> {
    scenario(&[Version::V33], Held::Before, BUDGET, true, move |f| {
        Box::pin(async move {
            let node = f.node(0)?;
            let call = f.call(0, "switch_1", Value::Bool(false));
            node.before.seen().await?;
            node.inject(Inject::State(77, 0)).await?;
            let observed = timeout(Duration::from_millis(400), async {
                loop {
                    if f.hub
                        .state(&PointId::from("tuya:fixture-0/cur_power"))
                        .is_some_and(|s| s.value.to_json().as_f64() == Some(77.0))
                    {
                        break;
                    }
                    sleep(Duration::from_millis(2)).await;
                }
            })
            .await
            .is_ok();
            call.abandon().await?;
            node.before.free();
            Ok(observed)
        })
    })
    .await
}

// Run only after the scenario's owned tasks and logging have been collected.
// A temporal inconsistency stays a fixture precondition failure: SystemTime
// readings alone cannot attribute an unobserved clock jump to the product.
fn verify_publications(trace: &PublicationTrace) -> FixtureResult<()> {
    if !trace.armed
        || trace.release_id != Some(trace.id)
        || trace.release_ms.is_none()
        || trace.publications.len() != UP_COHORT_SIZE
        || trace.events.len() != UP_COHORT_SIZE
    {
        return Err(fault(
            "Up oracle",
            "missing hold/release or bounded witnesses",
        ));
    }
    let mut previous_after = None;
    for (index, (event, publication)) in trace.events.iter().zip(&trace.publications).enumerate() {
        let mark = &publication.mark;
        let ordinal = index + 1;
        if event.point != trace.point
            || mark.point != event.point
            || event.ordinal != ordinal
            || publication.sequence != ordinal
            || usize::from(mark.ordinal) != ordinal
            || (event.value - f64::from(mark.ordinal)).abs() > f64::EPSILON
        {
            return Err(fault(
                "Up association",
                format!(
                    "id={} ordinal={ordinal} event={event:?} witness={publication:?}",
                    trace.id
                ),
            ));
        }
        if !mark.armed || mark.hold_id != trace.id || mark.release_id != Some(trace.id) || mark.held
        {
            return Err(fault(
                "Up release observation",
                format!("id={} event={event:?} witness={publication:?}", trace.id),
            ));
        }
        if mark.before_ms > publication.after_ms
            || previous_after.is_some_and(|p| p > mark.before_ms)
            || event.ts < mark.before_ms
            || event.ts > publication.after_ms
        {
            return Err(fault(
                "Up SystemTime/event window not established",
                format!(
                    "id={} ordinal={ordinal} release_ms={:?} previous_after={previous_after:?} event={event:?} witness={publication:?}",
                    trace.id, trace.release_ms
                ),
            ));
        }
        previous_after = Some(publication.after_ms);
    }
    Ok(())
}

async fn collect_publications(
    f: &Fixture,
    events: &mut tokio::sync::broadcast::Receiver<Event>,
    hold_id: u64,
) -> FixtureResult<()> {
    timeout(WAIT, async {
        let mut ordinal = 0;
        while ordinal < UP_COHORT_SIZE {
            if let Event::State {
                point, value, ts, ..
            } = events.recv().await.map_err(|e| fault("state bus", e))?
                && point.as_str() == "tuya:fixture-0/cur_power"
            {
                let value = value.to_json().as_f64().ok_or_else(|| {
                    fault(
                        "power event",
                        format!("point={point}, value={value:?}, ts={ts}"),
                    )
                })?;
                ordinal += 1;
                f.wire.publication_event(
                    hold_id,
                    PublishedEvent {
                        point,
                        ordinal,
                        value,
                        ts,
                    },
                )?;
            }
        }
        Ok::<(), Fault>(())
    })
    .await
    .map_err(|e| fault("state collection watchdog", e))??;
    Ok(())
}

#[tokio::test]
async fn tuya_orders_receive_while_write_or_up_waits() {
    let (
        read_during_write,
        trace,
        retained_frames,
        retained_bytes,
        reply,
        bytes_at_reply,
        bytes_after_up,
    ) = classified(
        async {
            let read_during_write = receive_during_write().await?;
            scenario(
                &[Version::V33],
                Held::None,
                Duration::from_millis(2400),
                true,
                move |f| {
                    Box::pin(async move {
                        let node = f.node(0)?;
                        let hold_id = f
                            .wire
                            .hold_cohort(PointId::from("tuya:fixture-0/cur_power"))
                            .await?;
                        let mut events = f.hub.subscribe();
                        let decoded = node.decoded_count.load(Ordering::Acquire);
                        let decoded_bytes = node.decoded_bytes.load(Ordering::Acquire);
                        for value in 1..=32 {
                            node.inject(Inject::State(value, 3800)).await?;
                        }
                        wait("Up pressure stimulus", || {
                            node.decoded_count.load(Ordering::Acquire) >= decoded + 2
                        })
                        .await?;
                        let reply = f.call(0, "switch_1", Value::Bool(false)).reply().await?;
                        let bytes_at_reply = node.bytes.load(Ordering::Acquire);
                        let retained_frames = node.decoded_count.load(Ordering::Acquire) - decoded;
                        let retained_bytes =
                            node.decoded_bytes.load(Ordering::Acquire) - decoded_bytes;
                        f.wire.release_cohort(hold_id)?;
                        collect_publications(f, &mut events, hold_id).await?;
                        wait("bridges after Up", || {
                            f.wire.bridges.load(Ordering::Acquire) == 0
                        })
                        .await?;
                        let trace = f.wire.publication_trace(hold_id).await?;
                        let bytes_after_up = node.bytes.load(Ordering::Acquire);
                        Ok((
                            read_during_write,
                            trace,
                            retained_frames,
                            retained_bytes,
                            reply,
                            bytes_at_reply,
                            bytes_after_up,
                        ))
                    })
                },
            )
            .await
        }
        .await,
    );
    assert_eq!(
        trace
            .events
            .iter()
            .map(|event| event.value)
            .collect::<Vec<_>>(),
        (1..=32).map(f64::from).collect::<Vec<_>>()
    );
    classified(verify_publications(&trace));
    assert!(
        retained_frames <= 17 && retained_bytes <= 64 * 1024 + 4096,
        "Up reserve must stay finite"
    );
    assert!(
        matches!(reply, Err(CommandError::Driver(_))),
        "Up wait hid the driver's deadline"
    );
    assert_eq!(
        bytes_after_up, bytes_at_reply,
        "expired frame must not start when Up becomes writable"
    );
    assert!(
        read_during_write,
        "a Pending writer must not hide a STATUS from the reader"
    );
}

// Review F1: preparation has returned C, but no CONTROL writer exists yet.
async fn prepared_c_exit(stop: bool) -> FixtureResult<(Result<(), CommandError>, usize, usize)> {
    scenario(&[Version::V35], Held::CReady, BUDGET, true, move |f| {
        Box::pin(async move {
            let node = f.node(0)?;
            let mut call = f.call(0, "switch_1", Value::Bool(false));
            node.c_ready.seen().await?;
            if stop {
                f.wire.stop.notify_one();
                barrier(&f.wire.stop_consumed, "prepared C stop consumed").await?;
            } else {
                let address = lock(&f.wire.addresses)
                    .get("fixture-0")
                    .cloned()
                    .ok_or_else(|| fault("prepared C", "missing address owner"))?;
                address.send_modify(|current| {
                    current.set(None);
                });
            }
            node.c_ready.free();
            let reply = call.reply().await?;
            wait("prepared C socket closed", || {
                node.client_active.load(Ordering::Acquire) == 0
            })
            .await?;
            Ok((
                reply,
                node.bytes.load(Ordering::Acquire),
                node.controls().len(),
            ))
        })
    })
    .await
}
#[tokio::test]
async fn tuya_review_f1_prepared_c_zero_is_replied() {
    let cases = classified(
        async { Ok([prepared_c_exit(true).await?, prepared_c_exit(false).await?]) }.await,
    );
    eprintln!("REVIEW-F1 {cases:?}");
    for (reply, bytes, controls) in cases {
        assert_eq!((bytes, controls), (0, 0));
        assert!(
            matches!(reply,Err(CommandError::Driver(ref text)) if text.contains(&moli_i18n::tr!("pilotes.ordres.non_envoye"))),
            "prepared Zero must be explicitly refused after socket collection"
        );
    }
}
struct BarrierObserved {
    reply: Result<(), CommandError>,
    early: Option<Result<(), CommandError>>,
    ready_held: u64,
    connections_held: usize,
    controls: usize,
    marks: Vec<EpochMark>,
    values: Vec<Json>,
    fault_reported: bool,
}
async fn failed_barrier() -> FixtureResult<BarrierObserved> {
    scenario(
        &[Version::V35],
        Held::None,
        Duration::from_millis(2200),
        true,
        move |f| {
            Box::pin(async move {
                let node = f.node(0)?;
                let ready = node.ready_count.load(Ordering::Acquire);
                f.wire.hold_updates().await?;
                let mut events = f.hub.subscribe();
                let decoded = node.decoded_count.load(Ordering::Acquire);
                for value in 1..=8 {
                    node.inject(Inject::State(value, 0)).await?;
                }
                wait("eight old-epoch frames decoded", || {
                    node.decoded_count.load(Ordering::Acquire) >= decoded + 8
                })
                .await?;
                let reply = f.call(0, "switch_1", Value::Bool(false)).reply().await?;
                let mut next = f.call(0, "switch_1", Value::Bool(true));
                let early = next.within(Duration::from_millis(400)).await?;
                // Observe whether a healthy next bootstrap can cross while the consumer stays held.
                let _crossed = timeout(Duration::from_millis(500), async {
                    while node.ready_count.load(Ordering::Acquire) == ready {
                        sleep(Duration::from_millis(2)).await;
                    }
                })
                .await
                .is_ok();
                let ready_held = node.ready_count.load(Ordering::Acquire);
                let connections_held = node.accepted.load(Ordering::Acquire);
                f.wire.release_updates();
                if early.is_none() {
                    let _ = next.reply().await?;
                }
                let (values, fault_reported) = timeout(WAIT, async {
                    let mut values = Vec::new();
                    let mut fault_reported = false;
                    while values.len() < 8 {
                        match events
                            .recv()
                            .await
                            .map_err(|e| fault("barrier states", e))?
                        {
                            Event::State { point, value, .. }
                                if point.as_str() == "tuya:fixture-0/cur_power" =>
                            {
                                values.push(value.to_json());
                            }
                            Event::Notice { notice } => {
                                fault_reported |= notice
                                    .message
                                    .contains(&moli_i18n::tr!("pilotes.tuya.connexion_perdue"));
                            }
                            _ => {}
                        }
                    }
                    Ok::<_, Fault>((values, fault_reported))
                })
                .await
                .map_err(|e| fault("barrier drain watchdog", e))??;
                node.resumed(ready).await?;
                let marks = lock(&f.wire.raw_epochs).clone();
                Ok(BarrierObserved {
                    reply,
                    early,
                    ready_held,
                    connections_held,
                    controls: node.controls().len(),
                    marks,
                    values,
                    fault_reported,
                })
            })
        },
    )
    .await
}
#[tokio::test]
async fn tuya_review_f2_failed_up_barrier_blocks_epoch() {
    let BarrierObserved {
        reply,
        early,
        ready_held,
        connections_held,
        controls,
        marks,
        values,
        fault_reported,
    } = classified(failed_barrier().await);
    eprintln!(
        "REVIEW-F2 reply={reply:?} early={early:?} ready={ready_held} connections={connections_held} controls={controls} fault={fault_reported} marks={marks:?} values={values:?}"
    );
    assert!(
        fault_reported,
        "failed Up barrier is reported while remaining unavailable"
    );
    assert!(reply.is_err());
    assert!(
        matches!(early, Some(Err(CommandError::Driver(_)))),
        "failed barrier must keep admission unavailable"
    );
    assert_eq!(
        (ready_held, connections_held, controls),
        (1, 1, 0),
        "no next epoch/socket or CONTROL while old Up is unacknowledged"
    );
    assert_eq!(
        values.iter().map(Json::as_f64).collect::<Vec<_>>(),
        (1..=8).map(|v| Some(f64::from(v))).collect::<Vec<_>>()
    );
    let offline = marks
        .iter()
        .position(|m| m.online == Some(false) && m.epoch == 1)
        .expect("old offline acknowledgement");
    let powers: Vec<_> = marks[..offline]
        .iter()
        .flat_map(|m| m.powers.iter().map(move |v| (m.epoch, v.as_f64())))
        .collect();
    // The initial UPDATEDPS reply may reach Up after the observer is armed.
    // Exclude only that exact prefix; check every retained value before offline.
    let powers = powers.strip_prefix(&[(1, Some(0.0))]).unwrap_or(&powers);
    assert_eq!(
        powers,
        (1..=8).map(|v| (1, Some(f64::from(v)))).collect::<Vec<_>>(),
        "all retained observations keep their original epoch and precede offline"
    );
}
#[tokio::test]
async fn tuya_review_f3_ack_contradictions_are_symmetric() {
    let rows = classified(
        async {
            let mut rows = Vec::new();
            for version in [Version::V33, Version::V34] {
                for (code, success, error, expected) in [
                    (7, true, None, 2),
                    (0, false, None, 2),
                    (7, false, Some(0), 2),
                    (0, true, Some(7), 2),
                    (7, false, Some(7), 1),
                    (0, true, Some(0), 0),
                ] {
                    let reply = scenario(&[version], Held::None, BUDGET, true, move |f| {
                        Box::pin(async move {
                            let node = f.node(0)?;
                            *lock(&node.ack_mode) = Ack::Explicit {
                                code,
                                success,
                                error,
                            };
                            let reply = f.call(0, "switch_1", Value::Bool(false)).reply().await?;
                            if node.controls().len() != 1 {
                                return Err(fault("ACK body stimulus", "missing CONTROL"));
                            }
                            Ok(reply)
                        })
                    })
                    .await?;
                    rows.push((version, code, success, error, expected, reply));
                }
            }
            Ok(rows)
        }
        .await,
    );
    eprintln!("REVIEW-F3 {rows:?}");
    for (version, code, success, error, expected, reply) in rows {
        let valid = match expected {
            0 => reply.is_ok(),
            1 => reply.as_ref().err().is_some_and(|e| {
                e.to_string()
                    .contains(&moli_i18n::tr!("pilotes.tuya.refuse", code = 7))
            }),
            _ => reply.as_ref().err().is_some_and(|e| {
                e.to_string()
                    .contains(&moli_i18n::tr!("pilotes.tuya.sans_accuse"))
            }),
        };
        assert!(
            valid,
            "ACK profile {version:?} code={code} success={success} error={error:?}: {reply:?}"
        );
    }
}
