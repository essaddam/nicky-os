//! Duplex Remote and real Hub, with all parent work owned by the serving loop.
use super::*;
use moli_androidtv::proto::{Writer, parse};
use moli_core::{InstanceId, Origin, PointId};
use moli_runtime::{CommandError, CommandPermit, Driver, Hub, HubOptions, spawn_driver};
use std::pin::Pin;
use std::sync::{Mutex as StdMutex, atomic::AtomicUsize};
use std::task::{Context, Poll, Waker};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _, ReadBuf};
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;
use tokio::time::timeout;

pub(super) struct BeforePacket {
    pub entered: Semaphore,
    pub release: Semaphore,
    pub prior_effect: AtomicBool,
}
impl BeforePacket {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            entered: Semaphore::new(0),
            release: Semaphore::new(0),
            prior_effect: AtomicBool::new(false),
        })
    }
}
struct Gate {
    remaining: AtomicUsize,
    bytes: AtomicUsize,
    entered: Semaphore,
    waker: StdMutex<Option<Waker>>,
}
impl Gate {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            remaining: AtomicUsize::new(usize::MAX),
            bytes: AtomicUsize::new(0),
            entered: Semaphore::new(0),
            waker: StdMutex::new(None),
        })
    }
    fn hold(&self) {
        self.remaining.store(0, Ordering::Release);
    }
    fn release(&self) {
        self.remaining.store(usize::MAX, Ordering::Release);
        if let Some(w) = self.waker.lock().unwrap().take() {
            w.wake();
        }
    }
}
struct Gated {
    stream: tokio::io::DuplexStream,
    gate: Arc<Gate>,
}
impl AsyncRead for Gated {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(cx, buf)
    }
}
impl AsyncWrite for Gated {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        if self.gate.remaining.load(Ordering::Acquire) == 0 {
            *self.gate.waker.lock().unwrap() = Some(cx.waker().clone());
            self.gate.entered.add_permits(1);
            return Poll::Pending;
        }
        let answer = Pin::new(&mut self.stream).poll_write(cx, bytes);
        if let Poll::Ready(Ok(count)) = answer {
            self.gate.bytes.fetch_add(count, Ordering::AcqRel);
            if self.gate.remaining.load(Ordering::Acquire) != usize::MAX {
                self.gate.remaining.fetch_sub(1, Ordering::AcqRel);
            }
        }
        answer
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}
async fn frame(stream: &mut tokio::io::DuplexStream) -> Vec<u8> {
    timeout(Duration::from_secs(2), async {
        let mut len = 0usize;
        let mut shift = 0;
        loop {
            let byte = stream.read_u8().await.unwrap();
            len |= usize::from(byte & 127) << shift;
            if byte & 128 == 0 {
                break;
            }
            shift += 7;
            assert!(shift < 28);
        }
        assert!(len < 65536);
        let mut bytes = vec![0; len];
        stream.read_exact(&mut bytes).await.unwrap();
        bytes
    })
    .await
    .expect("frame not delivered")
}
async fn send(stream: &mut tokio::io::DuplexStream, body: Vec<u8>) {
    let mut packet = Vec::new();
    moli_androidtv::proto::varint(body.len() as u64, &mut packet);
    packet.extend(body);
    stream.write_all(&packet).await.unwrap();
}
async fn barrier(gate: &Semaphore) {
    timeout(Duration::from_secs(2), gate.acquire())
        .await
        .unwrap()
        .unwrap()
        .forget();
}
async fn wait(condition: impl Fn() -> bool) {
    timeout(Duration::from_secs(2), async {
        while !condition() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}
struct Synthetic {
    parts: StdMutex<Option<(Android, mpsc::Receiver<Up>)>>,
    environment: StdMutex<Option<(crate::Config, crate::Tv)>>,
    stop: Arc<Notify>,
    returned: Arc<AtomicBool>,
}
impl Driver for Synthetic {
    fn kind(&self) -> &'static str {
        "philips"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let parts = self.parts.lock().unwrap().take();
            let Some((android, ups)) = parts else {
                ctx.cancelled().await;
                return Ok(());
            };
            let default_config = crate::Config {
                host: "fixture.invalid".into(),
                mac: None,
                api_version: 6,
                wake: None,
            };
            let default_tv = crate::Tv {
                http: moli_net::PinnedHttps::new("fixture.invalid", 1926, Some("00".repeat(32)))
                    .unwrap(),
                api: 6,
                username: "fixture".into(),
                password: "fixture".into(),
                auth: tokio::sync::Mutex::new((None, 0)),
                synthetic: None,
            };
            let environment = { self.environment.lock().unwrap().take() };
            let (config, tv) = environment.unwrap_or((default_config, default_tv));
            let id = ctx.device_id("fixture");
            let result = crate::orders::serve(
                &config,
                ctx,
                tv,
                &id,
                "Synthetic TV",
                Some(android),
                ups,
                false,
                Some(Arc::clone(&self.stop)),
            )
            .await;
            self.returned.store(true, Ordering::Release);
            result
        })
    }
}
struct Fixture {
    hub: Hub,
    wake: Option<crate::order_tests::CompositeWire>,
    peer: tokio::io::DuplexStream,
    gate: Arc<Gate>,
    state: Arc<RemoteState>,
    stop: Arc<Notify>,
    returned: Arc<AtomicBool>,
    connections: mpsc::Sender<Box<dyn RemoteStream>>,
    nudge: Arc<Notify>,
    up: mpsc::Sender<Up>,
    driver: JoinHandle<()>,
    cancel: Option<Box<dyn FnOnce() + Send>>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
        self.driver.abort();
    }
}
impl Fixture {
    async fn new(budget: Duration, ready: bool) -> Self {
        Self::build(budget, ready, None).await
    }
    async fn build(
        budget: Duration,
        ready: bool,
        pin: Option<BoxFuture<'static, (u64, bool)>>,
    ) -> Self {
        Self::build_mode(budget, ready, pin, None).await
    }
    async fn waking(budget: Duration, hold_on: bool) -> Self {
        let wake = crate::order_tests::CompositeWire::start().await;
        if hold_on {
            wake.hold_on_response().await;
        }
        Self::build_mode(budget, true, None, Some(wake)).await
    }
    async fn build_mode(
        budget: Duration,
        ready: bool,
        pin: Option<BoxFuture<'static, (u64, bool)>>,
        wake: Option<crate::order_tests::CompositeWire>,
    ) -> Self {
        let (stream, peer) = tokio::io::duplex(4096);
        let gate = Gate::new();
        let (connections, streams) = mpsc::channel::<Box<dyn RemoteStream>>(2);
        connections
            .try_send(Box::new(Gated {
                stream,
                gate: Arc::clone(&gate),
            }))
            .ok()
            .unwrap();
        let streams = Arc::new(tokio::sync::Mutex::new(streams));
        let connect: Connector = Arc::new(move || {
            let streams = Arc::clone(&streams);
            Box::pin(async move {
                streams
                    .lock()
                    .await
                    .recv()
                    .await
                    .context("synthetic connect closed")
            })
        });
        let (up, ups) = mpsc::channel(32);
        let mut remote = connected_side(PinnedTls::new(None).unwrap(), up.clone(), true, connect);
        remote.pin_probe = pin;
        let state = Arc::clone(&remote.state);
        let nudge = Arc::clone(&remote.nudge);
        let android = Android {
            remote: Some(remote),
            cast: None,
            playing: None,
            line: OrderLine::new(4),
            sending_deadline: None,
            tv_was_online: true,
            nudged: None,
        };
        let stop = Arc::new(Notify::new());
        let returned = Arc::new(AtomicBool::new(false));
        let hub = Hub::new(HubOptions {
            command_timeout: budget,
            ..HubOptions::default()
        })
        .unwrap();
        let cancellation = <_>::default();
        let driver = spawn_driver(
            &hub,
            InstanceId::from("tv"),
            Arc::new(Synthetic {
                parts: StdMutex::new(Some((android, ups))),
                environment: StdMutex::new(
                    wake.as_ref().map(|wake| (wake.config.clone(), wake.tv())),
                ),
                stop: Arc::clone(&stop),
                returned: Arc::clone(&returned),
            }),
            Clone::clone(&cancellation),
        );
        let mut f = Self {
            hub,
            wake,
            peer,
            gate,
            state,
            stop,
            returned,
            connections,
            nudge,
            up,
            driver,
            cancel: Some(Box::new(move || cancellation.cancel())),
        };
        wait(|| f.hub.device(&"tv:fixture".into()).is_some()).await;
        if ready {
            f.ready().await;
        }
        f
    }
    async fn ready(&mut self) {
        send(
            &mut self.peer,
            Writer::new().msg(1, Writer::new().uint(1, 639)).finish(),
        )
        .await;
        assert!(parse(&frame(&mut self.peer).await).unwrap().has(1));
        send(
            &mut self.peer,
            Writer::new().msg(2, Writer::new().uint(1, 639)).finish(),
        )
        .await;
        assert!(parse(&frame(&mut self.peer).await).unwrap().has(2));
        wait(|| self.state.ready.load(Ordering::Acquire)).await;
        // Parent published Ready; no producer emits a synthetic App observation.
    }
    fn call(&self, key: &str, value: &str) -> JoinHandle<Result<(), CommandError>> {
        self.guarded(key, value, None)
    }
    fn guarded(
        &self,
        key: &str,
        value: &str,
        live: Option<Arc<AtomicBool>>,
    ) -> JoinHandle<Result<(), CommandError>> {
        let hub = self.hub.clone();
        let point = PointId::from(format!("tv:fixture/{key}"));
        let value = Value::Text(value.into());
        tokio::spawn(async move {
            hub.command_with_permit(
                &point,
                value,
                Origin::Ui,
                None,
                None,
                CommandPermit::new(move |_| {
                    live.as_ref()
                        .is_none_or(|flag| flag.load(Ordering::Acquire))
                }),
            )
            .await
        })
    }
    async fn normal(mut self) {
        self.stop.notify_one();
        wait(|| self.returned.load(Ordering::Acquire)).await;
        self.cancel.take().unwrap()();
        timeout(Duration::from_secs(1), &mut self.driver)
            .await
            .unwrap()
            .unwrap();
        let mut byte = [0];
        assert_eq!(
            timeout(Duration::from_secs(1), self.peer.read(&mut byte))
                .await
                .unwrap()
                .unwrap(),
            0
        );
        if let Some(wake) = self.wake.take() {
            wake.close().await;
        }
    }
    async fn forced(mut self) {
        self.cancel.take().unwrap()();
        timeout(Duration::from_secs(1), &mut self.driver)
            .await
            .unwrap()
            .unwrap();
        assert!(
            !self.returned.load(Ordering::Acquire),
            "supervisor Drop must not be called a normal join"
        );
        let mut byte = [0];
        assert_eq!(
            timeout(Duration::from_secs(1), self.peer.read(&mut byte))
                .await
                .unwrap()
                .unwrap(),
            0
        );
        if let Some(wake) = self.wake.take() {
            wake.close().await;
        }
    }
    async fn refusal(&mut self, link: &str) {
        send(
            &mut self.peer,
            Writer::new()
                .msg(
                    3,
                    Writer::new()
                        .uint(1, 1)
                        .msg(2, Writer::new().msg(90, Writer::new().str(1, link))),
                )
                .finish(),
        )
        .await;
    }
}

#[tokio::test]
async fn unavailable_launch_is_refused_without_a_deferred_intention() {
    let mut f = Fixture::new(Duration::from_secs(5), false).await;
    assert!(f.call("app", "YouTube").await.unwrap().is_err());
    f.ready().await;
    assert!(
        timeout(Duration::from_millis(50), f.peer.read_u8())
            .await
            .is_err()
    );
    f.normal().await;
}
#[tokio::test]
async fn settle_cannot_start_at_queue_admission_before_delivery() {
    let f = Fixture::new(Duration::from_secs(5), true).await;
    f.gate.hold();
    let call = f.call("app", "YouTube");
    barrier(&f.gate.entered).await;
    tokio::time::sleep(SETTLE + Duration::from_millis(30)).await;
    assert!(!call.is_finished(), "no settle before Delivery::Sent");
    f.gate.release();
    assert!(call.await.unwrap().is_ok());
    // Drain the single launch packet before checking normal EOF.
    let mut f = f;
    let bytes = frame(&mut f.peer).await;
    assert!(parse(&bytes).unwrap().has(90));
    f.normal().await;
}
#[tokio::test]
async fn refusal_must_match_the_exact_decoded_app_link() {
    let mut f = Fixture::new(Duration::from_secs(5), true).await;
    let call = f.call("app", "YouTube");
    let bytes = frame(&mut f.peer).await;
    let link = parse(&bytes)
        .unwrap()
        .msg(90)
        .unwrap()
        .str(1)
        .unwrap()
        .to_owned();
    f.refusal(&format!("{link}/unrelated")).await;
    assert!(
        timeout(Duration::from_millis(100), f.peer.read_u8())
            .await
            .is_err()
    );
    f.refusal(&link).await;
    let bytes = frame(&mut f.peer).await;
    let next = parse(&bytes)
        .unwrap()
        .msg(90)
        .unwrap()
        .str(1)
        .unwrap()
        .to_owned();
    assert_ne!(next, link);
    f.refusal(&next).await;
    assert!(call.await.unwrap().is_err());
    f.normal().await;
}
#[tokio::test]
async fn a_second_admission_does_not_fake_the_first_result() {
    let mut f = Fixture::new(Duration::from_secs(5), true).await;
    f.gate.hold();
    let first = f.call("text", "first");
    barrier(&f.gate.entered).await;
    let second = f.call("text", "second");
    wait(|| f.state.admitted.load(Ordering::Acquire) == 2).await;
    assert!(!first.is_finished());
    f.gate.release();
    let one = frame(&mut f.peer).await;
    let two = frame(&mut f.peer).await;
    assert_ne!(one, two);
    assert!(first.await.unwrap().is_ok());
    assert!(second.await.unwrap().is_ok());
    f.normal().await;
}
#[tokio::test]
async fn revocation_after_pending_prevents_bytes_and_preserves_uncertainty() {
    let f = Fixture::new(Duration::from_secs(5), true).await;
    f.gate.hold();
    let before = f.gate.bytes.load(Ordering::Acquire);
    let live = Arc::new(AtomicBool::new(true));
    let call = f.guarded("text", "held", Some(Arc::clone(&live)));
    barrier(&f.gate.entered).await;
    live.store(false, Ordering::Release);
    f.gate.release();
    let answer = call.await.unwrap().unwrap_err().to_string();
    assert_eq!(f.gate.bytes.load(Ordering::Acquire), before);
    assert!(
        !answer.contains("ordre non envoyé"),
        "hook already marked conservatively: {answer}"
    );
    f.normal().await;
}
#[tokio::test]
async fn text_then_enter_is_one_logical_order_and_partial_failure_never_replays_text() {
    let mut f = Fixture::new(Duration::from_secs(5), true).await;
    f.gate.remaining.store(1, Ordering::Release);
    let live = Arc::new(AtomicBool::new(true));
    let call = f.guarded("text", "query\n", Some(Arc::clone(&live)));
    let text = frame(&mut f.peer).await;
    assert!(parse(&text).unwrap().has(21));
    barrier(&f.gate.entered).await;
    live.store(false, Ordering::Release);
    f.gate.release();
    let answer = call.await.unwrap().unwrap_err().to_string();
    assert!(!answer.contains("ordre non envoyé"));
    assert!(
        timeout(Duration::from_millis(100), f.peer.read_u8())
            .await
            .is_err()
    );
    f.normal().await;
}
#[tokio::test]
async fn normal_remote_shutdown_closes_the_tracked_session() {
    Fixture::new(Duration::from_secs(5), true)
        .await
        .normal()
        .await;
}
#[tokio::test]
async fn forced_supervisor_drop_is_reported_separately_from_normal_close() {
    Fixture::new(Duration::from_secs(5), true)
        .await
        .forced()
        .await;
}

#[tokio::test]
async fn four_logical_remote_requests_include_text_enter_and_refuse_saturation() {
    let mut f = Fixture::new(Duration::from_secs(5), true).await;
    f.gate.hold();
    let mut calls = Vec::new();
    for (n, text) in ["first\n", "second", "third", "fourth"]
        .into_iter()
        .enumerate()
    {
        calls.push(f.call("text", text));
        wait(|| f.state.admitted.load(Ordering::Acquire) == n + 1).await;
    }
    assert!(
        timeout(Duration::from_millis(250), f.call("text", "fifth"))
            .await
            .unwrap()
            .unwrap()
            .is_err()
    );
    assert!(!calls[0].is_finished());
    f.gate.release();
    let one = frame(&mut f.peer).await;
    let enter = frame(&mut f.peer).await;
    let two = frame(&mut f.peer).await;
    let text = |bytes: &[u8]| {
        parse(bytes)
            .unwrap()
            .msg(21)
            .unwrap()
            .msg(3)
            .unwrap()
            .msg(2)
            .unwrap()
            .str(3)
            .unwrap()
            .to_owned()
    };
    assert_eq!(text(&one), "first");
    assert_eq!(parse(&enter).unwrap().msg(10).unwrap().uint(1), Some(66));
    assert_eq!(text(&two), "second");
    assert_eq!(text(&frame(&mut f.peer).await), "third");
    assert_eq!(text(&frame(&mut f.peer).await), "fourth");
    for call in calls {
        assert!(call.await.unwrap().is_ok());
    }
    f.normal().await;
}
#[tokio::test]
async fn generation_loss_after_pending_prevents_the_old_request_from_writing() {
    let f = Fixture::new(Duration::from_secs(5), true).await;
    f.gate.hold();
    let before = f.gate.bytes.load(Ordering::Acquire);
    let call = f.call("text", "old session");
    barrier(&f.gate.entered).await;
    f.state.invalidate();
    f.gate.release();
    assert!(call.await.unwrap().is_err());
    assert_eq!(f.gate.bytes.load(Ordering::Acquire), before);
    f.normal().await;
}
#[tokio::test]
async fn expiration_during_pending_write_is_served_before_hub_timeout() {
    let f = Fixture::new(Duration::from_secs(2), true).await;
    f.gate.hold();
    let before = f.gate.bytes.load(Ordering::Acquire);
    let call = f.call("text", "late");
    barrier(&f.gate.entered).await;
    let result = timeout(Duration::from_millis(1800), call)
        .await
        .unwrap()
        .unwrap();
    assert!(result.is_err());
    f.gate.release();
    assert_eq!(f.gate.bytes.load(Ordering::Acquire), before);
    f.normal().await;
}
#[tokio::test]
async fn abandon_during_pending_write_cannot_emit_when_readiness_returns() {
    let f = Fixture::new(Duration::from_secs(5), true).await;
    f.gate.hold();
    let before = f.gate.bytes.load(Ordering::Acquire);
    let call = f.call("text", "left");
    barrier(&f.gate.entered).await;
    call.abort();
    assert!(call.await.unwrap_err().is_cancelled());
    f.gate.release();
    let next = f.call("text", "new");
    assert!(next.await.unwrap().is_ok());
    let mut f = f;
    let bytes = frame(&mut f.peer).await;
    assert!(parse(&bytes).unwrap().has(21));
    assert!(f.gate.bytes.load(Ordering::Acquire) > before);
    assert!(
        timeout(Duration::from_millis(50), f.peer.read_u8())
            .await
            .is_err()
    );
    f.normal().await;
}
#[tokio::test]
async fn reconnect_never_reinjects_a_previously_sent_launch_or_stale_app_event() {
    let mut f = Fixture::new(Duration::from_secs(5), true).await;
    let call = f.call("app", "YouTube");
    let _ = frame(&mut f.peer).await;
    let epoch = f.state.epoch.load(Ordering::Acquire);
    let (stream, peer) = tokio::io::duplex(4096);
    let old = std::mem::replace(&mut f.peer, peer);
    drop(old);
    wait(|| !f.state.ready.load(Ordering::Acquire)).await;
    assert!(call.await.unwrap().is_err());
    assert!(f.call("app", "YouTube").await.unwrap().is_err());
    f.connections
        .send(Box::new(Gated {
            stream,
            gate: Arc::clone(&f.gate),
        }))
        .await
        .ok()
        .unwrap();
    f.nudge.notify_one();
    f.ready().await;
    f.up.send(Up::Remote(epoch, remote::Event::App("stale.app".into())))
        .await
        .unwrap();
    assert!(
        timeout(Duration::from_millis(80), f.peer.read_u8())
            .await
            .is_err()
    );
    assert!(
        f.hub
            .state(&PointId::from("tv:fixture/app"))
            .is_none_or(|s| s.value != Value::Text("stale.app".into()))
    );
    let new = f.call("text", "new request");
    let _ = frame(&mut f.peer).await;
    assert!(new.await.unwrap().is_ok());
    f.normal().await;
}
#[tokio::test]
async fn normal_close_while_connect_is_pending_stops_reconnection_without_a_reader() {
    let mut f = Fixture::new(Duration::from_secs(5), true).await;
    let (_, replacement) = tokio::io::duplex(1);
    drop(std::mem::replace(&mut f.peer, replacement));
    wait(|| !f.state.ready.load(Ordering::Acquire)).await;
    f.nudge.notify_one();
    f.stop.notify_one();
    wait(|| f.returned.load(Ordering::Acquire)).await;
    f.cancel.take().unwrap()();
    timeout(Duration::from_secs(1), &mut f.driver)
        .await
        .unwrap()
        .unwrap();
    assert!(f.state.closed.load(Ordering::Acquire));
}
#[tokio::test]
async fn normal_close_while_writer_waits_collects_the_bounded_result_and_session() {
    let f = Fixture::new(Duration::from_secs(2), true).await;
    f.gate.hold();
    let call = f.call("text", "stop while pending");
    barrier(&f.gate.entered).await;
    f.stop.notify_one();
    assert!(call.await.unwrap().is_err());
    f.normal().await;
}

#[tokio::test]
async fn a_pending_pin_store_future_never_blocks_admission_and_is_owned_on_close() {
    struct Dropped(Arc<AtomicBool>);
    impl Drop for Dropped {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }
    let entered = Arc::new(Semaphore::new(0));
    let start = Arc::clone(&entered);
    let dropped = Arc::new(AtomicBool::new(false));
    let marker = Dropped(Arc::clone(&dropped));
    let probe = Box::pin(async move {
        let _marker = marker;
        start.add_permits(1);
        std::future::pending::<(u64, bool)>().await
    });
    let mut f = Fixture::build(Duration::from_secs(5), true, Some(probe)).await;
    barrier(&entered).await;
    let call = f.call("text", "while vault waits");
    let _ = frame(&mut f.peer).await;
    assert!(call.await.unwrap().is_ok());
    assert!(!dropped.load(Ordering::Acquire));
    f.normal().await;
    assert!(dropped.load(Ordering::Acquire));
}
#[tokio::test]
async fn a_partial_text_failure_after_caller_departure_is_retained_as_a_notice() {
    let mut f = Fixture::new(Duration::from_secs(5), true).await;
    let mut notices = f.hub.subscribe();
    f.gate.remaining.store(1, Ordering::Release);
    let call = f.call("text", "partial\n");
    let _ = frame(&mut f.peer).await;
    barrier(&f.gate.entered).await;
    call.abort();
    assert!(call.await.unwrap_err().is_cancelled());
    f.gate.release();
    timeout(Duration::from_secs(1), async {
        loop {
            if matches!(
                notices.recv().await.unwrap(),
                moli_core::Event::Notice { .. }
            ) {
                break;
            }
        }
    })
    .await
    .unwrap();
    assert!(
        timeout(Duration::from_millis(60), f.peer.read_u8())
            .await
            .is_err()
    );
    f.normal().await;
}
#[tokio::test]
async fn silence_after_sent_is_not_published_as_an_app_observation() {
    let mut f = Fixture::new(Duration::from_secs(5), true).await;
    let call = f.call("app", "YouTube");
    let _ = frame(&mut f.peer).await;
    assert!(call.await.unwrap().is_ok());
    assert!(f.hub.state(&PointId::from("tv:fixture/app")).is_none());
    send(
        &mut f.peer,
        Writer::new()
            .msg(
                20,
                Writer::new().msg(1, Writer::new().str(12, "com.google.android.youtube.tv")),
            )
            .finish(),
    )
    .await;
    wait(|| {
        f.hub
            .state(&PointId::from("tv:fixture/app"))
            .is_some_and(|s| s.value == Value::Text("com.google.android.youtube.tv".into()))
    })
    .await;
    f.normal().await;
}
#[tokio::test]
async fn normal_parent_close_drains_blocked_event_forwarding_and_awaits_the_reader() {
    let (stream, mut peer) = tokio::io::duplex(4096);
    let stream = Arc::new(StdMutex::new(Some(stream)));
    let connect: Connector = Arc::new(move || {
        let stream = stream.lock().unwrap().take().unwrap();
        Box::pin(async move { Ok(Box::new(stream) as Box<dyn RemoteStream>) })
    });
    let (up, _unread) = mpsc::channel(1);
    let mut side = connected_side(PinnedTls::new(None).unwrap(), up, true, connect);
    let mut events = side.events.subscribe();
    let parent = tokio::spawn(side.parent.take().unwrap());
    send(
        &mut peer,
        Writer::new().msg(1, Writer::new().uint(1, 639)).finish(),
    )
    .await;
    let _ = frame(&mut peer).await;
    send(
        &mut peer,
        Writer::new().msg(2, Writer::new().uint(1, 639)).finish(),
    )
    .await;
    let _ = frame(&mut peer).await;
    while !matches!(events.recv().await.unwrap().event, remote::Event::Ready) {}
    // Ready occupies the only upstream slot; App blocks publication to it.
    send(
        &mut peer,
        Writer::new()
            .msg(
                20,
                Writer::new().msg(1, Writer::new().str(12, "fixture.app")),
            )
            .finish(),
    )
    .await;
    assert!(matches!(
        events.recv().await.unwrap().event,
        remote::Event::App(_)
    ));
    side.state.close();
    drop(side);
    timeout(Duration::from_secs(1), parent)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        timeout(Duration::from_secs(1), peer.read_u8())
            .await
            .unwrap()
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::UnexpectedEof
    );
}

#[tokio::test]
async fn an_uncorrelated_refusal_is_uncertain_without_any_alternate_link() {
    let mut f = Fixture::new(Duration::from_secs(5), true).await;
    let call = f.call("app", "YouTube");
    let _ = frame(&mut f.peer).await;
    send(
        &mut f.peer,
        Writer::new().msg(3, Writer::new().uint(1, 1)).finish(),
    )
    .await;
    let answer = call.await.unwrap().unwrap_err().to_string();
    assert!(!answer.contains("ordre non envoyé"));
    assert!(
        timeout(Duration::from_millis(80), f.peer.read_u8())
            .await
            .is_err()
    );
    f.normal().await;
}

fn partial(answer: &Result<(), CommandError>) {
    let error = answer.as_ref().unwrap_err().to_string();
    assert!(
        error.contains("peut-être"),
        "a composite which emitted WoL must retain its partial outcome: {error}"
    );
    assert!(!error.contains("ordre non envoyé"));
}
#[tokio::test]
async fn r1_wol_effect_survives_remote_generation_rejection_before_its_first_hook() {
    let f = Fixture::waking(Duration::from_secs(5), false).await;
    let held = BeforePacket::new();
    *f.state.before_packet.lock().unwrap() = Some(Arc::clone(&held));
    let before = f.gate.bytes.load(Ordering::Acquire);
    let call = f.call("app", "YouTube");
    barrier(&held.entered).await;
    wait(|| f.wake.as_ref().unwrap().packets() == 12).await;
    assert_eq!(f.wake.as_ref().unwrap().on_count(), 1);
    f.state.invalidate();
    held.release.add_permits(1);
    partial(&call.await.unwrap());
    assert!(
        held.prior_effect.load(Ordering::Acquire),
        "first-phase permit must be continued, never recreated"
    );
    assert_eq!(f.gate.bytes.load(Ordering::Acquire), before);
    assert_eq!(f.wake.as_ref().unwrap().packets(), 12);
    assert_eq!(f.wake.as_ref().unwrap().on_count(), 1);
    f.normal().await;
}
#[tokio::test]
async fn r1_wol_effect_survives_automatic_remote_queue_expiration() {
    let f = Fixture::waking(Duration::from_secs(3), false).await;
    f.gate.hold();
    let first = f.call("text", "hold remote");
    barrier(&f.gate.entered).await;
    let app = f.call("app", "YouTube");
    wait(|| f.state.admitted.load(Ordering::Acquire) == 2).await;
    wait(|| f.wake.as_ref().unwrap().packets() == 12).await;
    assert_eq!(f.wake.as_ref().unwrap().on_count(), 1);
    partial(&app.await.unwrap());
    first.abort();
    assert!(first.await.unwrap_err().is_cancelled());
    f.gate.release();
    f.normal().await;
}
#[tokio::test]
async fn r1_wol_effect_survives_remote_unavailable_admission() {
    let f = Fixture::waking(Duration::from_secs(5), true).await;
    let call = f.call("app", "YouTube");
    wait(|| f.wake.as_ref().unwrap().packets() == 12 && f.wake.as_ref().unwrap().on_count() == 1)
        .await;
    f.state.invalidate();
    f.wake.as_ref().unwrap().release_on();
    partial(&call.await.unwrap());
    f.normal().await;
}
#[tokio::test]
async fn r1_remote_only_refused_before_its_first_hook_is_really_not_emitted() {
    let f = Fixture::new(Duration::from_secs(5), true).await;
    let held = BeforePacket::new();
    *f.state.before_packet.lock().unwrap() = Some(Arc::clone(&held));
    let before = f.gate.bytes.load(Ordering::Acquire);
    let call = f.call("text", "no wake");
    barrier(&held.entered).await;
    f.state.invalidate();
    held.release.add_permits(1);
    assert!(
        call.await
            .unwrap()
            .unwrap_err()
            .to_string()
            .contains("ordre non envoyé")
    );
    assert!(!held.prior_effect.load(Ordering::Acquire));
    assert_eq!(f.gate.bytes.load(Ordering::Acquire), before);
    f.normal().await;
}

#[tokio::test]
async fn r1_wol_effect_survives_remote_local_capacity_refusal() {
    let f = Fixture::waking(Duration::from_secs(5), false).await;
    f.gate.hold();
    let mut callers = Vec::new();
    for n in 0..4 {
        callers.push(f.call("text", &format!("held {n}")));
        wait(|| f.state.admitted.load(Ordering::Acquire) == n + 1).await;
    }
    let before = f.gate.bytes.load(Ordering::Acquire);
    let app = f.call("app", "YouTube");
    wait(|| f.wake.as_ref().unwrap().packets() == 12 && f.wake.as_ref().unwrap().on_count() == 1)
        .await;
    partial(&app.await.unwrap());
    assert_eq!(f.state.admitted.load(Ordering::Acquire), 4);
    assert_eq!(f.gate.bytes.load(Ordering::Acquire), before);
    for caller in callers {
        caller.abort();
        assert!(caller.await.unwrap_err().is_cancelled());
    }
    f.gate.release();
    f.normal().await;
}
#[tokio::test]
async fn r1_wol_effect_survives_remote_minimum_time_refusal_without_renewal() {
    let f = Fixture::waking(Duration::from_millis(1650), false).await;
    let before = f.gate.bytes.load(Ordering::Acquire);
    let app = f.call("app", "YouTube");
    partial(&app.await.unwrap());
    wait(|| f.wake.as_ref().unwrap().packets() == 12).await;
    assert_eq!(f.wake.as_ref().unwrap().on_count(), 1);
    assert_eq!(f.state.admitted.load(Ordering::Acquire), 0);
    assert_eq!(f.gate.bytes.load(Ordering::Acquire), before);
    f.normal().await;
}
#[tokio::test]
async fn r1_wol_effect_survives_closing_the_waiting_remote_line() {
    let f = Fixture::waking(Duration::from_secs(3), false).await;
    f.gate.hold();
    let first = f.call("text", "hold remote");
    barrier(&f.gate.entered).await;
    let app = f.call("app", "YouTube");
    wait(|| f.state.admitted.load(Ordering::Acquire) == 2).await;
    wait(|| f.wake.as_ref().unwrap().packets() == 12 && f.wake.as_ref().unwrap().on_count() == 1)
        .await;
    f.stop.notify_one();
    partial(&app.await.unwrap());
    assert!(first.await.unwrap().is_err());
    f.gate.release();
    f.normal().await;
}
#[tokio::test]
async fn r1_wol_effect_is_retained_in_the_notice_after_the_caller_leaves_before_remote() {
    let f = Fixture::waking(Duration::from_secs(5), false).await;
    let held = BeforePacket::new();
    *f.state.before_packet.lock().unwrap() = Some(Arc::clone(&held));
    let mut events = f.hub.subscribe();
    let before = f.gate.bytes.load(Ordering::Acquire);
    let app = f.call("app", "YouTube");
    barrier(&held.entered).await;
    wait(|| f.wake.as_ref().unwrap().packets() == 12 && f.wake.as_ref().unwrap().on_count() == 1)
        .await;
    app.abort();
    assert!(app.await.unwrap_err().is_cancelled());
    held.release.add_permits(1);
    timeout(Duration::from_secs(1), async {
        loop {
            if let moli_core::Event::Notice { notice } = events.recv().await.unwrap() {
                assert!(notice.message.contains("peut-être"));
                break;
            }
        }
    })
    .await
    .unwrap();
    assert!(held.prior_effect.load(Ordering::Acquire));
    assert_eq!(f.gate.bytes.load(Ordering::Acquire), before);
    f.normal().await;
}
