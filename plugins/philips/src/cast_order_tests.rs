//! Contract probes with real Hub and native Cast framing on a duplex.
use super::*;
use moli_androidtv::proto::{Writer, parse};
use moli_core::{InstanceId, Origin, PointId};
use moli_runtime::{CommandError, CommandPermit, Driver, Hub, HubOptions, spawn_driver};
use serde_json::{Value as Json, json};
use std::pin::Pin;
use std::sync::{Mutex as StdMutex, atomic::AtomicUsize};
use std::task::{Context, Poll, Waker};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _, ReadBuf};
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;
use tokio::time::timeout;
const MEDIA: &str = "urn:x-cast:com.google.cast.media";
const RECEIVER: &str = "urn:x-cast:com.google.cast.receiver";

struct Gate {
    remaining: AtomicUsize,
    read_bytes: AtomicUsize,
    protocol_hold: AtomicBool,
    bytes: AtomicUsize,
    entered: Semaphore,
    waker: StdMutex<Option<Waker>>,
}
impl Gate {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            remaining: AtomicUsize::new(usize::MAX),
            read_bytes: AtomicUsize::new(0),
            protocol_hold: AtomicBool::new(false),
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
    media: bool,
}
fn is_control(bytes: &[u8]) -> bool {
    if bytes.len() < 5
        || usize::try_from(u32::from_be_bytes(bytes[..4].try_into().unwrap())).unwrap()
            != bytes.len() - 4
    {
        return false;
    }
    parse(&bytes[4..])
        .and_then(|m| m.str(6))
        .and_then(|body| serde_json::from_str::<Json>(body).ok())
        .is_some_and(|body| matches!(body["type"].as_str(), Some("PLAY" | "PAUSE" | "STOP")))
}
impl AsyncRead for Gated {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        let answer = Pin::new(&mut self.stream).poll_read(cx, buf);
        self.gate
            .read_bytes
            .fetch_add(buf.filled().len() - before, Ordering::AcqRel);
        answer
    }
}
impl AsyncWrite for Gated {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        self.media |= is_control(bytes);
        if (self.media && self.gate.remaining.load(Ordering::Acquire) == 0)
            || self.gate.protocol_hold.load(Ordering::Acquire)
        {
            *self.gate.waker.lock().unwrap() = Some(cx.waker().clone());
            self.gate.entered.add_permits(1);
            return Poll::Pending;
        }
        let answer = Pin::new(&mut self.stream).poll_write(cx, bytes);
        if self.media
            && let Poll::Ready(Ok(count)) = answer
        {
            self.gate.bytes.fetch_add(count, Ordering::AcqRel);
            if self.gate.remaining.load(Ordering::Acquire) != usize::MAX {
                self.gate.remaining.fetch_sub(1, Ordering::AcqRel);
            }
        }
        answer
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        let answer = Pin::new(&mut self.stream).poll_flush(cx);
        if answer.is_ready() {
            self.media = false;
        }
        answer
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}
async fn next(peer: &mut tokio::io::DuplexStream) -> (String, String, Json) {
    let length = peer.read_u32().await.unwrap();
    assert!(length <= 256 * 1024);
    let mut bytes = vec![0; usize::try_from(length).unwrap()];
    peer.read_exact(&mut bytes).await.unwrap();
    let m = parse(&bytes).unwrap();
    (
        m.str(3).unwrap().into(),
        m.str(4).unwrap().into(),
        serde_json::from_str(m.str(6).unwrap()).unwrap(),
    )
}
async fn tell(peer: &mut tokio::io::DuplexStream, source: &str, ns: &str, body: Json) -> usize {
    let bytes = Writer::new()
        .uint(1, 0)
        .str(2, source)
        .str(3, "sender-0")
        .str(4, ns)
        .uint(5, 0)
        .str(6, &body.to_string())
        .finish();
    peer.write_u32(u32::try_from(bytes.len()).unwrap())
        .await
        .unwrap();
    peer.write_all(&bytes).await.unwrap();
    bytes.len() + 4
}
async fn control(peer: &mut tokio::io::DuplexStream) -> Json {
    loop {
        let (_, ns, body) = next(peer).await;
        if ns == MEDIA && matches!(body["type"].as_str(), Some("PLAY" | "PAUSE" | "STOP")) {
            return body;
        }
    }
}
async fn barrier(s: &Semaphore) {
    timeout(Duration::from_secs(2), s.acquire())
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
            let config = crate::Config {
                host: "fixture.invalid".into(),
                mac: None,
                api_version: 6,
                wake: None,
            };
            let tv = crate::Tv {
                http: moli_net::PinnedHttps::new("fixture.invalid", 1926, Some("00".repeat(32)))
                    .unwrap(),
                api: 6,
                username: "fixture".into(),
                password: "fixture".into(),
                auth: tokio::sync::Mutex::new((None, 0)),
                synthetic: None,
            };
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

type RemoteFixtureParts = (
    Option<RemoteSide>,
    Option<tokio::io::DuplexStream>,
    Option<Arc<RemoteState>>,
);
fn remote_side_fixture(up: &mpsc::Sender<Up>, mixed: bool) -> RemoteFixtureParts {
    if mixed {
        let (stream, peer) = tokio::io::duplex(4096);
        let stream = Arc::new(StdMutex::new(Some(stream)));
        let connect: Connector = Arc::new(move || {
            let stream = stream.lock().unwrap().take();
            Box::pin(async move {
                match stream {
                    Some(stream) => Ok(Box::new(stream) as Box<dyn RemoteStream>),
                    None => std::future::pending().await,
                }
            })
        });
        let side = connected_side(PinnedTls::new(None).unwrap(), up.clone(), true, connect);
        let state = Arc::clone(&side.state);
        (Some(side), Some(peer), Some(state))
    } else {
        (None, None, None)
    }
}
struct Fixture {
    hub: Hub,
    peer: tokio::io::DuplexStream,
    gate: Arc<Gate>,
    stop: Arc<Notify>,
    returned: Arc<AtomicBool>,
    state: Arc<RemoteState>,
    media: Arc<AtomicU64>,
    connections: mpsc::Sender<Box<dyn RemoteStream>>,
    nudge: Arc<Notify>,
    up: mpsc::Sender<Up>,
    remote: Option<tokio::io::DuplexStream>,
    remote_state: Option<Arc<RemoteState>>,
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
    async fn new() -> Self {
        Self::build(Duration::from_secs(5), None, false).await
    }
    async fn build(
        budget: Duration,
        pin: Option<BoxFuture<'static, (u64, bool)>>,
        mixed: bool,
    ) -> Self {
        let (stream, peer) = tokio::io::duplex(8192);
        let gate = Gate::new();
        let (up, ups) = mpsc::channel(32);
        let (connections, streams) = mpsc::channel::<Box<dyn RemoteStream>>(2);
        connections
            .try_send(Box::new(Gated {
                stream,
                gate: Arc::clone(&gate),
                media: false,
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
                    .context("synthetic Cast connect closed")
            })
        });
        let mut side =
            connected_cast_side(PinnedTls::new(None).unwrap(), up.clone(), true, connect);
        side.pin_probe = pin;
        let state = Arc::clone(&side.state);
        let media = Arc::clone(&side.media);
        let nudge = Arc::clone(&side.nudge);
        let (remote, remote_peer, remote_state) = remote_side_fixture(&up, mixed);
        let android = Android {
            remote,
            cast: Some(side),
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
                stop: Arc::clone(&stop),
                returned: Arc::clone(&returned),
            }),
            Clone::clone(&cancellation),
        );
        let mut f = Self {
            hub,
            peer,
            gate,
            stop,
            returned,
            state,
            media,
            connections,
            nudge,
            up,
            remote: remote_peer,
            remote_state,
            driver,
            cancel: Some(Box::new(move || cancellation.cancel())),
        };
        wait(|| f.hub.device(&"tv:fixture".into()).is_some()).await;
        f.ready().await;
        f.ready_remote().await;
        f
    }
    async fn ready_remote(&mut self) {
        if let Some(peer) = &mut self.remote {
            remote_tell(
                peer,
                Writer::new().msg(1, Writer::new().uint(1, 639)).finish(),
            )
            .await;
            let _ = remote_frame(peer).await;
            remote_tell(
                peer,
                Writer::new().msg(2, Writer::new().uint(1, 639)).finish(),
            )
            .await;
            let _ = remote_frame(peer).await;
            wait(|| {
                self.remote_state
                    .as_ref()
                    .unwrap()
                    .ready
                    .load(Ordering::Acquire)
            })
            .await;
        }
    }
    async fn ready(&mut self) {
        tell(&mut self.peer,"receiver-0",RECEIVER,json!({"type":"RECEIVER_STATUS","status":{"applications":[{"displayName":"Fixture Cast","transportId":"app-1","namespaces":[{"name":MEDIA}]}]}})).await;
        timeout(Duration::from_secs(2), async {
            loop {
                let (dest, ns, body) = next(&mut self.peer).await;
                if dest == "app-1" && ns == MEDIA && body["type"] == "GET_STATUS" {
                    break;
                }
            }
        })
        .await
        .unwrap();
        let before_media = self.media.load(Ordering::Acquire);
        tell(
            &mut self.peer,
            "app-1",
            MEDIA,
            json!({"type":"MEDIA_STATUS","status":[{"mediaSessionId":7,"playerState":"PLAYING"}]}),
        )
        .await;
        wait(|| self.media.load(Ordering::Acquire) > before_media).await;
        wait(|| {
            self.hub
                .state(&PointId::from("tv:fixture/media_state"))
                .is_some_and(|s| s.value == Value::Text("playing".into()))
        })
        .await;
    }
    fn call(&self, word: &str) -> JoinHandle<Result<(), CommandError>> {
        self.guarded(word, None)
    }
    fn guarded(
        &self,
        word: &str,
        live: Option<Arc<AtomicBool>>,
    ) -> JoinHandle<Result<(), CommandError>> {
        self.named("media_control", word, live)
    }
    fn named(
        &self,
        key: &str,
        word: &str,
        live: Option<Arc<AtomicBool>>,
    ) -> JoinHandle<Result<(), CommandError>> {
        let hub = self.hub.clone();
        let value = Value::Text(word.into());
        let point = PointId::from(format!("tv:fixture/{key}"));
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
    async fn ack(&mut self, command: &Json) {
        tell(&mut self.peer,"app-1",MEDIA,json!({"type":"MEDIA_STATUS","requestId":command["requestId"],"status":[{"mediaSessionId":command["mediaSessionId"],"playerState":"PAUSED"}]})).await;
    }
    async fn finish(mut self) {
        self.stop.notify_one();
        timeout(Duration::from_secs(7), async {
            while !self.returned.load(Ordering::Acquire) {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        self.cancel.take().unwrap()();
        timeout(Duration::from_secs(1), &mut self.driver)
            .await
            .unwrap()
            .unwrap();
        let mut bytes = Vec::new();
        timeout(Duration::from_secs(1), self.peer.read_to_end(&mut bytes))
            .await
            .unwrap()
            .unwrap();
        // Protocol chatter is allowed, but no queued media request survives normal close.
    }
}
async fn remote_tell(peer: &mut tokio::io::DuplexStream, body: Vec<u8>) {
    let mut packet = Vec::new();
    moli_androidtv::proto::varint(body.len() as u64, &mut packet);
    packet.extend(body);
    peer.write_all(&packet).await.unwrap();
}
async fn remote_frame(peer: &mut tokio::io::DuplexStream) -> Vec<u8> {
    let mut len = 0usize;
    let mut shift = 0;
    loop {
        let b = peer.read_u8().await.unwrap();
        len |= usize::from(b & 127) << shift;
        if b & 128 == 0 {
            break;
        }
        shift += 7;
    }
    let mut frame = vec![0; len];
    peer.read_exact(&mut frame).await.unwrap();
    frame
}
#[tokio::test]
async fn cast_admission_waits_for_the_correlated_transport_result() {
    let f = Fixture::new().await;
    f.gate.hold();
    let call = f.call("pause");
    barrier(&f.gate.entered).await;
    assert!(!call.is_finished(), "try_send is not correlated delivery");
    call.abort();
    let _ = call.await;
    f.gate.release();
    f.finish().await;
}
#[tokio::test]
async fn cast_revocation_while_write_is_pending_prevents_media_bytes() {
    let mut f = Fixture::new().await;
    f.gate.hold();
    let live = Arc::new(AtomicBool::new(true));
    let call = f.guarded("pause", Some(Arc::clone(&live)));
    barrier(&f.gate.entered).await;
    live.store(false, Ordering::Release);
    f.gate.release();
    assert!(
        timeout(Duration::from_millis(100), control(&mut f.peer))
            .await
            .is_err(),
        "revoked raw order still reached Cast"
    );
    assert!(call.await.unwrap().is_err());
    f.finish().await;
}
#[tokio::test]
async fn cast_saturation_counts_four_logical_waiters_including_delivery() {
    let f = Fixture::new().await;
    f.gate.hold();
    let first = f.call("pause");
    barrier(&f.gate.entered).await;
    let mut calls = Vec::new();
    for n in 0..3 {
        calls.push(f.call("pause"));
        wait(|| f.state.admitted.load(Ordering::Acquire) == n + 2).await;
    }
    let fifth = timeout(Duration::from_millis(300), f.call("pause"))
        .await
        .unwrap()
        .unwrap();
    assert!(
        fifth.is_err(),
        "five logical waiters accepted while first has no result"
    );
    first.abort();
    for call in calls {
        call.abort();
    }
    f.gate.release();
    f.finish().await;
}

fn held() -> Arc<order_tests::BeforePacket> {
    Arc::new(order_tests::BeforePacket {
        entered: Semaphore::new(0),
        release: Semaphore::new(0),
        prior_effect: AtomicBool::new(false),
    })
}
#[tokio::test]
async fn cast_result_requires_exact_correlation_and_does_not_optimistically_publish() {
    let mut f = Fixture::new().await;
    let call = f.call("pause");
    let command = control(&mut f.peer).await;
    assert!(!call.is_finished());
    assert_eq!(
        f.hub
            .state(&PointId::from("tv:fixture/media_state"))
            .unwrap()
            .value,
        Value::Text("playing".into())
    );
    for (source, ns, id) in [
        ("other", MEDIA, command["requestId"].as_u64().unwrap()),
        (
            "app-1",
            "urn:x-cast:foreign",
            command["requestId"].as_u64().unwrap(),
        ),
        ("app-1", MEDIA, command["requestId"].as_u64().unwrap() + 1),
    ] {
        tell(&mut f.peer,source,ns,json!({"type":"MEDIA_STATUS","requestId":id,"status":[{"mediaSessionId":7,"playerState":"PAUSED"}]})).await;
        tokio::task::yield_now().await;
        assert!(!call.is_finished());
    }
    f.ack(&command).await;
    assert!(call.await.unwrap().is_ok());
    f.finish().await;
}
#[tokio::test]
async fn cast_stop_accepts_only_the_exact_empty_terminal_status_and_invalidates_queued_media() {
    let mut f = Fixture::new().await;
    let epoch = f.state.epoch.load(Ordering::Acquire);
    let before = f.media.load(Ordering::Acquire);
    let stop = f.call("stop");
    let command = control(&mut f.peer).await;
    let next = f.call("play");
    wait(|| f.state.admitted.load(Ordering::Acquire) == 2).await;
    for (source, ns) in [("other", MEDIA), ("app-1", "urn:x-cast:foreign")] {
        tell(
            &mut f.peer,
            source,
            ns,
            json!({"type":"MEDIA_STATUS","requestId":command["requestId"],"status":[]}),
        )
        .await;
        tokio::task::yield_now().await;
        assert!(!stop.is_finished());
    }
    tell(
        &mut f.peer,
        "app-1",
        MEDIA,
        json!({"type":"MEDIA_STATUS","requestId":command["requestId"],"status":[]}),
    )
    .await;
    assert!(stop.await.unwrap().is_ok());
    assert!(next.await.unwrap().is_err());
    assert!(f.media.load(Ordering::Acquire) > before);
    assert_eq!(f.state.epoch.load(Ordering::Acquire), epoch);
    assert!(
        timeout(Duration::from_millis(80), control(&mut f.peer))
            .await
            .is_err()
    );
    f.finish().await;
}
#[tokio::test]
async fn cast_stop_malformed_or_unmatched_empty_status_and_play_empty_are_not_success() {
    for variant in 0..8 {
        let mut f = Fixture::new().await;
        let call = f.call(match variant {
            4 => "play",
            6 => "pause",
            _ => "stop",
        });
        let command = control(&mut f.peer).await;
        let mut body = json!({"type":"MEDIA_STATUS","requestId":command["requestId"]});
        match variant {
            0 => {}
            1 => {
                body["status"] = Json::Null;
            }
            2 => {
                body["status"] = json!({});
            }
            3 => {
                body["status"] = json!([]);
                body["requestId"] = json!(command["requestId"].as_u64().unwrap() + 1);
            }
            5 => {
                body["status"] = json!([{"mediaSessionId":8,"playerState":"PLAYING"}]);
            }
            7 => {
                body["status"] = json!([]);
                body.as_object_mut().unwrap().remove("requestId");
            }
            _ => {
                body["status"] = json!([]);
            }
        }
        tell(&mut f.peer, "app-1", MEDIA, body).await;
        assert!(call.await.unwrap().is_err());
        f.finish().await;
    }
}
#[tokio::test]
async fn cast_observed_media_replacement_before_dispatch_prevents_the_old_command() {
    let mut f = Fixture::new().await;
    let barrier = held();
    *f.state.before_packet.lock().unwrap() = Some(Arc::clone(&barrier));
    let before = f.gate.bytes.load(Ordering::Acquire);
    let generation = f.media.load(Ordering::Acquire);
    let call = f.call("pause");
    crate::android::cast_order_tests::barrier(&barrier.entered).await;
    tell(
        &mut f.peer,
        "app-1",
        MEDIA,
        json!({"type":"MEDIA_STATUS","status":[{"mediaSessionId":8,"playerState":"PLAYING"}]}),
    )
    .await;
    wait(|| f.media.load(Ordering::Acquire) > generation).await;
    barrier.release.add_permits(1);
    assert!(
        call.await
            .unwrap()
            .unwrap_err()
            .to_string()
            .contains("ordre non envoyé")
    );
    assert_eq!(f.gate.bytes.load(Ordering::Acquire), before);
    assert!(!barrier.prior_effect.load(Ordering::Acquire));
    f.finish().await;
}
#[tokio::test]
async fn cast_frame_queued_during_writer_wait_is_not_claimed_as_already_observed() {
    let mut f = Fixture::new().await;
    f.gate.hold();
    let call = f.call("pause");
    barrier(&f.gate.entered).await;
    let generation = f.media.load(Ordering::Acquire);
    let read = f.gate.read_bytes.load(Ordering::Acquire);
    let size = tell(
        &mut f.peer,
        "app-1",
        MEDIA,
        json!({"type":"MEDIA_STATUS","status":[{"mediaSessionId":8,"playerState":"PLAYING"}]}),
    )
    .await;
    wait(|| f.gate.read_bytes.load(Ordering::Acquire) >= read + size).await;
    assert_eq!(
        f.media.load(Ordering::Acquire),
        generation,
        "frame read is not observe while writer awaits"
    );
    f.gate.release();
    let command = control(&mut f.peer).await;
    assert_eq!(
        command["mediaSessionId"], 7,
        "documented limit: frame8 was not observed before handoff"
    );
    assert!(call.await.unwrap().is_err());
    wait(|| f.media.load(Ordering::Acquire) > generation).await;
    f.finish().await;
}
#[tokio::test]
async fn cast_caller_or_policy_leaving_after_bytes_keeps_the_correlated_answer() {
    let mut f = Fixture::new().await;
    let live = Arc::new(AtomicBool::new(true));
    let call = f.guarded("pause", Some(Arc::clone(&live)));
    let command = control(&mut f.peer).await;
    live.store(false, Ordering::Release);
    f.ack(&command).await;
    assert!(call.await.unwrap().is_ok());
    let caller = f.call("play");
    let command = control(&mut f.peer).await;
    caller.abort();
    assert!(caller.await.unwrap_err().is_cancelled());
    f.ack(&command).await;
    let next = f.call("pause");
    let command = control(&mut f.peer).await;
    f.ack(&command).await;
    assert!(next.await.unwrap().is_ok());
    f.finish().await;
}
#[tokio::test]
async fn cast_refusal_after_caller_leaves_is_a_notice_and_never_a_false_non_send() {
    let mut f = Fixture::new().await;
    let mut events = f.hub.subscribe();
    let call = f.call("pause");
    let command = control(&mut f.peer).await;
    call.abort();
    assert!(call.await.unwrap_err().is_cancelled());
    tell(
        &mut f.peer,
        "app-1",
        MEDIA,
        json!({"type":"INVALID_REQUEST","requestId":command["requestId"]}),
    )
    .await;
    timeout(Duration::from_secs(1), async {
        loop {
            if let moli_core::Event::Notice { notice } = events.recv().await.unwrap() {
                assert!(notice.message.contains("refusé"));
                assert!(!notice.message.contains("non envoyé"));
                break;
            }
        }
    })
    .await
    .unwrap();
    f.finish().await;
}
#[tokio::test]
async fn cast_expiration_while_writer_waits_is_served_without_late_media() {
    let mut f = Fixture::build(Duration::from_secs(2), None, false).await;
    f.gate.hold();
    let call = f.call("pause");
    barrier(&f.gate.entered).await;
    let error = timeout(Duration::from_millis(1800), call)
        .await
        .unwrap()
        .unwrap()
        .unwrap_err()
        .to_string();
    assert!(error.contains("peut-être"));
    f.gate.release();
    assert!(
        timeout(Duration::from_millis(80), control(&mut f.peer))
            .await
            .is_err()
    );
    f.finish().await;
}
#[tokio::test]
async fn cast_abandon_before_first_bytes_and_connection_generation_loss_prevent_emission() {
    let mut f = Fixture::new().await;
    f.gate.hold();
    let call = f.call("pause");
    barrier(&f.gate.entered).await;
    call.abort();
    assert!(call.await.unwrap_err().is_cancelled());
    f.gate.release();
    assert!(
        timeout(Duration::from_millis(80), control(&mut f.peer))
            .await
            .is_err()
    );
    f.finish().await;
    let mut f = Fixture::new().await;
    let held = held();
    *f.state.before_packet.lock().unwrap() = Some(Arc::clone(&held));
    let epoch = f.state.epoch.load(Ordering::Acquire);
    let call = f.call("pause");
    barrier(&held.entered).await;
    let (_, replacement) = tokio::io::duplex(1);
    drop(std::mem::replace(&mut f.peer, replacement));
    wait(|| f.state.epoch.load(Ordering::Acquire) > epoch).await;
    let mut publications = f.hub.subscribe();
    f.up.send(Up::Cast(
        epoch,
        cast::Event::Playing(cast::Playing {
            title: Some("stale".into()),
            state: Some("playing".into()),
            ..cast::Playing::default()
        }),
    ))
    .await
    .unwrap();
    let now = f.state.epoch.load(Ordering::Acquire);
    f.up.send(Up::Cast(
        now,
        cast::Event::Playing(cast::Playing {
            title: Some("event-fence".into()),
            ..cast::Playing::default()
        }),
    ))
    .await
    .unwrap();
    wait(|| {
        f.hub
            .state(&PointId::from("tv:fixture/media_title"))
            .is_some_and(|v| v.value == Value::Text("event-fence".into()))
    })
    .await;
    while let Ok(event) = publications.try_recv() {
        if let moli_core::Event::State { point, value, .. } = event {
            assert!(
                !(point == PointId::from("tv:fixture/media_title")
                    && value == Value::Text("stale".into()))
            );
        }
    }
    held.release.add_permits(1);
    f.nudge.notify_one();
    assert!(call.await.unwrap().is_err());
    assert_eq!(f.gate.bytes.load(Ordering::Acquire), 0);
    assert!(
        f.hub
            .state(&PointId::from("tv:fixture/media_title"))
            .is_none_or(|v| v.value != Value::Text("stale".into()))
    );
    f.finish().await;
}
#[tokio::test]
async fn cast_lost_response_is_not_replayed_on_reconnection() {
    let mut f = Fixture::new().await;
    let call = f.call("pause");
    let _ = control(&mut f.peer).await;
    let (stream, peer) = tokio::io::duplex(8192);
    drop(std::mem::replace(&mut f.peer, peer));
    wait(|| !f.state.ready.load(Ordering::Acquire)).await;
    assert!(call.await.unwrap().is_err());
    f.connections
        .send(Box::new(Gated {
            stream,
            gate: Arc::clone(&f.gate),
            media: false,
        }))
        .await
        .ok()
        .unwrap();
    f.nudge.notify_one();
    f.ready().await;
    assert!(
        timeout(Duration::from_millis(80), control(&mut f.peer))
            .await
            .is_err()
    );
    let fresh = f.call("play");
    let command = control(&mut f.peer).await;
    f.ack(&command).await;
    assert!(fresh.await.unwrap().is_ok());
    f.finish().await;
}
#[tokio::test]
async fn cast_and_remote_share_one_fifo_and_four_admissions() {
    let mut f = Fixture::build(Duration::from_secs(5), None, true).await;
    f.gate.hold();
    let first = f.call("pause");
    barrier(&f.gate.entered).await;
    let text = f.named("text", "after media", None);
    wait(|| {
        f.remote_state
            .as_ref()
            .unwrap()
            .admitted
            .load(Ordering::Acquire)
            == 1
    })
    .await;
    let third = f.call("play");
    wait(|| f.state.admitted.load(Ordering::Acquire) == 2).await;
    let fourth = f.named("text", "fourth", None);
    wait(|| {
        f.remote_state
            .as_ref()
            .unwrap()
            .admitted
            .load(Ordering::Acquire)
            == 2
    })
    .await;
    assert!(
        timeout(Duration::from_millis(250), f.call("pause"))
            .await
            .unwrap()
            .unwrap()
            .is_err()
    );
    assert!(
        timeout(
            Duration::from_millis(60),
            remote_frame(f.remote.as_mut().unwrap())
        )
        .await
        .is_err(),
        "Remote must not interleave before media result"
    );
    f.gate.release();
    let command = control(&mut f.peer).await;
    f.ack(&command).await;
    assert!(first.await.unwrap().is_ok());
    let one = remote_frame(f.remote.as_mut().unwrap()).await;
    assert!(parse(&one).unwrap().has(21));
    assert!(text.await.unwrap().is_ok());
    let command = control(&mut f.peer).await;
    f.ack(&command).await;
    assert!(third.await.unwrap().is_ok());
    let _ = remote_frame(f.remote.as_mut().unwrap()).await;
    assert!(fourth.await.unwrap().is_ok());
    f.finish().await;
}
#[tokio::test]
async fn cast_volume_observations_are_drained_without_volume_authority() {
    let mut f = Fixture::new().await;
    for n in 0..40 {
        tell(&mut f.peer,"receiver-0",RECEIVER,json!({"type":"RECEIVER_STATUS","status":{"volume":{"level":f64::from(n)/40.0,"muted":false}}})).await;
    }
    let call = f.call("pause");
    let command = timeout(Duration::from_secs(1), async {
        loop {
            let (_, _, body) = next(&mut f.peer).await;
            assert_ne!(body["type"], "SET_VOLUME");
            if body["type"] == "PAUSE" {
                return body;
            }
        }
    })
    .await
    .unwrap();
    f.ack(&command).await;
    assert!(call.await.unwrap().is_ok());
    assert!(f.hub.state(&PointId::from("tv:fixture/volume")).is_none());
    assert!(f.hub.state(&PointId::from("tv:fixture/mute")).is_none());
    f.finish().await;
}
#[tokio::test]
async fn cast_pin_wait_never_blocks_admission_and_is_dropped_with_its_owner() {
    struct Marker(Arc<AtomicBool>);
    impl Drop for Marker {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }
    let entered = Arc::new(Semaphore::new(0));
    let start = Arc::clone(&entered);
    let dropped = Arc::new(AtomicBool::new(false));
    let marker = Marker(Arc::clone(&dropped));
    let pin = Box::pin(async move {
        let _marker = marker;
        start.add_permits(1);
        std::future::pending::<(u64, bool)>().await
    });
    let mut f = Fixture::build(Duration::from_secs(5), Some(pin), false).await;
    barrier(&entered).await;
    let call = f.call("pause");
    let command = control(&mut f.peer).await;
    f.ack(&command).await;
    assert!(call.await.unwrap().is_ok());
    assert!(!dropped.load(Ordering::Acquire));
    f.finish().await;
    assert!(dropped.load(Ordering::Acquire));
}
#[tokio::test]
async fn cast_normal_close_collects_writer_and_connect_and_protocol_waits() {
    let f = Fixture::build(Duration::from_secs(2), None, false).await;
    f.gate.hold();
    let call = f.call("pause");
    barrier(&f.gate.entered).await;
    f.stop.notify_one();
    assert!(call.await.unwrap().is_err());
    f.finish().await;
    let mut f = Fixture::new().await;
    let (_, replacement) = tokio::io::duplex(1);
    drop(std::mem::replace(&mut f.peer, replacement));
    wait(|| !f.state.ready.load(Ordering::Acquire)).await;
    f.nudge.notify_one();
    f.finish().await;
    let mut f = Fixture::new().await;
    f.gate.protocol_hold.store(true, Ordering::Release);
    tell(&mut f.peer,"receiver-0",RECEIVER,json!({"type":"RECEIVER_STATUS","status":{"applications":[{"displayName":"Other","transportId":"app-2","namespaces":[{"name":MEDIA}]}]}})).await;
    barrier(&f.gate.entered).await;
    f.finish().await;
}
#[tokio::test]
async fn cast_supervisor_drop_releases_the_stream_without_claiming_normal_joins() {
    let mut f = Fixture::new().await;
    f.gate.hold();
    let call = f.call("pause");
    barrier(&f.gate.entered).await;
    f.cancel.take().unwrap()();
    timeout(Duration::from_secs(1), &mut f.driver)
        .await
        .unwrap()
        .unwrap();
    assert!(!f.returned.load(Ordering::Acquire));
    assert!(call.await.unwrap().is_err());
    f.gate.release();
    assert_eq!(f.gate.bytes.load(Ordering::Acquire), 0);
    let mut bytes = Vec::new();
    timeout(Duration::from_secs(1), f.peer.read_to_end(&mut bytes))
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn cast_pre_handoff_caller_policy_and_deadline_keep_a_true_non_emission() {
    for mode in 0..3 {
        let mut f = Fixture::build(
            if mode == 2 {
                Duration::from_secs(2)
            } else {
                Duration::from_secs(5)
            },
            None,
            false,
        )
        .await;
        let gate = held();
        *f.state.before_packet.lock().unwrap() = Some(Arc::clone(&gate));
        let live = Arc::new(AtomicBool::new(true));
        let call = f.guarded("pause", Some(Arc::clone(&live)));
        barrier(&gate.entered).await;
        if mode == 0 {
            live.store(false, Ordering::Release);
            gate.release.add_permits(1);
            assert!(
                call.await
                    .unwrap()
                    .unwrap_err()
                    .to_string()
                    .contains("ordre non envoyé")
            );
        } else if mode == 1 {
            call.abort();
            assert!(call.await.unwrap_err().is_cancelled());
            gate.release.add_permits(1);
        } else {
            let error = timeout(Duration::from_millis(1800), call)
                .await
                .unwrap()
                .unwrap()
                .unwrap_err()
                .to_string();
            assert!(error.contains("ordre non envoyé"));
            gate.release.add_permits(1);
        }
        assert!(!gate.prior_effect.load(Ordering::Acquire));
        assert!(
            timeout(Duration::from_millis(80), control(&mut f.peer))
                .await
                .is_err()
        );
        assert_eq!(f.gate.bytes.load(Ordering::Acquire), 0);
        f.finish().await;
    }
}
#[tokio::test]
async fn cast_lost_response_after_caller_departure_is_retained_as_uncertain_notice() {
    let mut f = Fixture::new().await;
    let mut events = f.hub.subscribe();
    let call = f.call("pause");
    let _ = control(&mut f.peer).await;
    call.abort();
    assert!(call.await.unwrap_err().is_cancelled());
    let (_, replacement) = tokio::io::duplex(1);
    drop(std::mem::replace(&mut f.peer, replacement));
    timeout(Duration::from_secs(1), async {
        loop {
            if let moli_core::Event::Notice { notice } = events.recv().await.unwrap() {
                assert!(notice.message.contains("peut-être"));
                assert!(!notice.message.contains("non envoyé"));
                break;
            }
        }
    })
    .await
    .unwrap();
    f.finish().await;
}
#[tokio::test]
async fn cast_normal_parent_close_releases_a_blocked_upstream_and_joins_the_reader() {
    let (stream, mut peer) = tokio::io::duplex(8192);
    let stream = Arc::new(StdMutex::new(Some(stream)));
    let connect: Connector = Arc::new(move || {
        let stream = stream.lock().unwrap().take().unwrap();
        Box::pin(async move { Ok(Box::new(stream) as Box<dyn RemoteStream>) })
    });
    let (up, _unread) = mpsc::channel(1);
    let mut side = connected_cast_side(PinnedTls::new(None).unwrap(), up, true, connect);
    let media = Arc::clone(&side.media);
    let parent = tokio::spawn(side.parent.take().unwrap());
    tell(&mut peer,"receiver-0",RECEIVER,json!({"type":"RECEIVER_STATUS","status":{"applications":[{"displayName":"Fixture","transportId":"app-1","namespaces":[{"name":MEDIA}]}]}})).await;
    timeout(Duration::from_secs(2), async {
        loop {
            let (dest, ns, body) = next(&mut peer).await;
            if dest == "app-1" && ns == MEDIA && body["type"] == "GET_STATUS" {
                break;
            }
        }
    })
    .await
    .unwrap();
    tell(
        &mut peer,
        "app-1",
        MEDIA,
        json!({"type":"MEDIA_STATUS","status":[{"mediaSessionId":7,"playerState":"PLAYING"}]}),
    )
    .await;
    wait(|| media.load(Ordering::Acquire) >= 2).await;
    side.state.close();
    drop(side);
    timeout(Duration::from_secs(2), parent)
        .await
        .unwrap()
        .unwrap();
    let mut bytes = Vec::new();
    timeout(Duration::from_secs(1), peer.read_to_end(&mut bytes))
        .await
        .unwrap()
        .unwrap();
}
