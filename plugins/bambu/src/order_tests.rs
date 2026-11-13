//! Real Hub, the production MQTT owner and a per-fixture duplex stream only.
use super::*;
use anyhow::Context as _;
use moli_core::{InstanceId, Origin, PointId};
use moli_runtime::{CommandError, CommandPermit, Hub, HubOptions, spawn_driver};
use rumqttc::{ConnAck, Connect, ConnectReturnCode};
use std::sync::{Mutex, atomic::AtomicUsize};
use std::task::Waker;
use tokio::io::{AsyncWriteExt as _, DuplexStream, ReadBuf};
use tokio::sync::{Semaphore, mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

const WAIT: Duration = Duration::from_secs(2);
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Open,
    Pending,
    Partial,
    Flush,
    Handshake,
}
struct Gate {
    mode: Mutex<Mode>,
    waker: Mutex<Option<Waker>>,
    entered: Semaphore,
    seen: AtomicBool,
    handed: AtomicUsize,
    dropped: AtomicBool,
}
impl Gate {
    fn new(mode: Mode) -> Arc<Self> {
        Arc::new(Self {
            mode: Mutex::new(mode),
            waker: Mutex::new(None),
            entered: Semaphore::new(0),
            seen: AtomicBool::new(false),
            handed: AtomicUsize::new(0),
            dropped: AtomicBool::new(false),
        })
    }
    fn hold(&self, cx: &Context<'_>) {
        *self.waker.lock().unwrap() = Some(cx.waker().clone());
        if !self.seen.swap(true, Ordering::AcqRel) {
            self.entered.add_permits(1);
        }
    }
    fn open(&self) {
        *self.mode.lock().unwrap() = Mode::Open;
        if let Some(waker) = self.waker.lock().unwrap().take() {
            waker.wake();
        }
    }
    async fn seen(&self) -> bool {
        if let Ok(Ok(permit)) = timeout(WAIT, self.entered.acquire()).await {
            permit.forget();
            true
        } else {
            false
        }
    }
}
struct Gated {
    stream: DuplexStream,
    gate: Arc<Gate>,
    business: bool,
}
impl Drop for Gated {
    fn drop(&mut self) {
        self.gate.dropped.store(true, Ordering::Release);
    }
}
impl AsyncRead for Gated {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(cx, buf)
    }
}
impl AsyncWrite for Gated {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        this.business |= bytes
            .windows(b"ledctrl".len())
            .any(|window| window == b"ledctrl");
        let mode = *this.gate.mode.lock().unwrap();
        if mode == Mode::Handshake && bytes.first() == Some(&0x10) {
            this.gate.hold(cx);
            return Poll::Pending;
        }
        if this.business
            && (mode == Mode::Pending
                || (mode == Mode::Partial && this.gate.handed.load(Ordering::Acquire) > 0))
        {
            this.gate.hold(cx);
            return Poll::Pending;
        }
        let bytes = if this.business && mode == Mode::Partial {
            &bytes[..1]
        } else {
            bytes
        };
        let result = Pin::new(&mut this.stream).poll_write(cx, bytes);
        if this.business
            && let Poll::Ready(Ok(count)) = result
        {
            this.gate.handed.fetch_add(count, Ordering::AcqRel);
        }
        result
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        if this.business && *this.gate.mode.lock().unwrap() == Mode::Flush {
            this.gate.hold(cx);
            return Poll::Pending;
        }
        Pin::new(&mut this.stream).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

struct Synthetic {
    streams: Mutex<VecDeque<Connection>>,
    ended: Arc<Semaphore>,
}
impl moli_runtime::Driver for Synthetic {
    fn kind(&self) -> &'static str {
        "bambu"
    }
    fn run<'a>(
        &'a self,
        ctx: &'a mut DriverCtx,
    ) -> moli_runtime::BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let config = crate::Config {
                host: "127.0.0.1".into(),
                serial: "fixture-printer".into(),
                name: None,
            };
            ctx.upsert_device(crate::device(ctx, &config));
            ctx.ready();
            loop {
                let stream = self.streams.lock().unwrap().pop_front();
                let Some(stream) = stream else {
                    let _ = crate::preparing(ctx, std::future::pending::<()>()).await;
                    return Ok(());
                };
                let connect = encode(&Packet::Connect(Connect::new("fixture-client")))?;
                let result = session(
                    &config,
                    ctx,
                    stream,
                    connect,
                    Instant::now() + Duration::from_secs(5),
                )
                .await;
                self.ended.add_permits(1);
                if result.is_ok() {
                    return Ok(());
                }
            }
        })
    }
}
struct Peer {
    task: JoinHandle<anyhow::Result<()>>,
    stop: Option<oneshot::Sender<()>>,
    reports: mpsc::Sender<()>,
    messages: Arc<Mutex<Vec<Json>>>,
}
impl Peer {
    fn spawn(stream: DuplexStream) -> Self {
        let (stop, mut stopped) = oneshot::channel();
        let (reports, mut requests) = mpsc::channel(1);
        let messages = Arc::new(Mutex::new(Vec::new()));
        let observed = Arc::clone(&messages);
        let task = tokio::spawn(async move {
            let (mut read, mut write) = tokio::io::split(stream);
            let mut reader = Reader::default();
            let report = |progress: u8| {
                Packet::Publish(Publish::new("device/fixture-printer/report", QoS::AtMostOnce,
                json!({"print":{"mc_percent":progress,"lights_report":[{"node":"chamber_light","mode":"off"}]}}).to_string()))
            };
            loop {
                tokio::select! {
                    _ = &mut stopped => return Ok(()),
                    request = requests.recv() => {
                        if request.is_some() { write.write_all(&encode(&report(38))?).await?; }
                    }
                    packet = reader.packet(&mut read) => {
                        let Ok(packet) = packet else { return Ok(()); };
                        match packet {
                            Packet::Connect(_) => {
                                write.write_all(&encode(&Packet::ConnAck(ConnAck::new(ConnectReturnCode::Success, false)))?).await?;
                                write.write_all(&encode(&report(37))?).await?;
                            }
                            Packet::Publish(packet) => {
                                let value: Json = serde_json::from_slice(&packet.payload)?;
                                if value.get("system").is_some() { observed.lock().unwrap().push(value); }
                            }
                            Packet::PingReq => write.write_all(&encode(&Packet::PingResp)?).await?,
                            _ => {}
                        }
                    }
                }
            }
        });
        Self {
            task,
            stop: Some(stop),
            reports,
            messages,
        }
    }
    fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}
type Call = JoinHandle<Result<(), CommandError>>;
struct Fixture {
    hub: Hub,
    driver: JoinHandle<()>,
    cancel: Option<Box<dyn FnOnce() + Send>>,
    peers: Vec<Peer>,
    gates: Vec<Arc<Gate>>,
    natives: Vec<Arc<NativeGate>>,
    ended: Arc<Semaphore>,
}
impl Fixture {
    async fn new(modes: &[Mode]) -> Self {
        let hub = Hub::new(HubOptions::default()).unwrap();
        let mut peers = Vec::new();
        let mut streams = VecDeque::new();
        let mut gates = Vec::new();
        let mut natives = Vec::new();
        for mode in modes {
            let (a, b) = tokio::io::duplex(4096);
            let gate = Gate::new(*mode);
            let native = Arc::new(NativeGate::default());
            let io = Gated {
                stream: a,
                gate: Arc::clone(&gate),
                business: false,
            };
            streams.push_back(Connection {
                stream: Box::new(Native {
                    inner: io,
                    gate: Arc::clone(&native),
                }),
                gate: Arc::clone(&native),
            });
            natives.push(native);
            peers.push(Peer::spawn(b));
            gates.push(gate);
        }
        let ended = Arc::new(Semaphore::new(0));
        let token = <_>::default();
        let driver = spawn_driver(
            &hub,
            InstanceId::from("bambu"),
            Arc::new(Synthetic {
                streams: Mutex::new(streams),
                ended: Arc::clone(&ended),
            }),
            Clone::clone(&token),
        );
        let fixture = Self {
            hub,
            driver,
            cancel: Some(Box::new(move || token.cancel())),
            peers,
            gates,
            natives,
            ended,
        };
        let _ = timeout(WAIT, async {
            while fixture
                .hub
                .state(&PointId::from("bambu:fixture-printer/progress"))
                .is_none()
            {
                sleep(Duration::from_millis(2)).await;
            }
        })
        .await;
        fixture
    }
    fn call(&self, on: bool, allowed: Arc<AtomicBool>) -> Call {
        let hub = self.hub.clone();
        tokio::spawn(async move {
            hub.command_with_permit(
                &PointId::from("bambu:fixture-printer/light"),
                Value::Bool(on),
                Origin::Ui,
                None,
                None,
                CommandPermit::new(move |_| allowed.load(Ordering::Acquire)),
            )
            .await
        })
    }
    async fn end_seen(&self) -> bool {
        if let Ok(Ok(permit)) = timeout(WAIT, self.ended.acquire()).await {
            permit.forget();
            true
        } else {
            false
        }
    }
    async fn clean(mut self) -> bool {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
        let driver_ok = if let Ok(result) = timeout(WAIT, &mut self.driver).await {
            result.is_ok()
        } else {
            self.driver.abort();
            let _ = (&mut self.driver).await;
            false
        };
        let mut peers_ok = true;
        for peer in &mut self.peers {
            peer.stop();
        }
        for peer in self.peers {
            let mut task = peer.task;
            if let Ok(result) = timeout(WAIT, &mut task).await {
                peers_ok &= matches!(result, Ok(Ok(())));
            } else {
                task.abort();
                let _ = task.await;
                peers_ok = false;
            }
        }
        driver_ok
            && peers_ok
            && self
                .gates
                .iter()
                .all(|gate| gate.dropped.load(Ordering::Acquire))
    }
}
fn live() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(true))
}
fn uncertain_result(
    result: &Result<
        Result<Result<(), CommandError>, tokio::task::JoinError>,
        tokio::time::error::Elapsed,
    >,
) -> bool {
    match result {
        Ok(Ok(Err(error))) => error.to_string().contains(&uncertain()),
        _ => false,
    }
}

#[tokio::test]
async fn bambu_order_pending_keeps_reply_and_report_receipt_live() {
    let f = Fixture::new(&[Mode::Pending]).await;
    let call = f.call(true, live());
    let entered = f.gates[0].seen().await;
    let early = call.is_finished();
    let report_requested = f.peers[0].reports.send(()).await.is_ok();
    sleep(Duration::from_millis(40)).await;
    let state = f
        .hub
        .state(&PointId::from("bambu:fixture-printer/progress"));
    call.abort();
    let caller_collected = call.await.is_err_and(|e| e.is_cancelled());
    let retired = f.end_seen().await;
    let handed = f.gates[0].handed.load(Ordering::Acquire);
    f.gates[0].open();
    let clean = f.clean().await;
    assert!(
        entered
            && !early
            && report_requested
            && state.is_some_and(|sample| sample.value == Value::Int(38))
    );
    assert!(caller_collected && retired && clean);
    assert_eq!(handed, 0);
}

#[tokio::test]
async fn bambu_order_revoke_after_native_pending_is_uncertain_and_collected() {
    let f = Fixture::new(&[Mode::Pending]).await;
    let allowed = live();
    let mut call = f.call(true, Arc::clone(&allowed));
    let entered = f.gates[0].seen().await;
    allowed.store(false, Ordering::Release);
    let result = timeout(WAIT, &mut call).await;
    let retired = f.end_seen().await;
    let handed = f.gates[0].handed.load(Ordering::Acquire);
    if result.is_err() {
        call.abort();
        let _ = call.await;
    }
    let clean = f.clean().await;
    assert!(entered && retired && clean && uncertain_result(&result));
    assert_eq!(handed, 0);
}

#[tokio::test]
async fn bambu_order_partial_revoke_does_not_write_a_tail_or_replay() {
    let f = Fixture::new(&[Mode::Partial, Mode::Open]).await;
    let allowed = live();
    let mut call = f.call(true, Arc::clone(&allowed));
    let entered = f.gates[0].seen().await;
    allowed.store(false, Ordering::Release);
    let result = timeout(WAIT, &mut call).await;
    let retired = f.end_seen().await;
    f.gates[0].open();
    sleep(Duration::from_millis(50)).await;
    let handed = f.gates[0].handed.load(Ordering::Acquire);
    let replayed = f.peers[1].messages.lock().unwrap().len();
    if result.is_err() {
        call.abort();
        let _ = call.await;
    }
    let clean = f.clean().await;
    assert!(entered && retired && clean && uncertain_result(&result));
    assert_eq!(handed, 1);
    assert_eq!(replayed, 0);
}

#[tokio::test]
async fn bambu_order_expiry_stabilizes_native_pending_before_reply() {
    let f = Fixture::new(&[Mode::Pending]).await;
    let started = Instant::now();
    let mut call = f.call(true, live());
    let entered = f.gates[0].seen().await;
    let result = timeout(Duration::from_secs(6), &mut call).await;
    let elapsed = started.elapsed();
    let retired = f.end_seen().await;
    let dropped = f.gates[0].dropped.load(Ordering::Acquire);
    if result.is_err() {
        call.abort();
        let _ = call.await;
    }
    let clean = f.clean().await;
    assert!(entered && retired && dropped && clean && uncertain_result(&result));
    assert!(elapsed < Duration::from_secs(5));
}

#[tokio::test]
async fn bambu_order_flush_pending_retains_outcome_and_capacity() {
    let f = Fixture::new(&[Mode::Flush]).await;
    let mut call = f.call(true, live());
    let entered = f.gates[0].seen().await;
    let early = call.is_finished();
    let handed = f.gates[0].handed.load(Ordering::Acquire);
    f.gates[0].open();
    let result = timeout(WAIT, &mut call).await;
    if result.is_err() {
        call.abort();
        let _ = call.await;
    }
    let clean = f.clean().await;
    assert!(entered && !early && handed > 1 && clean);
    assert!(matches!(result, Ok(Ok(Ok(())))));
}

#[tokio::test]
async fn bambu_order_fifo_and_abandoned_waiter() {
    let f = Fixture::new(&[Mode::Pending]).await;
    let mut a = f.call(true, live());
    let entered = f.gates[0].seen().await;
    let b = f.call(false, live());
    sleep(Duration::from_millis(40)).await;
    b.abort();
    let b_collected = b.await.is_err_and(|e| e.is_cancelled());
    let mut c = f.call(true, live());
    sleep(Duration::from_millis(40)).await;
    f.gates[0].open();
    let ar = timeout(WAIT, &mut a).await;
    let cr = timeout(WAIT, &mut c).await;
    sleep(Duration::from_millis(40)).await;
    let modes: Vec<_> = f.peers[0]
        .messages
        .lock()
        .unwrap()
        .iter()
        .map(|v| v["system"]["led_mode"].clone())
        .collect();
    if ar.is_err() {
        a.abort();
        let _ = a.await;
    }
    if cr.is_err() {
        c.abort();
        let _ = c.await;
    }
    let clean = f.clean().await;
    assert!(
        entered
            && b_collected
            && clean
            && matches!(ar, Ok(Ok(Ok(()))))
            && matches!(cr, Ok(Ok(Ok(()))))
    );
    assert_eq!(modes, vec![json!("on"), json!("on")]);
}

#[tokio::test]
async fn bambu_order_capacity_counts_active_uncollected_result() {
    let f = Fixture::new(&[Mode::Pending]).await;
    let first = f.call(true, live());
    let entered = f.gates[0].seen().await;
    let mut calls = vec![first];
    for _ in 0..CAPACITY {
        calls.push(f.call(false, live()));
    }
    sleep(Duration::from_millis(150)).await;
    let mut refused = 0;
    for call in calls {
        if call.is_finished() {
            if let Ok(Err(error)) = call.await {
                refused += usize::from(
                    error
                        .to_string()
                        .contains(&moli_i18n::tr!("pilotes.ordres.trop")),
                );
            }
        } else {
            call.abort();
            let _ = call.await;
        }
    }
    let clean = f.clean().await;
    assert!(entered && clean);
    assert_eq!(refused, 1);
}

#[tokio::test]
async fn bambu_order_stop_joins_writer_before_classifying() {
    let mut f = Fixture::new(&[Mode::Partial]).await;
    let mut call = f.call(true, live());
    let entered = f.gates[0].seen().await;
    // Supervisor-token cancellation may drop Driver::run before its cleanup.
    // Close the peer to exercise the actual normal session-retirement path.
    f.peers[0].stop();
    let result = timeout(WAIT, &mut call).await;
    let retired = f.end_seen().await;
    if result.is_err() {
        call.abort();
        let _ = call.await;
    }
    let clean = f.clean().await;
    eprintln!(
        "BAMBU-SESSION-STOP entered={entered} retired={retired} clean={clean} result={result:?}"
    );
    assert!(entered && retired && clean && uncertain_result(&result));
}

#[tokio::test]
async fn bambu_order_local_write_is_not_physical_confirmation() {
    let f = Fixture::new(&[Mode::Open]).await;
    let mut call = f.call(true, live());
    let result = timeout(WAIT, &mut call).await;
    let physical = f.hub.state(&PointId::from("bambu:fixture-printer/light"));
    if result.is_err() {
        call.abort();
        let _ = call.await;
    }
    let clean = f.clean().await;
    assert!(clean && matches!(result, Ok(Ok(Ok(())))));
    assert!(physical.is_some_and(|sample| sample.value == Value::Bool(false)));
}

#[tokio::test]
async fn bambu_order_codec_fragmentation_and_packet_limit() {
    let (mut a, mut b) = tokio::io::duplex(4096);
    let bytes = encode(&Packet::ConnAck(ConnAck::new(
        ConnectReturnCode::Success,
        false,
    )))
    .unwrap();
    let sender = tokio::spawn(async move {
        for byte in bytes {
            a.write_all(&[byte]).await?;
            tokio::task::yield_now().await;
        }
        io::Result::Ok(())
    });
    let received = timeout(WAIT, Reader::default().packet(&mut b)).await;
    let joined = sender.await;
    let too_large = encode(&Packet::Publish(Publish::new(
        "fixture",
        QoS::AtMostOnce,
        vec![0; 16 * 1024],
    )));
    assert!(matches!(received, Ok(Ok(Packet::ConnAck(_)))) && matches!(joined, Ok(Ok(()))));
    assert!(too_large.is_err());
}

#[tokio::test]
async fn bambu_order_initialization_refuses_and_stop_collects_connect_writer() {
    let f = Fixture::new(&[Mode::Handshake]).await;
    let mut call = f.call(true, live());
    let started = Instant::now();
    let result = timeout(WAIT, &mut call).await;
    let elapsed = started.elapsed();
    if result.is_err() {
        call.abort();
        let _ = call.await;
    }
    let clean = f.clean().await;
    assert!(clean && matches!(result, Ok(Ok(Err(_)))));
    assert!(elapsed < Duration::from_millis(500));
}

struct Completed {
    stream: Mutex<Option<Stream>>,
    acquired: Mutex<Option<oneshot::Sender<()>>>,
    release: Mutex<Option<oneshot::Receiver<()>>>,
    result: Mutex<Option<oneshot::Sender<bool>>>,
}
impl moli_runtime::Driver for Completed {
    fn kind(&self) -> &'static str {
        "bambu"
    }
    fn run<'a>(
        &'a self,
        ctx: &'a mut DriverCtx,
    ) -> moli_runtime::BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let config = crate::Config {
                host: "127.0.0.1".into(),
                serial: "fixture-printer".into(),
                name: None,
            };
            ctx.upsert_device(crate::device(ctx, &config));
            ctx.ready();
            let Some(request) = ctx.next_command().await else {
                return Ok(());
            };
            let until = request
                .deadline
                .checked_sub(REPLY_MARGIN)
                .unwrap_or(request.deadline);
            let permit = request.send_permit(until);
            let stream = self.stream.lock().unwrap().take().unwrap();
            let (read, output) = tokio::io::split(stream);
            let mut writes = Writes::new(
                output,
                ctx.media_publisher(),
                Arc::new(NativeGate::default()),
            );
            let bytes = encode(&publish(
                "device/fixture-printer/request",
                &payload(&request).map_err(anyhow::Error::msg)?,
            ))?;
            writes.start(bytes, Some(request), Some(permit), until);
            let done = writes.tasks.join_next().await.context("writer missing")?;
            let acquired = self.acquired.lock().unwrap().take();
            if let Some(acquired) = acquired {
                let _ = acquired.send(());
            }
            let release = self.release.lock().unwrap().take();
            if let Some(release) = release {
                let _ = release.await;
            }
            let full = writes.finish(done);
            if let Some(result) = self.result.lock().unwrap().take() {
                let _ = result.send(full);
            }
            writes.close().await;
            drop(read);
            let _ = crate::preparing(ctx, std::future::pending::<()>()).await;
            Ok(())
        })
    }
}

#[tokio::test]
async fn bambu_order_acquired_full_is_kept_after_caller_departure() {
    let hub = Hub::new(HubOptions::default()).unwrap();
    let (stream, _peer) = tokio::io::duplex(4096);
    let (acquired, seen) = oneshot::channel();
    let (release, released) = oneshot::channel();
    let (result, outcome) = oneshot::channel();
    let token = <_>::default();
    let mut driver = spawn_driver(
        &hub,
        InstanceId::from("bambu"),
        Arc::new(Completed {
            stream: Mutex::new(Some(Box::new(stream))),
            acquired: Mutex::new(Some(acquired)),
            release: Mutex::new(Some(released)),
            result: Mutex::new(Some(result)),
        }),
        Clone::clone(&token),
    );
    // Wait for device declaration without accepting a synthetic CommandRequest.
    let ready = timeout(WAIT, async {
        while hub.snapshot().devices.is_empty() {
            sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .is_ok();
    let copy = hub.clone();
    let call = tokio::spawn(async move {
        copy.command(
            &PointId::from("bambu:fixture-printer/light"),
            Value::Bool(true),
            Origin::Ui,
            None,
        )
        .await
    });
    let acquired = timeout(WAIT, seen).await;
    call.abort();
    let caller = call.await;
    let released = release.send(()).is_ok();
    let outcome = timeout(WAIT, outcome).await;
    token.cancel();
    let collected = timeout(WAIT, &mut driver).await;
    if collected.is_err() {
        driver.abort();
        let _ = driver.await;
    }
    assert!(ready && matches!(acquired, Ok(Ok(()))) && released);
    assert!(caller.is_err_and(|error| error.is_cancelled()));
    assert!(matches!(outcome, Ok(Ok(true))) && matches!(collected, Ok(Ok(()))));
}

struct CountWrites(Arc<AtomicUsize>);
impl AsyncWrite for CountWrites {
    fn poll_write(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.0.fetch_add(1, Ordering::AcqRel);
        Poll::Ready(Ok(bytes.len()))
    }
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}
#[tokio::test]
async fn bambu_order_native_gate_covers_writes_initiated_by_tls_read() {
    let f = Fixture::new(&[Mode::Pending]).await;
    let allowed = live();
    let mut call = f.call(true, Arc::clone(&allowed));
    let entered = f.gates[0].seen().await;
    // The same active gate is checked when TLS flushes from its read path too.
    // No TLS or encryption is claimed here: explicitly exercise the native wrapper.
    allowed.store(false, Ordering::Release);
    let polled = Arc::new(AtomicUsize::new(0));
    let mut native = Native {
        inner: CountWrites(Arc::clone(&polled)),
        gate: Arc::clone(&f.natives[0]),
    };
    let blocked = native.write_all(b"fixture-pending-ciphertext").await;
    let calls = polled.load(Ordering::Acquire);
    let result = timeout(WAIT, &mut call).await;
    if result.is_err() {
        call.abort();
        let _ = call.await;
    }
    let clean = f.clean().await;
    assert!(entered && blocked.is_err() && clean && uncertain_result(&result));
    assert_eq!(calls, 0);
}
