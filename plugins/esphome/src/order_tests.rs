//! Synthetic Native API ownership/permission regressions. No vault, LAN or ESP32.
use super::*;
use moli_core::{InstanceId, Origin, PointId};
use moli_runtime::{CommandError, CommandPermit, Hub, HubOptions, spawn_driver};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::task::{Context, Poll, Waker};
use tokio::io::AsyncWrite;
use tokio::sync::{Notify, Semaphore};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};
use tokio_util::sync::CancellationToken;

const WAIT: Duration = Duration::from_secs(2);
type Checked<T> = Result<T, String>;
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}
async fn seen(s: &Semaphore) -> Checked<()> {
    timeout(WAIT, s.acquire())
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?
        .forget();
    Ok(())
}
async fn wait(test: impl Fn() -> bool) -> Checked<()> {
    timeout(WAIT, async {
        while !test() {
            sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .map_err(|e| e.to_string())
}

#[derive(Debug)]
pub(super) struct Wire {
    held: AtomicBool,
    flush_held: AtomicBool,
    entered: Semaphore,
    flush_entered: Semaphore,
    bytes: Mutex<Vec<u8>>,
    wake: Mutex<Option<Waker>>,
    pub(super) stop: Notify,
    returned: AtomicBool,
    pub(super) ready: AtomicBool,
    publication: PublicationGate,
    deadline: Mutex<Option<std::time::Instant>>,
    owner_at_r: Semaphore,
    owner_view: Mutex<Option<(bool, bool, bool)>>,
    closed_view: Mutex<Option<(bool, bool)>>,
    writer_dropped: AtomicBool,
    current_frame_kind: AtomicU16,
    actual_business_bytes: AtomicUsize,
}
impl Default for Wire {
    fn default() -> Self {
        Self {
            held: AtomicBool::new(false),
            flush_held: AtomicBool::new(false),
            entered: Semaphore::new(0),
            flush_entered: Semaphore::new(0),
            bytes: Mutex::new(Vec::new()),
            wake: Mutex::new(None),
            stop: Notify::new(),
            returned: AtomicBool::new(false),
            ready: AtomicBool::new(false),
            publication: PublicationGate::new(),
            deadline: Mutex::new(None),
            owner_at_r: Semaphore::new(0),
            owner_view: Mutex::new(None),
            closed_view: Mutex::new(None),
            writer_dropped: AtomicBool::new(false),
            current_frame_kind: AtomicU16::new(0),
            actual_business_bytes: AtomicUsize::new(0),
        }
    }
}
impl Wire {
    fn release(&self) {
        self.publication.release();
        self.held.store(false, Ordering::Release);
        self.flush_held.store(false, Ordering::Release);
        if let Some(w) = lock(&self.wake).take() {
            w.wake();
        }
    }
    fn pending(&self, cx: &Context<'_>, held: &AtomicBool) -> bool {
        if !held.load(Ordering::Acquire) {
            return false;
        }
        *lock(&self.wake) = Some(cx.waker().clone());
        if !held.load(Ordering::Acquire) {
            cx.waker().wake_by_ref();
        }
        true
    }
}
struct Writer {
    wire: Arc<Wire>,
    partial: bool,
}
impl AsyncWrite for Writer {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        b: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        self.wire.entered.add_permits(1);
        if self.partial && lock(&self.wire.bytes).is_empty() {
            self.partial = false;
            lock(&self.wire.bytes).extend_from_slice(&b[..1]);
            return Poll::Ready(Ok(1));
        }
        if self.wire.pending(cx, &self.wire.held) {
            return Poll::Pending;
        }
        let limit =
            if self.wire.current_frame_kind.load(Ordering::Acquire) == api::MEDIA_PLAYER_COMMAND {
                self.wire.publication.write_limit()
            } else {
                None
            };
        let count = limit.unwrap_or(b.len()).min(b.len());
        lock(&self.wire.bytes).extend_from_slice(&b[..count]);
        Poll::Ready(Ok(count))
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        self.wire.flush_entered.add_permits(1);
        if self.wire.pending(cx, &self.wire.flush_held) {
            Poll::Pending
        } else {
            Poll::Ready(Ok(()))
        }
    }
    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}
impl Drop for Writer {
    fn drop(&mut self) {
        self.wire.writer_dropped.store(true, Ordering::Release);
    }
}

fn ciphers() -> (noise::CipherState, noise::CipherState) {
    // Explicitly fictitious test PSK. Real Noise algorithm and existing responder.
    let psk = [42; 32];
    let (i, first) = noise::Initiator::start(&psk, noise::PROLOGUE).unwrap();
    let (answer, device) = noise::respond(&psk, noise::PROLOGUE, &first).unwrap();
    (i.finish(&answer).unwrap().send, device.receive)
}
fn config() -> Config {
    Config {
        host: "127.0.0.1".into(),
        port: 6053,
        media_base: None,
        window_s: default_window(),
        wake_words: Vec::new(),
        mac: None,
        logs: "none".into(),
    }
}
#[derive(Debug)]
struct Native(Arc<Wire>, Mutex<Option<Inbox>>);
impl Driver for Native {
    fn kind(&self) -> &'static str {
        "esphome"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let inbox = lock(&self.1).take().expect("fixture run once");
            let (cipher, _) = ciphers();
            let mut tx = frame::Sender::new(
                Box::new(Writer {
                    wire: Arc::clone(&self.0),
                    partial: false,
                }) as WireWrite,
                cipher,
            );
            tx.observe_publication(Arc::clone(&self.0) as Arc<dyn frame::PublicationObserver>);
            let opened = Opened {
                tx,
                inbox,
                _reader: Reader(None),
                hello: frame::ServerHello {
                    name: "fixture".into(),
                    mac: "aabbccddeeff".into(),
                },
                info: api::DeviceInfo::default(),
                entities: Entities {
                    media_player: Some(7),
                    button: None,
                },
                stop: Some(Arc::clone(&self.0)),
            };
            let result = serve(&config(), ctx, &mut None, opened).await;
            self.0.returned.store(true, Ordering::Release);
            // Observe actual serve return before test supervisor cancellation.
            ctx.cancelled().await;
            result
        })
    }
}
struct Fixture {
    hub: Hub,
    wire: Arc<Wire>,
    cancel: CancellationToken,
    root: JoinHandle<()>,
    push: mpsc::Sender<anyhow::Result<(u16, Vec<u8>)>>,
    callers: Vec<JoinHandle<Result<(), CommandError>>>,
}
impl Fixture {
    fn new() -> Self {
        let hub = Hub::new(HubOptions::default()).unwrap();
        let wire = Arc::new(Wire::default());
        let cancel = CancellationToken::new();
        let (push, inbox) = mpsc::channel(64);
        let root = spawn_driver(
            &hub,
            InstanceId::from("fixture"),
            Arc::new(Native(Arc::clone(&wire), Mutex::new(Some(inbox)))),
            cancel.clone(),
        );
        Self {
            hub,
            wire,
            cancel,
            root,
            push,
            callers: Vec::new(),
        }
    }
    async fn ready(&self) -> Checked<()> {
        wait(|| self.wire.ready.load(Ordering::Acquire)).await?;
        // Intro frames finished before the writer is held; their bytes are historical.
        wait(|| self.wire.flush_entered.available_permits() >= 3).await?;
        sleep(Duration::from_millis(30)).await;
        lock(&self.wire.bytes).clear();
        while let Ok(permit) = self.wire.entered.try_acquire() {
            permit.forget();
        }
        Ok(())
    }
    fn command(&mut self, live: Arc<AtomicBool>) -> usize {
        let hub = self.hub.clone();
        self.callers.push(tokio::spawn(async move {
            hub.command_with_permit(
                &PointId::from("fixture:aabbccddeeff/volume"),
                Value::Int(25),
                Origin::Api,
                None,
                None,
                CommandPermit::new(move |_| live.load(Ordering::Acquire)),
            )
            .await
        }));
        self.callers.len() - 1
    }
    async fn cleanup(mut self) -> Checked<()> {
        self.wire.release();
        self.wire.stop.notify_one();
        // Release all gates, then observe/collect the actual native stop before
        // cancelling the test supervisor parked after serve. Never call this a
        // guarantee of the production supervisor's forced Drop.
        let stopped = wait(|| self.wire.returned.load(Ordering::Acquire)).await;
        self.cancel.cancel();
        let root = timeout(WAIT, &mut self.root).await;
        let mut errors = Vec::new();
        if let Err(e) = stopped {
            errors.push(format!("native cleanup watchdog {e}"));
        }
        match root {
            Ok(Ok(())) => eprintln!("ESPHOME-COLLECT supervisor Complete"),
            Ok(Err(e)) => errors.push(format!("supervisor JoinError {e}")),
            Err(_) => {
                self.root.abort();
                let got = timeout(WAIT, &mut self.root).await;
                errors.push(format!("supervisor watchdog {got:?}"));
            }
        }
        for mut caller in self.callers {
            let expected_cancel = !caller.is_finished();
            if expected_cancel {
                caller.abort();
            }
            match timeout(WAIT, &mut caller).await {
                Ok(Ok(_)) => eprintln!("ESPHOME-COLLECT caller Complete"),
                Ok(Err(e)) if expected_cancel && e.is_cancelled() => {
                    eprintln!("ESPHOME-COLLECT caller CancelledExpected");
                }
                other => errors.push(format!("caller invalid collection {other:?}")),
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("; "))
        }
    }
}

#[tokio::test]
async fn esphome_order_revoked_after_pending_never_writes() {
    let mut f = Fixture::new();
    let observed: Checked<(bool, usize)> = async {
        f.ready().await?;
        f.wire.held.store(true, Ordering::Release);
        let live = Arc::new(AtomicBool::new(true));
        let c = f.command(Arc::clone(&live));
        seen(&f.wire.entered).await?;
        live.store(false, Ordering::Release);
        f.wire.release();
        wait(|| f.callers[c].is_finished()).await?;
        Ok((f.callers[c].is_finished(), lock(&f.wire.bytes).len()))
    }
    .await;
    let cleanup = f.cleanup().await;
    assert!(cleanup.is_ok(), "FIXTURE INVALID {cleanup:?}");
    let (done, bytes) = observed.expect("valid observations");
    assert!(done);
    assert_eq!(bytes, 0);
}
#[tokio::test]
async fn esphome_order_caller_collected_before_pending_release() {
    let mut f = Fixture::new();
    let observed: Checked<usize> = async {
        f.ready().await?;
        f.wire.held.store(true, Ordering::Release);
        let c = f.command(Arc::new(AtomicBool::new(true)));
        seen(&f.wire.entered).await?;
        f.callers[c].abort();
        let joined = timeout(WAIT, &mut f.callers[c])
            .await
            .map_err(|e| e.to_string())?;
        if !joined.is_err_and(|e| e.is_cancelled()) {
            return Err("caller not cancelled".into());
        }
        // Remove the consumed handle: never repoll a completed JoinHandle.
        f.callers.remove(c);
        eprintln!("ESPHOME-COLLECT caller CancelledExpected before release");
        f.wire.release();
        sleep(Duration::from_millis(80)).await;
        Ok(lock(&f.wire.bytes).len())
    }
    .await;
    let cleanup = f.cleanup().await;
    assert!(cleanup.is_ok(), "FIXTURE INVALID {cleanup:?}");
    assert_eq!(observed.expect("valid observations"), 0);
}
#[tokio::test]
async fn esphome_order_busy_is_answered_while_writer_pending() {
    let mut f = Fixture::new();
    let observed: Checked<bool> = async {
        f.ready().await?;
        f.wire.held.store(true, Ordering::Release);
        f.command(Arc::new(AtomicBool::new(true)));
        seen(&f.wire.entered).await?;
        let c = f.command(Arc::new(AtomicBool::new(true)));
        sleep(Duration::from_millis(100)).await;
        Ok(f.callers[c].is_finished())
    }
    .await;
    let cleanup = f.cleanup().await;
    assert!(cleanup.is_ok(), "FIXTURE INVALID {cleanup:?}");
    assert!(
        observed.expect("valid observations"),
        "second caller must hear busy without waiting for TCP"
    );
}
#[tokio::test]
async fn esphome_order_stop_returns_with_writer_pending() {
    let mut f = Fixture::new();
    let observed: Checked<bool> = async {
        f.ready().await?;
        f.wire.held.store(true, Ordering::Release);
        f.command(Arc::new(AtomicBool::new(true)));
        seen(&f.wire.entered).await?;
        f.wire.stop.notify_one();
        sleep(Duration::from_millis(100)).await;
        Ok(f.wire.returned.load(Ordering::Acquire))
    }
    .await;
    let cleanup = f.cleanup().await;
    assert!(cleanup.is_ok(), "FIXTURE INVALID {cleanup:?}");
    assert!(
        observed.expect("valid observations"),
        "serve itself must finish before forced supervisor cancellation"
    );
}
#[tokio::test]
async fn esphome_order_push_is_applied_while_writer_pending() {
    let mut f = Fixture::new();
    let observed: Checked<bool> = async {
        f.ready().await?;
        f.wire.held.store(true, Ordering::Release);
        f.command(Arc::new(AtomicBool::new(true)));
        seen(&f.wire.entered).await?;
        let body = moli_net::proto::Writer::new()
            .fixed32(1, 7)
            .float(3, 0.5)
            .finish();
        f.push
            .send(Ok((api::MEDIA_PLAYER_STATE, body)))
            .await
            .map_err(|e| e.to_string())?;
        sleep(Duration::from_millis(100)).await;
        Ok(f.hub.snapshot().devices.iter().any(|d| {
            d.device.id == DeviceId::from("fixture:aabbccddeeff")
                && d.state
                    .get("volume")
                    .is_some_and(|s| s.value == Value::Float(50.0))
        }))
    }
    .await;
    let cleanup = f.cleanup().await;
    assert!(cleanup.is_ok(), "FIXTURE INVALID {cleanup:?}");
    assert!(observed.expect("valid observations"));
}
#[tokio::test]
async fn esphome_order_retains_credit_after_full_frame_before_flush() {
    let mut f = Fixture::new();
    let observed: Checked<(bool, bool)> = async {
        f.ready().await?;
        f.wire.flush_held.store(true, Ordering::Release);
        let a = f.command(Arc::new(AtomicBool::new(true)));
        seen(&f.wire.entered).await?;
        sleep(Duration::from_millis(100)).await;
        let b = f.command(Arc::new(AtomicBool::new(true)));
        sleep(Duration::from_millis(100)).await;
        Ok((f.callers[a].is_finished(), f.callers[b].is_finished()))
    }
    .await;
    let cleanup = f.cleanup().await;
    assert!(cleanup.is_ok(), "FIXTURE INVALID {cleanup:?}");
    assert_eq!(observed.expect("valid observations"), (true, true));
}
#[tokio::test]
async fn esphome_order_expired_pending_cannot_leave_after_release() {
    let mut f = Fixture::new();
    let observed: Checked<usize> = async {
        f.ready().await?;
        f.wire.held.store(true, Ordering::Release);
        f.command(Arc::new(AtomicBool::new(true)));
        seen(&f.wire.entered).await?;
        sleep(Duration::from_millis(5100)).await;
        f.wire.release();
        sleep(Duration::from_millis(80)).await;
        Ok(lock(&f.wire.bytes).len())
    }
    .await;
    let cleanup = f.cleanup().await;
    assert!(cleanup.is_ok(), "FIXTURE INVALID {cleanup:?}");
    assert_eq!(observed.expect("valid observations"), 0);
}
#[tokio::test]
async fn esphome_frame_cancelled_nonce_never_reused_on_live_socket() {
    for partial in [false, true] {
        let wire = Arc::new(Wire::default());
        wire.held.store(true, Ordering::Release);
        let (cipher, _) = ciphers();
        let mut tx = frame::Sender::new(
            Writer {
                wire: Arc::clone(&wire),
                partial,
            },
            cipher,
        );
        let timed = timeout(
            Duration::from_millis(20),
            tx.send(api::MEDIA_PLAYER_COMMAND, b"fixture"),
        )
        .await;
        let written = lock(&wire.bytes).len();
        wire.release();
        let next = tx.send(api::PING_REQUEST, &[]).await;
        assert!(timed.is_err());
        assert_eq!(written, usize::from(partial));
        assert!(
            next.is_err(),
            "a sealed interrupted frame burns the epoch even with zero bytes"
        );
        assert_eq!(
            lock(&wire.bytes).len(),
            written,
            "no frame appended to an interrupted epoch"
        );
    }
}

#[derive(Debug)]
struct Introducing(Config);
impl Driver for Introducing {
    fn kind(&self) -> &'static str {
        "esphome"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            // A cached device is genuinely registered in Hub while the next
            // native introduction is held. No fabricated CommandRequest.
            let hello = frame::ServerHello {
                name: "fixture".into(),
                mac: "aabbccddeeff".into(),
            };
            let id = ctx.device_id(&hello.mac);
            ctx.upsert_device(device(&id, ctx, &api::DeviceInfo::default(), &hello));
            let result = session(&self.0, ctx, &[42; 32], &mut Some(id)).await;
            ctx.cancelled().await;
            result
        })
    }
}
#[tokio::test]
async fn esphome_order_introduction_does_not_hold_cached_commands() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut config = config();
    config.port = listener.local_addr().unwrap().port();
    let accepted = Arc::new(Semaphore::new(0));
    let flag = Arc::clone(&accepted);
    let stop = CancellationToken::new();
    let server_stop = stop.clone();
    let mut peer = tokio::spawn(async move {
        let accepted =
            tokio::select! { ()=server_stop.cancelled()=>return, result=listener.accept()=>result };
        if let Ok((socket, _)) = accepted {
            flag.add_permits(1);
            server_stop.cancelled().await;
            drop(socket);
        }
    });
    let hub = Hub::new(HubOptions::default()).unwrap();
    let mut root = spawn_driver(
        &hub,
        InstanceId::from("fixture"),
        Arc::new(Introducing(config)),
        stop.clone(),
    );
    let mut caller = None;
    let observed: Checked<bool> = async {
        seen(&accepted).await?;
        let h = hub.clone();
        caller = Some(tokio::spawn(async move {
            h.command(
                &PointId::from("fixture:aabbccddeeff/volume"),
                Value::Int(25),
                Origin::Api,
                None,
            )
            .await
        }));
        sleep(Duration::from_millis(100)).await;
        Ok(caller.as_ref().is_some_and(JoinHandle::is_finished))
    }
    .await;
    stop.cancel();
    let root_join = timeout(WAIT, &mut root).await;
    if root_join.is_err() {
        root.abort();
        let _ = root.await;
    }
    let peer_join = timeout(WAIT, &mut peer).await;
    if peer_join.is_err() {
        peer.abort();
        let _ = peer.await;
    }
    let mut caller_valid = true;
    if let Some(mut caller) = caller {
        let cancelled = !caller.is_finished();
        if cancelled {
            caller.abort();
        }
        caller_valid = match timeout(WAIT, &mut caller).await {
            Ok(Ok(_)) => {
                eprintln!("ESPHOME-COLLECT intro caller Complete");
                true
            }
            Ok(Err(e)) if cancelled && e.is_cancelled() => {
                eprintln!("ESPHOME-COLLECT intro caller CancelledExpected");
                true
            }
            _ => false,
        };
    }
    assert!(
        matches!(root_join, Ok(Ok(()))) && matches!(peer_join, Ok(Ok(()))) && caller_valid,
        "FIXTURE INVALID intro cleanup"
    );
    eprintln!("ESPHOME-COLLECT intro supervisor/peer Complete");
    assert!(
        observed.expect("valid observations"),
        "held handshake must not hold cached command until Hub timeout"
    );
}
#[tokio::test]
async fn esphome_frame_complete_messages_keep_nonce_order() {
    let wire = Arc::new(Wire::default());
    let (send, receive) = ciphers();
    let mut tx = frame::Sender::new(
        Writer {
            wire: Arc::clone(&wire),
            partial: false,
        },
        send,
    );
    let first = tx.send(api::MEDIA_PLAYER_COMMAND, b"fixture-one").await;
    let second = tx.send(api::PING_REQUEST, b"fixture-two").await;
    let bytes = lock(&wire.bytes).clone();
    let mut rx = frame::Receiver::new(bytes.as_slice(), receive);
    let one = timeout(WAIT, rx.next()).await;
    let two = timeout(WAIT, rx.next()).await;
    assert!(first.is_ok() && second.is_ok());
    assert_eq!(
        one.unwrap().unwrap(),
        (api::MEDIA_PLAYER_COMMAND, b"fixture-one".to_vec())
    );
    assert_eq!(
        two.unwrap().unwrap(),
        (api::PING_REQUEST, b"fixture-two".to_vec())
    );
}

// F1: one owned, explicitly bounded publication pause. These are synthetic
// writer observations; no cipher/guard/frame behaviour is replaced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PublicationCase {
    Zero,
    Partial,
    TimelyFull,
}
#[derive(Debug)]
struct PublicationState {
    case: Option<PublicationCase>,
    blocked: bool,
    released: bool,
}
#[derive(Debug)]
struct PublicationGate {
    state: Mutex<PublicationState>,
    resume: Condvar,
    entered: Semaphore,
    expired: AtomicBool,
}
impl PublicationGate {
    fn new() -> Self {
        Self {
            state: Mutex::new(PublicationState {
                case: None,
                blocked: false,
                released: true,
            }),
            resume: Condvar::new(),
            entered: Semaphore::new(0),
            expired: AtomicBool::new(false),
        }
    }
    fn arm(&self, case: PublicationCase) {
        *lock(&self.state) = PublicationState {
            case: Some(case),
            blocked: false,
            released: false,
        };
    }
    fn write_limit(&self) -> Option<usize> {
        lock(&self.state).case.map(|case| match case {
            PublicationCase::Zero => 0,
            PublicationCase::Partial => 1,
            PublicationCase::TimelyFull => usize::MAX,
        })
    }
    fn pause(&self, after: bool) {
        let mut state = lock(&self.state);
        if state
            .case
            .is_none_or(|case| (case == PublicationCase::TimelyFull) != after)
        {
            return;
        }
        state.case = None;
        state.blocked = true;
        self.entered.add_permits(1);
        let limit = std::time::Instant::now() + Duration::from_secs(8);
        while !state.released {
            let remaining = limit.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                self.expired.store(true, Ordering::Release);
                state.released = true;
                break;
            }
            state = self
                .resume
                .wait_timeout(state, remaining)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
        state.blocked = false;
    }
    fn release(&self) {
        lock(&self.state).released = true;
        self.resume.notify_all();
    }
    fn blocked(&self) -> bool {
        lock(&self.state).blocked
    }
}
impl frame::PublicationObserver for Wire {
    fn before_write(&self, kind: u16) {
        self.current_frame_kind.store(kind, Ordering::Release);
    }
    fn before_progress(&self, kind: u16, written: usize) {
        if kind == api::MEDIA_PLAYER_COMMAND {
            // Inner writer already returned these real synthetic bytes. This
            // independent observer is deliberately NOT Progress's publication.
            self.actual_business_bytes
                .fetch_add(written, Ordering::AcqRel);
            self.publication.pause(false);
        }
    }
    fn after_progress(&self, kind: u16) {
        if kind == api::MEDIA_PLAYER_COMMAND {
            self.publication.pause(true);
        }
    }
}
impl Wire {
    pub(super) fn command_deadline(&self, at: std::time::Instant) {
        *lock(&self.deadline) = Some(at);
    }
    pub(super) fn owner_tick(&self, orders: &orders::Orders) {
        if !self.publication.blocked() || lock(&self.owner_view).is_some() {
            return;
        }
        let Some(deadline) = *lock(&self.deadline) else {
            return;
        };
        let by = deadline
            .checked_sub(moli_runtime::orders::REPLY_MARGIN)
            .unwrap_or(deadline);
        if std::time::Instant::now() < by {
            return;
        }
        let (credit, request) = orders.test_ownership();
        *lock(&self.owner_view) = Some((credit, request, std::time::Instant::now() < deadline));
        self.owner_at_r.add_permits(1);
    }
    pub(super) fn owner_closed(&self, orders: &orders::Orders) {
        *lock(&self.closed_view) = Some(orders.test_ownership());
    }
}
impl Fixture {
    async fn answer(&mut self, at: usize) -> Checked<Result<(), CommandError>> {
        let joined = timeout(WAIT, &mut self.callers[at])
            .await
            .map_err(|e| e.to_string())?;
        self.callers.remove(at);
        match joined {
            Ok(result) => {
                eprintln!("ESPHOME-COLLECT F1 caller Complete");
                Ok(result)
            }
            Err(error) => Err(format!("unexpected F1 caller JoinError {error}")),
        }
    }
}
fn outcome(result: Result<(), CommandError>) -> Checked<String> {
    match result {
        Ok(()) => Ok("acquired".into()),
        Err(CommandError::Driver(reason))
            if reason == moli_i18n::tr!("pilotes.ordres.non_envoye") =>
        {
            Ok("zero".into())
        }
        Err(CommandError::Driver(reason))
            if reason == moli_i18n::tr!("pilotes.ordres.sans_reponse") =>
        {
            Ok("uncertain".into())
        }
        other => Err(format!(
            "unexpected F1 result, deadline/fixture validity must be reviewed: {other:?}"
        )),
    }
}
#[derive(Debug)]
struct PublicationObservation {
    case: PublicationCase,
    at_r: (bool, bool, bool),
    early_result: Option<String>,
    final_result: String,
    written_before_release: usize,
    written_after_collection: usize,
    writer_dropped: bool,
    final_ownership: Option<(bool, bool)>,
}

// Run this one case alone (--test-threads=1): two Tokio workers exercise owner
// and synchronous writer poll independently. The old27 stay in their own phase.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn f1_publication_gap_keeps_request_and_credit_until_terminal() {
    let mut observations = Vec::new();
    for case in [
        PublicationCase::Zero,
        PublicationCase::Partial,
        PublicationCase::TimelyFull,
    ] {
        let mut f = Fixture::new();
        let observed: Checked<PublicationObservation> = async {
            f.ready().await?;
            f.wire.publication.arm(case);
            let caller = f.command(Arc::new(AtomicBool::new(true)));
            seen(&f.wire.publication.entered).await?;
            let deadline = (*lock(&f.wire.deadline)).ok_or("F1 real command deadline absent")?;
            let by = deadline
                .checked_sub(moli_runtime::orders::REPLY_MARGIN)
                .unwrap_or(deadline);
            // Exact request boundary, not a sleep chosen to manufacture a race.
            tokio::time::sleep_until(Instant::from_std(by)).await;
            seen(&f.wire.owner_at_r).await?;
            let at_r = (*lock(&f.wire.owner_view)).ok_or("F1 owner R observation absent")?;
            if !at_r.2 || !f.wire.publication.blocked() {
                return Err("F1 publication/R-D budget invalid".into());
            }
            let early_result = if at_r.1 {
                None
            } else {
                Some(outcome(f.answer(caller).await?)?)
            };
            let written_before_release = f.wire.actual_business_bytes.load(Ordering::Acquire);
            f.wire.publication.release();
            f.wire.stop.notify_one();
            wait(|| f.wire.returned.load(Ordering::Acquire)).await?;
            let final_result = match &early_result {
                Some(result) => result.clone(),
                None => outcome(f.answer(caller).await?)?,
            };
            if f.wire.publication.expired.load(Ordering::Acquire) {
                return Err("F1 publication watchdog expired".into());
            }
            Ok(PublicationObservation {
                case,
                at_r,
                early_result,
                final_result,
                written_before_release,
                written_after_collection: f.wire.actual_business_bytes.load(Ordering::Acquire),
                writer_dropped: f.wire.writer_dropped.load(Ordering::Acquire),
                final_ownership: *lock(&f.wire.closed_view),
            })
        }
        .await;
        // Always release the synchronous observer and collect every owner/caller
        // before either fixture or business assertions can end this test.
        let cleanup = f.cleanup().await;
        assert!(cleanup.is_ok(), "FIXTURE INVALID F1 collection {cleanup:?}");
        observations.push(observed.expect("FIXTURE INVALID F1 observations"));
    }
    // Persist every observed Result/ownership tuple before a first business
    // failure can prevent the later subcase assertions from being reached.
    eprintln!("ESPHOME-F1-OBS {observations:?}");
    for observed in observations {
        assert!(
            observed.at_r.0,
            "credit must remain while writer is not terminal"
        );
        assert!(
            observed.writer_dropped,
            "writer must be destroyed after actual collection"
        );
        assert_eq!(observed.final_ownership, Some((false, false)));
        assert_eq!(
            observed.written_before_release, observed.written_after_collection,
            "retirement may not add business bytes or replay after the held poll"
        );
        match observed.case {
            PublicationCase::Zero => {
                assert!(
                    observed.at_r.1,
                    "real request must survive the nonterminal zero snapshot"
                );
                assert_eq!(observed.early_result, None);
                assert_eq!(observed.final_result, "zero");
                assert_eq!(observed.written_after_collection, 0);
            }
            PublicationCase::Partial => {
                assert!(
                    observed.at_r.1,
                    "real request must survive hidden actual bytes"
                );
                assert_eq!(observed.early_result, None);
                assert_eq!(observed.final_result, "uncertain");
                assert_eq!(observed.written_after_collection, 1);
            }
            PublicationCase::TimelyFull => {
                assert_eq!(observed.early_result.as_deref(), Some("acquired"));
                assert_eq!(observed.final_result, "acquired");
                assert!(observed.written_before_release > 1);
                // Technical PING/DISCONNECT frames remain allowed; the observer
                // counts only actual bytes of this one media command.
            }
        }
    }
}
