//! NOT_RUN: actual Alexa owner/API/auth + owned Hyper over private duplex peers.
//! TLS is not negotiated here; production's below-TLS placement is read in source.
use super::*;
use crate::client::Backend;
use crate::owner::{Observed, Vault};
use http::{Request, StatusCode};
use http_body_util::Full;
use moli_core::{InstanceId, Origin, PointId};
use moli_net::{
    Body,
    owned_http::{self, Control, Error, Reply},
};
use moli_runtime::{CommandError, CommandPermit, Hub, HubOptions, spawn_driver};
use serde_json::{Value as Json, json};
use std::fmt::Write as _;
use std::io;
use std::pin::Pin;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering},
};
use std::task::{Context, Poll, Waker};
use tokio::io::{
    AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _, DuplexStream, ReadBuf,
};
use tokio::sync::{Notify, Semaphore};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};
const WAIT: Duration = Duration::from_secs(2);
#[derive(Clone, Copy)]
enum Mode {
    Open,
    Pending,
    Partial,
    Flush,
}
struct Barrier {
    hold: AtomicBool,
    entered: Semaphore,
    release: Semaphore,
}
impl Barrier {
    fn new(hold: bool) -> Self {
        Self {
            hold: AtomicBool::new(hold),
            entered: Semaphore::new(0),
            release: Semaphore::new(0),
        }
    }
    async fn pass(&self) {
        if self.hold.load(Ordering::Acquire) {
            self.entered.add_permits(1);
            if let Ok(p) = self.release.acquire().await {
                p.forget();
            }
        }
    }
    fn open(&self) {
        self.hold.store(false, Ordering::Release);
        self.release.add_permits(1024);
    }
}
async fn seen(s: &Semaphore) -> bool {
    if let Ok(Ok(p)) = timeout(WAIT, s.acquire()).await {
        p.forget();
        true
    } else {
        false
    }
}
struct NativeGate {
    mode: Mode,
    released: AtomicBool,
    entered: Semaphore,
    first: AtomicBool,
    waker: Mutex<Option<Waker>>,
    written: AtomicUsize,
}
impl NativeGate {
    fn new(mode: Mode) -> Arc<Self> {
        Arc::new(Self {
            mode,
            released: AtomicBool::new(false),
            entered: Semaphore::new(0),
            first: AtomicBool::new(false),
            waker: Mutex::new(None),
            written: AtomicUsize::new(0),
        })
    }
    fn wait(&self, cx: &Context<'_>) {
        *self.waker.lock().unwrap() = Some(cx.waker().clone());
        if !self.first.swap(true, Ordering::AcqRel) {
            self.entered.add_permits(1);
        }
    }
    fn open(&self) {
        self.released.store(true, Ordering::Release);
        if let Some(w) = self.waker.lock().unwrap().take() {
            w.wake();
        }
    }
}
struct Channel {
    inner: DuplexStream,
    gate: Option<Arc<NativeGate>>,
}
impl AsyncRead for Channel {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        b: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, b)
    }
}
impl AsyncWrite for Channel {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        let mut short = false;
        if let Some(g) = &this.gate
            && !g.released.load(Ordering::Acquire)
        {
            match g.mode {
                Mode::Pending => {
                    g.wait(cx);
                    return Poll::Pending;
                }
                Mode::Partial if g.written.load(Ordering::Acquire) > 0 => {
                    g.wait(cx);
                    return Poll::Pending;
                }
                Mode::Partial => short = true,
                _ => {}
            }
        }
        let bytes = if short { &bytes[..1] } else { bytes };
        let result = Pin::new(&mut this.inner).poll_write(cx, bytes);
        if let (Some(g), Poll::Ready(Ok(n))) = (&this.gate, &result) {
            g.written.fetch_add(*n, Ordering::AcqRel);
        }
        result
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        if let Some(g) = &this.gate
            && matches!(g.mode, Mode::Flush)
            && !g.released.load(Ordering::Acquire)
        {
            g.wait(cx);
            return Poll::Pending;
        }
        Pin::new(&mut this.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
#[derive(Clone)]
struct Record {
    host: String,
    path: String,
    headers: String,
    body: Json,
}
struct Wire {
    native_path: Option<String>,
    gate: Arc<NativeGate>,
    response_path: Option<String>,
    response: Barrier,
    records: Mutex<Vec<Record>>,
    peers: Mutex<Vec<JoinHandle<io::Result<()>>>>,
    controls: Mutex<Vec<(String, Arc<Control>)>>,
    events: Mutex<Vec<Observed>>,
    closed: AtomicBool,
    preview_401: AtomicBool,
    cookies_invalid: AtomicBool,
    register_refused: AtomicBool,
    grouped: AtomicBool,
    done: Semaphore,
    returned: AtomicU8,
    shutdown: Mutex<Option<moli_runtime::DriverShutdown>>,
    register_return: Barrier,
    connect: Barrier,
}
impl Wire {
    fn new(path: Option<&str>, mode: Mode, response: Option<&str>) -> Arc<Self> {
        Arc::new(Self {
            native_path: path.map(str::to_owned),
            gate: NativeGate::new(mode),
            response_path: response.map(str::to_owned),
            response: Barrier::new(response.is_some()),
            records: Mutex::new(Vec::new()),
            peers: Mutex::new(Vec::new()),
            controls: Mutex::new(Vec::new()),
            events: Mutex::new(Vec::new()),
            closed: AtomicBool::new(false),
            preview_401: AtomicBool::new(false),
            cookies_invalid: AtomicBool::new(false),
            register_refused: AtomicBool::new(false),
            grouped: AtomicBool::new(false),
            done: Semaphore::new(0),
            returned: AtomicU8::new(0),
            shutdown: Mutex::new(None),
            register_return: Barrier::new(false),
            connect: Barrier::new(false),
        })
    }
    fn count(&self, path: &str) -> usize {
        self.records
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.path == path)
            .count()
    }
    fn full(&self, path: &str) -> bool {
        self.controls
            .lock()
            .unwrap()
            .iter()
            .any(|(p, c)| p == path && c.snapshot().frame_full)
    }
    fn retire_all(&self) {
        self.closed.store(true, Ordering::Release);
        for (_, c) in self.controls.lock().unwrap().iter() {
            c.retire();
        }
        self.gate.open();
        self.response.open();
        self.register_return.open();
        self.connect.open();
    }
    fn answer(&self, path: &str, input: &Json) -> (u16, Vec<(&'static str, &'static str)>, Json) {
        if path == "/ap/exchangetoken/cookies" {
            if self.cookies_invalid.load(Ordering::Acquire) {
                return (400, vec![], json!({"error":"invalid_grant"}));
            }
            return (
                200,
                vec![],
                json!({"response":{"tokens":{"cookies":{".amazon.fr":[{"Name":"session-id","Value":"fixture-session"}]}}}}),
            );
        }
        if path == "/auth/register" && self.register_refused.load(Ordering::Acquire) {
            return (
                200,
                vec![],
                json!({"response":{"error":{"message":"fixture-code"}}}),
            );
        }
        if path == "/auth/register" {
            return (
                200,
                vec![],
                json!({"response":{"success":{"tokens":{"bearer":{"refresh_token":"fixture-registered-refresh"}}}}}),
            );
        }
        if path == "/api/language" {
            return (
                200,
                vec![("set-cookie", "csrf=fixture-csrf; Path=/; Secure")],
                json!({}),
            );
        }
        if path == "/api/users/me" {
            return (200, vec![], json!({"id":"fixture-customer"}));
        }
        if path == "/api/devices-v2/device" {
            let mut devices = vec![
                json!({"serialNumber":"fixture-speaker","deviceType":"fixture-type","deviceFamily":"ECHO","accountName":"Fixture","online":true,"capabilities":["AUDIO_PLAYER"]}),
            ];
            if self.grouped.load(Ordering::Acquire) {
                devices.push(json!({"serialNumber":"fixture-member","deviceType":"fixture-type","deviceFamily":"ECHO","accountName":"Fixture member","online":true,"capabilities":["AUDIO_PLAYER"]}));
                devices.push(json!({"serialNumber":"fixture-group","deviceType":"fixture-group-type","deviceFamily":"WHA","accountName":"Fixture group","clusterMembers":["fixture-speaker","fixture-member"],"online":true}));
            }
            return (200, vec![], json!({"devices":devices}));
        }
        if path == "/api/behaviors/entities" {
            return (200, vec![], json!([]));
        }
        if path == "/api/np/player" {
            return (
                200,
                vec![],
                json!({"playerInfo":{"state":"PAUSED","infoText":{"title":"fixture-title","subText1":"fixture-artist"},"volume":{"volume":25}}}),
            );
        }
        if path.ends_with("allDeviceVolumes") {
            return (
                200,
                vec![],
                json!({"volumes":[{"dsn":"fixture-speaker","speakerVolume":25}]}),
            );
        }
        if path == "/api/behaviors/operation/validate" {
            let p = input["operationPayload"]
                .as_str()
                .and_then(|s| serde_json::from_str::<Json>(s).ok())
                .unwrap_or(Json::Null);
            return (200, vec![], json!({"result":"VALID","operationPayload":p}));
        }
        if path == "/api/behaviors/preview" && self.preview_401.swap(false, Ordering::AcqRel) {
            return (401, vec![], json!({}));
        }
        (200, vec![], json!({}))
    }
}
struct WireBackend(Arc<Wire>);
impl Backend for WireBackend {
    fn request<'a>(
        &'a self,
        host: &'a str,
        request: Request<Full<Body>>,
        control: Arc<Control>,
        limit: Duration,
        max: usize,
    ) -> BoxFuture<'a, Result<Reply, Error>> {
        Box::pin(async move {
            if self.0.closed.load(Ordering::Acquire) {
                return Err(Error::BeforeSend);
            }
            let path = request.uri().path().to_owned();
            let wire = Arc::clone(&self.0);
            wire.controls
                .lock()
                .unwrap()
                .push((path.clone(), Arc::clone(&control)));
            // Explicit pre-handshake fixture. Like a connect/TLS wait, it is not
            // released by the native-write fence; its owner must remain visible.
            wire.connect.pass().await;
            let (client, mut peer) = tokio::io::duplex(65536);
            let gate = if wire.native_path.as_ref() == Some(&path) {
                Some(Arc::clone(&wire.gate))
            } else {
                None
            };
            let host_record = host.to_owned();
            let path_record = path.clone();
            let server_wire = Arc::clone(&wire);
            let server = tokio::spawn(async move {
                let mut bytes = Vec::new();
                let mut head_end = None;
                let mut expected = 0;
                loop {
                    let mut buf = [0; 2048];
                    let n = peer.read(&mut buf).await?;
                    if n == 0 {
                        return Ok(());
                    }
                    bytes.extend_from_slice(&buf[..n]);
                    if bytes.len() > 65536 {
                        return Err(io::Error::from(io::ErrorKind::InvalidData));
                    }
                    if head_end.is_none()
                        && let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n")
                    {
                        expected = String::from_utf8_lossy(&bytes[..end])
                            .lines()
                            .find_map(|l| {
                                l.split_once(':')
                                    .filter(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                                    .and_then(|(_, v)| v.trim().parse::<usize>().ok())
                            })
                            .unwrap_or(0);
                        head_end = Some(end + 4);
                    }
                    if head_end.is_some_and(|end| bytes.len() >= end + expected) {
                        break;
                    }
                }
                let end = head_end.unwrap();
                let body: Json =
                    serde_json::from_slice(&bytes[end..end + expected]).unwrap_or(Json::Null);
                server_wire.records.lock().unwrap().push(Record {
                    host: host_record,
                    path: path_record.clone(),
                    headers: String::from_utf8_lossy(&bytes[..end]).into_owned(),
                    body: body.clone(),
                });
                if server_wire.response_path.as_ref() == Some(&path_record) {
                    server_wire.response.pass().await;
                }
                let (status, headers, body) = server_wire.answer(&path_record, &body);
                let data = body.to_string();
                let mut response = format!(
                    "HTTP/1.1 {status} Fixture\r\nContent-Length: {}\r\n",
                    data.len()
                );
                for (k, v) in headers {
                    write!(response, "{k}: {v}\r\n").unwrap();
                }
                response.push_str("\r\n");
                response.push_str(&data);
                if peer.write_all(response.as_bytes()).await.is_ok() {
                    let mut buf = [0; 1024];
                    while peer.read(&mut buf).await.unwrap_or(0) > 0 {}
                }
                Ok(())
            });
            wire.peers.lock().unwrap().push(server);
            let result = owned_http::exchange_on_io(
                Channel {
                    inner: client,
                    gate,
                },
                host,
                request,
                control,
                limit,
                max,
            )
            .await;
            if path == "/auth/register" && result.is_ok() {
                wire.register_return.pass().await;
            }
            result
        })
    }
}
struct Store {
    values: Mutex<std::collections::HashMap<String, String>>,
    writing: Barrier,
    forget: Barrier,
    forget_error: AtomicBool,
    forgot: AtomicUsize,
    admitted: AtomicUsize,
    finished: AtomicUsize,
    error_at: AtomicUsize,
    serial_after_cancel: AtomicBool,
    shutdown: Mutex<Option<moli_runtime::DriverShutdown>>,
    forget_result: AtomicU8,
}
impl Store {
    fn new(refresh: bool) -> Arc<Self> {
        let mut values = std::collections::HashMap::new();
        if refresh {
            values.insert(REFRESH.into(), "fixture-refresh".into());
        }
        Arc::new(Self {
            values: Mutex::new(values),
            writing: Barrier::new(false),
            forget: Barrier::new(false),
            forget_error: AtomicBool::new(false),
            forgot: AtomicUsize::new(0),
            admitted: AtomicUsize::new(0),
            finished: AtomicUsize::new(0),
            error_at: AtomicUsize::new(0),
            serial_after_cancel: AtomicBool::new(false),
            shutdown: Mutex::new(None),
            forget_result: AtomicU8::new(0),
        })
    }
}
impl Vault for Store {
    fn get(&self, key: &str) -> Option<String> {
        self.values.lock().unwrap().get(key).cloned()
    }
    fn store<'a>(&'a self, key: &'a str, value: &'a str) -> BoxFuture<'a, io::Result<()>> {
        let number = self.admitted.fetch_add(1, Ordering::AcqRel) + 1;
        if key == SERIAL
            && self
                .shutdown
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(moli_runtime::DriverShutdown::requested)
        {
            self.serial_after_cancel.store(true, Ordering::Release);
        }
        Box::pin(async move {
            self.writing.pass().await;
            self.finished.fetch_add(1, Ordering::AcqRel);
            if self.error_at.load(Ordering::Acquire) == number {
                return Err(io::Error::other("fixture store failure"));
            }
            self.values.lock().unwrap().insert(key.into(), value.into());
            Ok(())
        })
    }
    fn forget<'a>(&'a self, key: &'a str) -> BoxFuture<'a, io::Result<bool>> {
        Box::pin(async move {
            self.forget.pass().await;
            if self.forget_error.load(Ordering::Acquire) {
                self.forget_result.store(3, Ordering::Release);
                return Err(io::Error::other("fixture vault failure"));
            }
            self.forgot.fetch_add(1, Ordering::AcqRel);
            let removed = self.values.lock().unwrap().remove(key).is_some();
            self.forget_result
                .store(if removed { 1 } else { 2 }, Ordering::Release);
            Ok(removed)
        })
    }
}
struct DriverFixture {
    wire: Arc<Wire>,
    vault: Arc<Store>,
    stop: Arc<Notify>,
    poll: Arc<Notify>,
}
impl Driver for DriverFixture {
    fn kind(&self) -> &'static str {
        "alexa"
    }
    fn shutdown_grace(&self) -> Option<Duration> {
        Alexa::new(Config {
            domain: "amazon.fr".into(),
            music: String::new(),
        })
        .shutdown_grace()
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            *self.wire.shutdown.lock().unwrap() = Some(ctx.shutdown_signal());
            *self.vault.shutdown.lock().unwrap() = Some(ctx.shutdown_signal());
            let events = Arc::clone(&self.wire);
            let feedback = crate::owner::Feedback {
                emit: Arc::new(move |event| events.events.lock().unwrap().push(event)),
            };
            let backend = Arc::new(WireBackend(Arc::clone(&self.wire)));
            let vault: Arc<dyn Vault> = self.vault.clone();
            let result = crate::owner::run_using(
                &Config {
                    domain: "amazon.fr".into(),
                    music: "AMAZON_MUSIC".into(),
                },
                ctx,
                backend,
                vault,
                Some(feedback),
                Some(Arc::clone(&self.stop)),
                Some(Arc::clone(&self.poll)),
            )
            .await;
            self.wire
                .returned
                .store(if result.is_ok() { 1 } else { 2 }, Ordering::Release);
            self.wire.done.add_permits(1);
            ctx.cancelled().await;
            ctx.shutdown_collected();
            Ok(())
        })
    }
}
type Call = JoinHandle<Result<(), CommandError>>;
struct Fixture {
    hub: Hub,
    wire: Arc<Wire>,
    store: Arc<Store>,
    stop: Arc<Notify>,
    poll: Arc<Notify>,
    driver: JoinHandle<()>,
    cancel: Box<dyn Fn() + Send>,
}
impl Fixture {
    async fn new(wire: Arc<Wire>, store: Arc<Store>, ready: bool) -> Self {
        let hub = Hub::new(HubOptions::default()).unwrap();
        let token = <_>::default();
        let stop = Arc::new(Notify::new());
        let poll = Arc::new(Notify::new());
        let driver = spawn_driver(
            &hub,
            InstanceId::from("fixture"),
            Arc::new(DriverFixture {
                wire: Arc::clone(&wire),
                vault: Arc::clone(&store),
                stop: Arc::clone(&stop),
                poll: Arc::clone(&poll),
            }),
            Clone::clone(&token),
        );
        let f = Self {
            hub,
            wire,
            store,
            stop,
            poll,
            driver,
            cancel: Box::new(move || token.cancel()),
        };
        let _ = wait(|| {
            if ready {
                f.hub
                    .snapshot()
                    .devices
                    .iter()
                    .any(|d| d.device.id == DeviceId::from("fixture:fixture-speaker"))
                    && f.hub
                        .state(&PointId::from("fixture:account/status"))
                        .is_some_and(|s| s.value == Value::from("connected"))
            } else {
                !f.hub.snapshot().devices.is_empty()
            }
        })
        .await;
        f
    }
    fn call(&self, key: &str, value: Value, allowed: Arc<AtomicBool>) -> Call {
        let hub = self.hub.clone();
        let point = PointId::from(format!("fixture:fixture-speaker/{key}"));
        tokio::spawn(async move {
            hub.command_with_permit(
                &point,
                value,
                Origin::Ui,
                None,
                None,
                CommandPermit::new(move |_| allowed.load(Ordering::Acquire)),
            )
            .await
        })
    }
    async fn tagged(&self, sequence: u64, value: i64) -> (Call, bool) {
        let hub = self.hub.clone();
        let id = format!("00000000000000000000000000000001:{sequence}");
        let expected = id.clone();
        let call = tokio::spawn(async move {
            hub.command_correlated_with_permit(
                &PointId::from("fixture:fixture-speaker/volume"),
                Value::Int(value),
                Origin::Ui,
                None,
                Some(id),
                CommandPermit::new(|_| true),
            )
            .await
        });
        let admitted = wait(|| {
            self.wire
                .events
                .lock()
                .unwrap()
                .iter()
                .any(|e| e.correlation.as_deref() == Some(expected.as_str()))
        })
        .await;
        (call, admitted)
    }
    fn register(&self) -> Call {
        let hub = self.hub.clone();
        tokio::spawn(async move {
            hub.command(&PointId::from("fixture:account/sign_in"),Value::from("https://www.amazon.com/ap/maplanding?openid.oa2.authorization_code=fixture-code"),Origin::Ui,None).await
        })
    }
    async fn clean(mut self) -> bool {
        self.wire.retire_all();
        self.store.writing.open();
        self.store.forget.open();
        self.stop.notify_one();
        let normal = self.wire.returned.load(Ordering::Acquire) != 0 || seen(&self.wire.done).await;
        (self.cancel)();
        let joined = if let Ok(r) = timeout(WAIT, &mut self.driver).await {
            r.is_ok()
        } else {
            self.driver.abort();
            let _ = self.driver.await;
            false
        };
        let tasks = std::mem::take(&mut *self.wire.peers.lock().unwrap());
        let mut peers = true;
        for mut task in tasks {
            match timeout(WAIT, &mut task).await {
                Ok(Ok(Ok(()))) => {}
                Ok(_) => peers = false,
                Err(_) => {
                    task.abort();
                    let _ = task.await;
                    peers = false;
                }
            }
        }
        normal
            && joined
            && peers
            && self
                .wire
                .controls
                .lock()
                .unwrap()
                .iter()
                .all(|(_, c)| c.snapshot().terminal)
    }
}
async fn wait(condition: impl Fn() -> bool) -> bool {
    timeout(WAIT, async {
        while !condition() {
            sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .is_ok()
}
fn live() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(true))
}
async fn outcome(call: &mut Call) -> Option<Result<(), CommandError>> {
    match timeout(Duration::from_secs(6), &mut *call).await {
        Ok(Ok(r)) => Some(r),
        Ok(Err(_)) => None,
        Err(_) => {
            call.abort();
            let _ = call.await;
            None
        }
    }
}

#[tokio::test]
async fn alexa_owned_native_pending_revocation_has_no_late_bytes() {
    let wire = Wire::new(Some("/api/behaviors/preview"), Mode::Pending, None);
    let f = Fixture::new(Arc::clone(&wire), Store::new(true), true).await;
    let allowed = live();
    let mut call = f.call("volume", Value::Int(25), Arc::clone(&allowed));
    let entered = seen(&wire.gate.entered).await;
    allowed.store(false, Ordering::Release);
    let result = outcome(&mut call).await;
    let clean = f.clean().await;
    assert!(entered && clean && matches!(result, Some(Err(_))));
    assert_eq!(wire.gate.written.load(Ordering::Acquire), 0);
    assert_eq!(wire.count("/api/behaviors/preview"), 0);
}
#[tokio::test]
async fn alexa_owned_partial_is_uncertain_after_collection() {
    let wire = Wire::new(Some("/api/behaviors/preview"), Mode::Partial, None);
    let f = Fixture::new(Arc::clone(&wire), Store::new(true), true).await;
    let allowed = live();
    let mut call = f.call("volume", Value::Int(25), Arc::clone(&allowed));
    let entered = seen(&wire.gate.entered).await;
    allowed.store(false, Ordering::Release);
    let result = outcome(&mut call).await;
    let clean = f.clean().await;
    assert!(
        entered
            && clean
            && matches!(result,Some(Err(ref e)) if e.to_string().contains(&moli_i18n::tr!("pilotes.ordres.liaison_perdue")))
    );
    assert_eq!(wire.gate.written.load(Ordering::Acquire), 1);
}
#[tokio::test]
async fn alexa_owned_full_keeps_acquired_result_after_real_caller_abort() {
    let wire = Wire::new(None, Mode::Open, Some("/api/behaviors/preview"));
    let f = Fixture::new(Arc::clone(&wire), Store::new(true), true).await;
    let call = f.call("volume", Value::Int(25), live());
    let received = seen(&wire.response.entered).await;
    let full = wait(|| wire.full("/api/behaviors/preview")).await;
    call.abort();
    let caller = call.await;
    wire.response.open();
    let acquired = wait(|| {
        wire.events.lock().unwrap().iter().any(|e| {
            e.point == PointId::from("fixture:fixture-speaker/volume")
                && e.accepted
                && e.transport.native_full
        })
    })
    .await;
    let clean = f.clean().await;
    assert!(received && full && acquired && clean && caller.is_err_and(|e| e.is_cancelled()));
}
#[tokio::test]
async fn alexa_owned_expired_session_renews_without_replaying_order() {
    let wire = Wire::new(None, Mode::Open, None);
    wire.preview_401.store(true, Ordering::Release);
    let f = Fixture::new(Arc::clone(&wire), Store::new(true), true).await;
    let mut call = f.call("volume", Value::Int(25), live());
    let result = outcome(&mut call).await;
    let renewed = wait(|| wire.count("/ap/exchangetoken/cookies") >= 2).await;
    let clean = f.clean().await;
    assert!(renewed && clean && matches!(result, Some(Err(_))));
    assert_eq!(wire.count("/api/behaviors/preview"), 1);
}
#[tokio::test]
async fn alexa_owned_validation_full_never_authorizes_preview_after_abandon() {
    let wire = Wire::new(None, Mode::Open, Some("/api/behaviors/operation/validate"));
    let f = Fixture::new(Arc::clone(&wire), Store::new(true), true).await;
    let call = f.call("play", Value::from("fixture music"), live());
    let received = seen(&wire.response.entered).await;
    call.abort();
    let caller = call.await;
    wire.response.open();
    let finished = wait(|| wire.events.lock().unwrap().iter().any(|e| e.completed)).await;
    let clean = f.clean().await;
    assert!(received && finished && clean && caller.is_err_and(|e| e.is_cancelled()));
    assert_eq!(wire.count("/api/behaviors/preview"), 0);
}
#[tokio::test]
async fn alexa_owned_cookie_wait_serves_refusals_and_collects() {
    let wire = Wire::new(Some("/ap/exchangetoken/cookies"), Mode::Pending, None);
    let f = Fixture::new(Arc::clone(&wire), Store::new(true), false).await;
    let entered = seen(&wire.gate.entered).await;
    let mut call = f.register();
    let result = outcome(&mut call).await;
    let clean = f.clean().await;
    assert!(
        entered
            && clean
            && matches!(result,Some(Err(ref e)) if e.to_string().contains(&moli_i18n::tr!("pilotes.alexa.pas_connecte")))
    );
    assert_eq!(wire.gate.written.load(Ordering::Acquire), 0);
}
#[tokio::test]
async fn alexa_owned_csrf_wait_does_not_hide_commands() {
    let wire = Wire::new(Some("/api/language"), Mode::Pending, None);
    let f = Fixture::new(Arc::clone(&wire), Store::new(true), false).await;
    let entered = seen(&wire.gate.entered).await;
    let mut call = f.register();
    let result = outcome(&mut call).await;
    let clean = f.clean().await;
    assert!(
        entered
            && clean
            && matches!(result,Some(Err(ref e)) if e.to_string().contains(&moli_i18n::tr!("pilotes.alexa.pas_connecte")))
    );
}
#[tokio::test]
async fn alexa_owned_register_abort_before_native_prevents_registration() {
    let wire = Wire::new(Some("/auth/register"), Mode::Pending, None);
    let store = Store::new(false);
    let f = Fixture::new(Arc::clone(&wire), Arc::clone(&store), false).await;
    let page = wait(|| {
        f.hub
            .state(&PointId::from("fixture:account/sign_in_url"))
            .is_some_and(|s| matches!(&s.value,Value::Text(v) if v.starts_with("https://")))
    })
    .await;
    let call = f.register();
    let entered = seen(&wire.gate.entered).await;
    call.abort();
    let caller = call.await;
    let ended = wait(|| wire.events.lock().unwrap().iter().any(|e| e.completed)).await;
    let clean = f.clean().await;
    assert!(page && entered && ended && clean && caller.is_err_and(|e| e.is_cancelled()));
    assert_eq!(wire.count("/auth/register"), 0);
    assert!(store.get(REFRESH).is_none());
}
#[tokio::test]
async fn alexa_owned_forget_wait_is_owned_and_error_is_not_success() {
    let wire = Wire::new(None, Mode::Open, None);
    wire.cookies_invalid.store(true, Ordering::Release);
    let store = Store::new(true);
    store.forget.hold.store(true, Ordering::Release);
    store.forget_error.store(true, Ordering::Release);
    let f = Fixture::new(Arc::clone(&wire), Arc::clone(&store), false).await;
    let entered = seen(&store.forget.entered).await;
    let mut call = f.register();
    let result = outcome(&mut call).await;
    store.forget.open();
    let returned = wait(|| wire.returned.load(Ordering::Acquire) == 2).await;
    let clean = f.clean().await;
    assert!(
        entered
            && returned
            && clean
            && matches!(result,Some(Err(ref e)) if e.to_string().contains(&moli_i18n::tr!("pilotes.alexa.pas_connecte")))
    );
    assert_eq!(store.forgot.load(Ordering::Acquire), 0);
    assert!(store.get(REFRESH).is_some());
}
#[tokio::test]
async fn alexa_owned_request_headers_body_and_guard_84_remain_real() {
    let wire = Wire::new(None, Mode::Open, None);
    let f = Fixture::new(Arc::clone(&wire), Store::new(true), true).await;
    let hub = f.hub.clone();
    let held = hub
        .command(
            &PointId::from("fixture:fixture-speaker/command"),
            Value::from("fixture action"),
            Origin::Assistant,
            None,
        )
        .await;
    let mut call = f.call("say", Value::from("fixture phrase"), live());
    let result = outcome(&mut call).await;
    let record = wire
        .records
        .lock()
        .unwrap()
        .iter()
        .find(|r| r.path == "/api/behaviors/preview")
        .cloned();
    let clean = f.clean().await;
    assert!(
        clean
            && matches!(held, Err(CommandError::NeedsApproval { .. }))
            && matches!(result, Some(Ok(())))
    );
    let record = record.unwrap();
    assert_eq!(record.host, "alexa.amazon.fr");
    assert!(record.headers.to_lowercase().contains("csrf: fixture-csrf"));
    assert!(record.headers.contains("fixture-session"));
    assert_eq!(record.body["status"], "ENABLED");
    assert!(
        record.body["sequenceJson"]
            .as_str()
            .unwrap()
            .contains("Alexa.Speak")
    );
}

#[tokio::test]
async fn alexa_owned_capacity_includes_active_and_queued_real_requests() {
    let wire = Wire::new(Some("/api/behaviors/preview"), Mode::Pending, None);
    let f = Fixture::new(Arc::clone(&wire), Store::new(true), true).await;
    let mut calls = Vec::new();
    let mut admitted = true;
    for seq in 1..=65 {
        let (call, seen) = f.tagged(seq, 25).await;
        admitted &= seen;
        calls.push(call);
    }
    let mut last = calls.pop().unwrap();
    let busy = outcome(&mut last).await;
    for call in calls {
        call.abort();
        let _ = call.await;
    }
    let clean = f.clean().await;
    assert!(
        admitted
            && clean
            && matches!(busy,Some(Err(ref e)) if e.to_string().contains(&moli_i18n::tr!("pilotes.ordres.trop")))
    );
}
#[tokio::test]
async fn alexa_owned_fifo_transmits_distinct_values_and_skips_abandoned_waiter() {
    let wire = Wire::new(Some("/api/behaviors/preview"), Mode::Pending, None);
    let f = Fixture::new(Arc::clone(&wire), Store::new(true), true).await;
    let (mut a, first) = f.tagged(1, 25).await;
    let entered = seen(&wire.gate.entered).await;
    let (b, second) = f.tagged(2, 75).await;
    let (mut c, third) = f.tagged(3, 50).await;
    b.abort();
    let cancelled = b.await;
    wire.gate.open();
    let ar = outcome(&mut a).await;
    let cr = outcome(&mut c).await;
    let values: Vec<_> = wire
        .records
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r.path == "/api/behaviors/preview")
        .filter_map(|r| r.body["sequenceJson"].as_str())
        .filter_map(|s| serde_json::from_str::<Json>(s).ok())
        .map(|v| v["startNode"]["operationPayload"]["value"].clone())
        .collect();
    let clean = f.clean().await;
    assert!(
        first && second && third && entered && clean && cancelled.is_err_and(|e| e.is_cancelled())
    );
    assert!(matches!(ar, Some(Ok(()))) && matches!(cr, Some(Ok(()))));
    assert_eq!(values, vec![json!(25), json!(50)]);
}
#[tokio::test]
async fn alexa_owned_real_report_is_received_while_native_writer_is_pending() {
    let wire = Wire::new(Some("/api/behaviors/preview"), Mode::Pending, None);
    let f = Fixture::new(Arc::clone(&wire), Store::new(true), true).await;
    let allowed = live();
    let mut call = f.call("volume", Value::Int(25), Arc::clone(&allowed));
    let entered = seen(&wire.gate.entered).await;
    f.poll.notify_one();
    let reported = wait(|| {
        f.hub
            .state(&PointId::from("fixture:fixture-speaker/title"))
            .is_some_and(|s| s.value == Value::from("fixture-title"))
    })
    .await;
    let pending = !call.is_finished();
    allowed.store(false, Ordering::Release);
    let result = outcome(&mut call).await;
    let clean = f.clean().await;
    assert!(entered && reported && pending && clean && matches!(result, Some(Err(_))));
    assert!(wire.count("/api/np/player") > 0);
}
#[tokio::test]
async fn alexa_owned_registration_rejection_keeps_private_code_out_of_audit() {
    let wire = Wire::new(None, Mode::Open, None);
    wire.register_refused.store(true, Ordering::Release);
    let f = Fixture::new(Arc::clone(&wire), Store::new(false), false).await;
    let page = wait(|| {
        f.hub
            .state(&PointId::from("fixture:account/sign_in_url"))
            .is_some_and(|s| matches!(&s.value,Value::Text(v) if v.starts_with("https://")))
    })
    .await;
    let mut call = f.register();
    let result = outcome(&mut call).await;
    let journal = serde_json::to_string(&f.hub.journal(10)).unwrap();
    let clean = f.clean().await;
    assert!(
        page && clean
            && matches!(result,Some(Err(ref e)) if !e.to_string().contains("fixture-code"))
    );
    assert!(!journal.contains("fixture-code"));
    assert_eq!(wire.count("/auth/register"), 1);
}

#[tokio::test]
async fn alexa_owned_expiry_retires_pending_transport_before_outcome() {
    let wire = Wire::new(Some("/api/behaviors/preview"), Mode::Pending, None);
    let f = Fixture::new(Arc::clone(&wire), Store::new(true), true).await;
    let mut call = f.call("volume", Value::Int(25), live());
    let entered = seen(&wire.gate.entered).await;
    let result = outcome(&mut call).await;
    let terminal = wire
        .controls
        .lock()
        .unwrap()
        .iter()
        .filter(|(p, _)| p == "/api/behaviors/preview")
        .all(|(_, c)| c.snapshot().terminal);
    let clean = f.clean().await;
    assert!(
        entered
            && terminal
            && clean
            && matches!(result,Some(Err(ref e)) if e.to_string().contains(&moli_i18n::tr!("pilotes.ordres.liaison_perdue")))
    );
    assert_eq!(wire.gate.written.load(Ordering::Acquire), 0);
}
#[tokio::test]
async fn alexa_owned_flush_pending_is_not_reported_as_full() {
    let wire = Wire::new(Some("/api/behaviors/preview"), Mode::Flush, None);
    let f = Fixture::new(Arc::clone(&wire), Store::new(true), true).await;
    let mut call = f.call("volume", Value::Int(25), live());
    let entered = seen(&wire.gate.entered).await;
    let early = call.is_finished();
    let full = wire.full("/api/behaviors/preview");
    wire.gate.open();
    let result = outcome(&mut call).await;
    let clean = f.clean().await;
    assert!(entered && !early && !full && clean && matches!(result, Some(Ok(()))));
}
#[tokio::test]
async fn alexa_owned_group_payload_and_readonly_volume_are_preserved() {
    let wire = Wire::new(None, Mode::Open, None);
    wire.grouped.store(true, Ordering::Release);
    let f = Fixture::new(Arc::clone(&wire), Store::new(true), true).await;
    let denied = f
        .hub
        .command(
            &PointId::from("fixture:fixture-group/volume"),
            Value::Int(25),
            Origin::Ui,
            None,
        )
        .await;
    let hub = f.hub.clone();
    let mut call = tokio::spawn(async move {
        hub.command(
            &PointId::from("fixture:fixture-group/say"),
            Value::from("fixture group phrase"),
            Origin::Ui,
            None,
        )
        .await
    });
    let result = outcome(&mut call).await;
    let records = wire.records.lock().unwrap().clone();
    let clean = f.clean().await;
    assert!(clean && denied.is_err() && matches!(result, Some(Ok(()))));
    let sequence = records
        .iter()
        .filter(|r| r.path == "/api/behaviors/preview")
        .find_map(|r| r.body["sequenceJson"].as_str())
        .and_then(|s| serde_json::from_str::<Json>(s).ok())
        .unwrap();
    assert_eq!(
        sequence["startNode"]["nodesToExecute"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}
#[tokio::test]
async fn alexa_owned_registration_store_wait_keeps_owner_and_serves_busy() {
    let wire = Wire::new(None, Mode::Open, None);
    let store = Store::new(false);
    store.writing.hold.store(true, Ordering::Release);
    let f = Fixture::new(Arc::clone(&wire), Arc::clone(&store), false).await;
    let page = wait(|| {
        f.hub
            .state(&PointId::from("fixture:account/sign_in_url"))
            .is_some_and(|s| matches!(&s.value,Value::Text(v) if v.starts_with("https://")))
    })
    .await;
    let mut first = f.register();
    let entered = seen(&store.writing.entered).await;
    let mut second = f.register();
    let busy = outcome(&mut second).await;
    store.writing.open();
    let result = outcome(&mut first).await;
    let clean = f.clean().await;
    assert!(
        page && entered
            && clean
            && matches!(busy,Some(Err(ref e)) if e.to_string().contains(&moli_i18n::tr!("pilotes.ordres.trop")))
            && matches!(result, Some(Ok(())))
    );
    assert!(store.get(REFRESH).is_some());
    assert_eq!(wire.count("/auth/register"), 1);
}
#[tokio::test]
async fn alexa_owned_r1_register_nonfull_store_pending_replies_before_hub_timeout() {
    let wire = Wire::new(Some("/auth/register"), Mode::Flush, None);
    let store = Store::new(false);
    store.writing.hold.store(true, Ordering::Release);
    let f = Fixture::new(Arc::clone(&wire), Arc::clone(&store), false).await;
    let page = wait(|| {
        f.hub
            .state(&PointId::from("fixture:account/sign_in_url"))
            .is_some_and(|s| matches!(&s.value, Value::Text(v) if v.starts_with("https://")))
    })
    .await;
    let mut first = f.register();
    let entered = seen(&wire.gate.entered).await;
    // Hub's five-second deadline starts before this native flush is reached.
    let past_hub_deadline = std::time::Instant::now() + Duration::from_secs(5);
    let received = wait(|| wire.count("/auth/register") == 1).await;
    // Keep flush closed through R. The real Hyper exchange retains its acquired
    // register reply, terminates without Full, and only then enters vault.store.
    let result = outcome(&mut first).await;
    let replied_before_hub = std::time::Instant::now() < past_hub_deadline;
    let store_entered = seen(&store.writing.entered).await;
    let transport = wire
        .controls
        .lock()
        .unwrap()
        .iter()
        .find(|(path, _)| path == "/auth/register")
        .map(|(_, control)| control.snapshot());
    let stable_nonfull = transport.is_some_and(|s| {
        s.terminal && s.native_entered && !s.frame_full && s.response_status == Some(StatusCode::OK)
    });
    let mut second = f.register();
    let busy = outcome(&mut second).await;
    tokio::time::sleep_until(past_hub_deadline.into()).await;
    let pending_after_hub = store.writing.hold.load(Ordering::Acquire)
        && store.get(REFRESH).is_none()
        && !wire.events.lock().unwrap().iter().any(|e| e.completed);
    let mut third = f.register();
    let still_busy = outcome(&mut third).await;
    let flush_still_held = !wire.gate.released.load(Ordering::Acquire);
    store.writing.open();
    let collected = wait(|| {
        wire.events.lock().unwrap().iter().any(|e| {
            e.point == PointId::from("fixture:account/sign_in")
                && e.completed
                && e.rpc_accepted
                && !e.accepted
                && !e.transport.native_full
                && e.transport.transport_terminal
        })
    })
    .await;
    let connected = wait(|| {
        f.hub
            .state(&PointId::from("fixture:account/status"))
            .is_some_and(|s| s.value == Value::from("connected"))
    })
    .await;
    let stored = store.get(REFRESH);
    let serial_stored = store.get(SERIAL).is_some();
    let clean = f.clean().await;
    let hub_timeout = matches!(&result, Some(Err(CommandError::Timeout)));
    let driver_error = matches!(result, Some(Err(CommandError::Driver(ref reason)))
        if reason.contains(&moli_i18n::tr!("pilotes.ordres.liaison_perdue")));
    let refused = |result| {
        matches!(result, Some(Err(CommandError::Driver(ref reason)))
        if reason.contains(&moli_i18n::tr!("pilotes.ordres.trop")))
    };
    eprintln!(
        "ALEXA-R1 entered={entered} received={received} store_entered={store_entered} stable_nonfull={stable_nonfull} driver_error={driver_error} hub_timeout={hub_timeout} replied_before_hub={replied_before_hub} pending_after_hub={pending_after_hub} flush_still_held={flush_still_held} collected={collected} connected={connected} clean={clean}"
    );
    assert!(page && entered && received && store_entered && stable_nonfull);
    assert!(driver_error && replied_before_hub && refused(busy) && refused(still_busy));
    assert!(pending_after_hub && flush_still_held && collected && connected && clean);
    assert_eq!(stored.as_deref(), Some("fixture-registered-refresh"));
    assert!(serial_stored);
    assert_eq!(wire.count("/auth/register"), 1);
    assert!(!wire.full("/auth/register"));
}
#[tokio::test]
async fn alexa_owned_normal_stop_collects_the_pending_http_job() {
    let wire = Wire::new(Some("/api/behaviors/preview"), Mode::Partial, None);
    let f = Fixture::new(Arc::clone(&wire), Store::new(true), true).await;
    let mut call = f.call("volume", Value::Int(25), live());
    let entered = seen(&wire.gate.entered).await;
    f.stop.notify_one();
    let result = outcome(&mut call).await;
    let returned = seen(&wire.done).await;
    let clean = f.clean().await;
    assert!(
        entered
            && returned
            && clean
            && matches!(result,Some(Err(ref e)) if e.to_string().contains(&moli_i18n::tr!("pilotes.ordres.liaison_perdue")))
    );
    assert_eq!(wire.gate.written.load(Ordering::Acquire), 1);
}

struct ScopeCapture(Mutex<Option<tokio::sync::oneshot::Sender<moli_runtime::ScopedSecrets>>>);
impl Driver for ScopeCapture {
    fn kind(&self) -> &'static str {
        "alexa"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let sender = self.0.lock().unwrap().take();
            if let Some(sender) = sender {
                let _ = sender.send(ctx.scoped_secrets());
            }
            ctx.cancelled().await;
            Ok(())
        })
    }
}
struct TemporaryVault(std::path::PathBuf);
impl Drop for TemporaryVault {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
#[tokio::test]
async fn alexa_owned_scoped_forget_survives_context_and_preserves_other_namespace() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let folder = TemporaryVault(
        std::env::temp_dir().join(format!("moli-alexa-forget-{}-{stamp}", std::process::id())),
    );
    std::fs::create_dir(&folder.0).unwrap();
    let hub = Hub::new(HubOptions {
        secrets: Some((
            folder.0.join("fixture.enc"),
            moli_runtime::MasterKey::new("42".repeat(32)),
        )),
        ..HubOptions::default()
    })
    .unwrap();
    let left = InstanceId::from("fixture-left");
    let right = InstanceId::from("fixture-right");
    hub.store_secret(&left, REFRESH, "fixture-left-refresh")
        .await
        .unwrap();
    hub.store_secret(&right, REFRESH, "fixture-right-refresh")
        .await
        .unwrap();
    let (tx, rx) = tokio::sync::oneshot::channel();
    let token = <_>::default();
    let mut driver = spawn_driver(
        &hub,
        left,
        Arc::new(ScopeCapture(Mutex::new(Some(tx)))),
        Clone::clone(&token),
    );
    let captured = timeout(WAIT, rx).await;
    token.cancel();
    let joined = if let Ok(r) = timeout(WAIT, &mut driver).await {
        r.is_ok()
    } else {
        driver.abort();
        let _ = driver.await;
        false
    };
    let mut first = None;
    let mut second = None;
    let mut remaining = None;
    if let Ok(Ok(scope)) = captured {
        first = Some(scope.forget(REFRESH).await);
        second = Some(scope.forget(REFRESH).await);
        remaining = scope.get(REFRESH);
    }
    let other = hub.secret(&right, REFRESH);
    assert!(
        joined
            && matches!(first, Some(Ok(true)))
            && matches!(second, Some(Ok(false)))
            && remaining.is_none()
    );
    assert_eq!(other.as_deref(), Some("fixture-right-refresh"));
}

#[tokio::test]
async fn alexa_owned_parent_counterpart_aborted_caller_cannot_resume_native() {
    let wire = Wire::new(Some("/api/behaviors/preview"), Mode::Pending, None);
    let f = Fixture::new(Arc::clone(&wire), Store::new(true), true).await;
    let call = f.call("volume", Value::Int(25), live());
    let entered = seen(&wire.gate.entered).await;
    call.abort();
    let caller = call.await;
    let terminal = wait(|| {
        wire.events.lock().unwrap().iter().any(|e| {
            e.completed
                && e.transport.effect_entered
                && !e.accepted
                && !e.transport.native_full
                && e.transport.transport_terminal
        })
    })
    .await;
    let clean = f.clean().await;
    assert!(entered && terminal && clean && caller.is_err_and(|e| e.is_cancelled()));
    assert_eq!(wire.gate.written.load(Ordering::Acquire), 0);
    assert_eq!(wire.count("/api/behaviors/preview"), 0);
}

#[tokio::test]
async fn alexa_owned_register_full_keeps_real_token_result_after_caller_left() {
    let wire = Wire::new(None, Mode::Open, Some("/auth/register"));
    let store = Store::new(false);
    let f = Fixture::new(Arc::clone(&wire), Arc::clone(&store), false).await;
    let page = wait(|| {
        f.hub
            .state(&PointId::from("fixture:account/sign_in_url"))
            .is_some_and(|s| matches!(&s.value,Value::Text(v) if v.starts_with("https://")))
    })
    .await;
    let call = f.register();
    let received = seen(&wire.response.entered).await;
    let full = wait(|| wire.full("/auth/register")).await;
    call.abort();
    let caller = call.await;
    wire.response.open();
    let acquired = wait(|| {
        wire.events.lock().unwrap().iter().any(|e| {
            e.completed
                && e.point == PointId::from("fixture:account/sign_in")
                && e.accepted
                && e.rpc_accepted
                && e.transport.native_full
                && e.transport.transport_terminal
        })
    })
    .await;
    let stored = store.get(REFRESH);
    let clean = f.clean().await;
    assert!(
        page && received && full && acquired && clean && caller.is_err_and(|e| e.is_cancelled())
    );
    assert_eq!(stored.as_deref(), Some("fixture-registered-refresh"));
    assert_eq!(wire.count("/auth/register"), 1);
}

fn stop_signal(wire: &Wire) -> Option<moli_runtime::DriverShutdown> {
    wire.shutdown.lock().unwrap().clone()
}
fn stopped(hub: &Hub) -> bool {
    hub.snapshot()
        .drivers
        .iter()
        .any(|d| d.status == moli_core::DriverStatus::Stopped)
}
async fn at_stop_deadline(signal: Option<&moli_runtime::DriverShutdown>) -> bool {
    let Some(by) = signal.and_then(moli_runtime::DriverShutdown::deadline) else {
        return false;
    };
    tokio::time::sleep_until(by.into()).await;
    // Let already-ready timer/owner jobs run, without granting another timeout.
    for _ in 0..8 {
        if signal.is_some_and(moli_runtime::DriverShutdown::incomplete) {
            return true;
        }
        tokio::task::yield_now().await;
    }
    signal.is_some_and(moli_runtime::DriverShutdown::incomplete)
}

#[tokio::test]
async fn alexa_owned_r2_real_cancel_collects_partial_http_with_shared_deadline() {
    let wire = Wire::new(Some("/api/behaviors/preview"), Mode::Partial, None);
    let f = Fixture::new(Arc::clone(&wire), Store::new(true), true).await;
    let mut call = f.call("volume", Value::Int(25), live());
    let entered = seen(&wire.gate.entered).await;
    let signal = stop_signal(&wire);
    let cancel_at = std::time::Instant::now();
    (f.cancel)();
    let deadline = signal
        .as_ref()
        .and_then(moli_runtime::DriverShutdown::deadline);
    let result = outcome(&mut call).await;
    let joined = wait(|| f.driver.is_finished()).await;
    let within = deadline.is_some_and(|by| std::time::Instant::now() <= by);
    let stable = wire
        .controls
        .lock()
        .unwrap()
        .iter()
        .all(|(_, c)| c.snapshot().terminal);
    let offline = f
        .hub
        .snapshot()
        .devices
        .iter()
        .all(|d| d.online == Some(false));
    let complete = signal
        .as_ref()
        .is_some_and(|s| s.collected() && s.owned_work() == Some((0, 0)) && !s.incomplete());
    let final_stopped = stopped(&f.hub);
    let bytes = wire.gate.written.load(Ordering::Acquire);
    let elapsed = cancel_at.elapsed();
    let clean = f.clean().await;
    eprintln!(
        "ALEXA-R2 partial cancel_elapsed={elapsed:?} joined={joined} within={within} stable={stable} complete={complete}"
    );
    assert!(entered && joined && within && stable && offline && complete && final_stopped && clean);
    assert!(matches!(result, Some(Err(CommandError::Driver(_)))));
    assert_eq!(bytes, 1);
}

async fn pending_store_stop(second_fails: bool) {
    let wire = Wire::new(None, Mode::Open, None);
    let store = Store::new(false);
    store.writing.hold.store(true, Ordering::Release);
    if second_fails {
        store.error_at.store(2, Ordering::Release);
    }
    let f = Fixture::new(Arc::clone(&wire), Arc::clone(&store), false).await;
    let page = wait(|| {
        f.hub
            .state(&PointId::from("fixture:account/sign_in_url"))
            .is_some_and(|s| matches!(&s.value,Value::Text(v) if !v.is_empty()))
    })
    .await;
    let mut call = f.register();
    let entered = seen(&store.writing.entered).await;
    let signal = stop_signal(&wire);
    let cancel_at = std::time::Instant::now();
    (f.cancel)();
    let deadline = signal
        .as_ref()
        .and_then(moli_runtime::DriverShutdown::deadline);
    let result = outcome(&mut call).await;
    let incomplete = at_stop_deadline(signal.as_ref()).await;
    let kept = signal.as_ref().is_some_and(|s| {
        s.requested()
            && !s.collected()
            && s.deadline() == deadline
            && s.owned_work() == Some((1, 1))
    });
    let stable = wire
        .controls
        .lock()
        .unwrap()
        .iter()
        .all(|(_, c)| c.snapshot().terminal);
    let offline = f
        .hub
        .snapshot()
        .devices
        .iter()
        .all(|d| d.online == Some(false));
    let not_stopped =
        !stopped(&f.hub) && !f.driver.is_finished() && wire.returned.load(Ordering::Acquire) == 0;
    let pending = store.writing.hold.load(Ordering::Acquire)
        && store.admitted.load(Ordering::Acquire) == 1
        && store.finished.load(Ordering::Acquire) == 0;
    let honest = matches!(result,Some(Err(CommandError::Driver(ref e))) if e.contains(&moli_i18n::tr!("pilotes.ordres.liaison_perdue")));
    eprintln!(
        "ALEXA-R2-BEFORE-RELEASE page={page} entered={entered} incomplete={incomplete} kept={kept} stable={stable} offline={offline} not_stopped={not_stopped} store_pending={pending} honest={honest}"
    );
    // This assertion actually runs while the store barrier remains CLOSED.
    // Preserve its panic, release only for collection, then rethrow the failure.
    let observation = std::panic::catch_unwind(|| {
        assert!(
            page && entered
                && incomplete
                && kept
                && stable
                && offline
                && not_stopped
                && pending
                && honest
        );
    });
    let since_cancel = cancel_at.elapsed();
    let release_at = std::time::Instant::now();
    store.writing.open();
    let joined = wait(|| f.driver.is_finished()).await;
    let final_stopped = stopped(&f.hub);
    let collected = signal
        .as_ref()
        .is_some_and(|s| s.collected() && s.owned_work() == Some((0, 0)));
    let refresh = store.get(REFRESH);
    let serial = store.get(SERIAL);
    let after = store.serial_after_cancel.load(Ordering::Acquire);
    let ready = f
        .hub
        .state(&PointId::from("fixture:account/status"))
        .is_some_and(|s| s.value == Value::from("connected"));
    let count = wire.count("/auth/register");
    let other_rpc = wire.count("/ap/exchangetoken/cookies");
    let since_release = release_at.elapsed();
    let clean = f.clean().await;
    eprintln!(
        "ALEXA-R2 store second_fails={second_fails} since_cancel={since_cancel:?} since_release={since_release:?} incomplete={incomplete} joined={joined} collected={collected}"
    );
    if let Err(panic) = observation {
        std::panic::resume_unwind(panic);
    }
    assert!(joined && final_stopped && collected && after && !ready && clean);
    assert_eq!(store.admitted.load(Ordering::Acquire), 2);
    assert_eq!(store.finished.load(Ordering::Acquire), 2);
    assert_eq!(refresh.as_deref(), Some("fixture-registered-refresh"));
    assert_eq!(serial.is_none(), second_fails);
    assert_eq!(count, 1);
    assert_eq!(other_rpc, 0);
}
#[tokio::test]
async fn alexa_owned_r2_admitted_store_finishes_serial_after_cancel() {
    pending_store_stop(false).await;
}
#[tokio::test]
async fn alexa_owned_r2_serial_error_preserves_partial_registration() {
    pending_store_stop(true).await;
}

#[tokio::test]
async fn alexa_owned_r2_cancel_before_first_store_admission_prevents_both_writes() {
    let wire = Wire::new(None, Mode::Open, None);
    wire.register_return.hold.store(true, Ordering::Release);
    let store = Store::new(false);
    let f = Fixture::new(Arc::clone(&wire), Arc::clone(&store), false).await;
    let page = wait(|| {
        f.hub
            .state(&PointId::from("fixture:account/sign_in_url"))
            .is_some_and(|s| matches!(&s.value,Value::Text(v) if !v.is_empty()))
    })
    .await;
    let mut call = f.register();
    let retained_reply = seen(&wire.register_return.entered).await;
    (f.cancel)();
    wire.register_return.open();
    let result = outcome(&mut call).await;
    let joined = wait(|| f.driver.is_finished()).await;
    let clean = f.clean().await;
    assert!(
        page && retained_reply
            && joined
            && clean
            && matches!(result, Some(Err(CommandError::Driver(_))))
    );
    assert_eq!(store.admitted.load(Ordering::Acquire), 0);
    assert!(store.get(REFRESH).is_none() && store.get(SERIAL).is_none());
    assert_eq!(wire.count("/auth/register"), 1);
}
#[tokio::test]
async fn alexa_owned_r2_register_still_in_network_cannot_admit_store_after_cancel() {
    let wire = Wire::new(None, Mode::Open, Some("/auth/register"));
    let store = Store::new(false);
    let f = Fixture::new(Arc::clone(&wire), Arc::clone(&store), false).await;
    let page = wait(|| {
        f.hub
            .state(&PointId::from("fixture:account/sign_in_url"))
            .is_some_and(|s| matches!(&s.value,Value::Text(v) if !v.is_empty()))
    })
    .await;
    let mut call = f.register();
    let received = seen(&wire.response.entered).await;
    (f.cancel)();
    let result = outcome(&mut call).await;
    let joined = wait(|| f.driver.is_finished()).await;
    let clean = f.clean().await;
    assert!(
        page && received && joined && clean && matches!(result, Some(Err(CommandError::Driver(_))))
    );
    assert_eq!(store.admitted.load(Ordering::Acquire), 0);
}
#[tokio::test]
async fn alexa_owned_r2_forget_false_is_collected_after_incomplete_stop() {
    let wire = Wire::new(None, Mode::Open, None);
    wire.cookies_invalid.store(true, Ordering::Release);
    let store = Store::new(true);
    store.forget.hold.store(true, Ordering::Release);
    let f = Fixture::new(Arc::clone(&wire), Arc::clone(&store), false).await;
    let entered = seen(&store.forget.entered).await;
    store.values.lock().unwrap().remove(REFRESH);
    let signal = stop_signal(&wire);
    (f.cancel)();
    let incomplete = at_stop_deadline(signal.as_ref()).await;
    let assertion = std::panic::AssertUnwindSafe(|| {
        assert!(entered && incomplete && !f.driver.is_finished() && !stopped(&f.hub));
        assert_eq!(store.forget_result.load(Ordering::Acquire), 0);
        assert!(
            signal
                .as_ref()
                .is_some_and(|s| s.owned_work() == Some((1, 1)))
        );
    });
    let observation = std::panic::catch_unwind(assertion);
    store.forget.open();
    let joined = wait(|| f.driver.is_finished()).await;
    let collected = signal
        .as_ref()
        .is_some_and(moli_runtime::DriverShutdown::collected);
    let clean = f.clean().await;
    if let Err(panic) = observation {
        std::panic::resume_unwind(panic);
    }
    assert!(joined && collected && clean);
    assert_eq!(store.forget_result.load(Ordering::Acquire), 2);
    assert_eq!(wire.count("/ap/exchangetoken/cookies"), 1);
}
#[tokio::test]
async fn alexa_owned_r2_pre_handshake_wait_remains_owned_and_incomplete() {
    let wire = Wire::new(None, Mode::Open, None);
    wire.connect.hold.store(true, Ordering::Release);
    let f = Fixture::new(Arc::clone(&wire), Store::new(true), false).await;
    let entered = seen(&wire.connect.entered).await;
    let signal = stop_signal(&wire);
    (f.cancel)();
    let incomplete = at_stop_deadline(signal.as_ref()).await;
    let native_zero = wire
        .controls
        .lock()
        .unwrap()
        .iter()
        .all(|(_, c)| !c.snapshot().native_entered);
    let assertion = std::panic::AssertUnwindSafe(|| {
        assert!(
            entered && incomplete && native_zero && !f.driver.is_finished() && !stopped(&f.hub)
        );
    });
    let observation = std::panic::catch_unwind(assertion);
    wire.connect.open();
    let joined = wait(|| f.driver.is_finished()).await;
    let collected = signal
        .as_ref()
        .is_some_and(moli_runtime::DriverShutdown::collected);
    let clean = f.clean().await;
    if let Err(panic) = observation {
        std::panic::resume_unwind(panic);
    }
    assert!(joined && collected && clean);
    assert_eq!(wire.records.lock().unwrap().len(), 0);
}
