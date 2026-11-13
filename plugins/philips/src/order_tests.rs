//! True Hub/JointSpace branch on synthetic HTTP; no Android session or UDP.
use super::*;
use moli_core::{InstanceId, Origin, PointId};
use moli_runtime::{CommandError, CommandPermit, Hub, HubOptions, spawn_driver};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{sleep, timeout};

#[derive(Debug)]
pub(super) struct WakeHarness {
    pub host: String,
    peer: std::net::SocketAddr,
    pub sent: AtomicUsize,
    packets: StdMutex<Vec<Vec<u8>>>,
    pub bound: Semaphore,
    bind_release: Semaphore,
    ready_entered: Semaphore,
    after: usize,
    released: AtomicBool,
    notified: AtomicBool,
    waker: StdMutex<Option<std::task::Waker>>,
}

impl WakeHarness {
    async fn new(host: &str, after: usize, block_bind: bool) -> (Arc<Self>, JoinHandle<()>) {
        let receiver = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let peer = receiver.local_addr().unwrap();
        assert!(peer.ip().is_loopback() && peer.port() != 0);
        let wire = Arc::new(Self {
            host: host.into(),
            peer,
            sent: AtomicUsize::new(0),
            packets: StdMutex::new(Vec::new()),
            bound: Semaphore::new(0),
            bind_release: Semaphore::new(if block_bind { 0 } else { 128 }),
            ready_entered: Semaphore::new(0),
            after,
            released: AtomicBool::new(false),
            notified: AtomicBool::new(false),
            waker: StdMutex::new(None),
        });
        let target = Arc::clone(&wire);
        let udp = tokio::spawn(async move {
            loop {
                let mut bytes = [0; 128];
                let (size, source) = receiver.recv_from(&mut bytes).await.unwrap();
                assert!(source.ip().is_loopback());
                target.packets.lock().unwrap().push(bytes[..size].to_vec());
            }
        });
        (wire, udp)
    }
    pub async fn endpoint(
        &self,
        host: &str,
    ) -> anyhow::Result<(tokio::net::UdpSocket, Vec<std::net::SocketAddr>)> {
        assert!(self.peer.ip().is_loopback() && self.peer.port() != 0);
        let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await?;
        assert!(socket.local_addr()?.ip().is_loopback());
        self.bound.add_permits(1);
        self.bind_release.acquire().await.unwrap().forget();
        // Map every logical destination before any send. No broadcast fallback.
        Ok((socket, vec![self.peer; super::wake_targets(host).len()]))
    }
    pub fn poll_ready(&self, cx: &mut std::task::Context<'_>) -> std::task::Poll<()> {
        if self.released.load(Ordering::SeqCst) || self.sent.load(Ordering::SeqCst) < self.after {
            return std::task::Poll::Ready(());
        }
        *self.waker.lock().unwrap() = Some(cx.waker().clone());
        if !self.notified.swap(true, Ordering::SeqCst) {
            self.ready_entered.add_permits(1);
        }
        std::task::Poll::Pending
    }
    fn release(&self) {
        self.released.store(true, Ordering::SeqCst);
        if let Some(waker) = self.waker.lock().unwrap().take() {
            waker.wake();
        }
    }
}

pub(super) struct Wire {
    host: String,
    pub wake_mode: bool,
    pub poll_trigger: Semaphore,
    pub poll_finished: Semaphore,
    available: AtomicBool,
    power_on: AtomicBool,
    hold_on: AtomicBool,
    on_ready: Semaphore,
    on_release: Semaphore,
    template: PinnedHttps,
    port: u16,
    slot: Mutex<()>,
    posts: StdMutex<Vec<(String, Json)>>,
    pub received: Semaphore,
    get_seen: Semaphore,
    get_gate: Semaphore,
    post_gate: Semaphore,
    nonce: AtomicUsize,
    public_system: AtomicBool,
    unauthorized_posts: AtomicUsize,
    lose_standby: AtomicBool,
    reject_absolute: AtomicBool,
    active: AtomicUsize,
    max_active: AtomicUsize,
    pub polling: bool,
}
impl Wire {
    async fn on_barrier(&self, uri: &str, body: Option<&Json>) {
        if self.hold_on.load(Ordering::SeqCst)
            && uri == "/6/powerstate"
            && body.is_some_and(|body| body["powerstate"] == "On")
        {
            self.on_ready.add_permits(1);
            self.on_release.acquire().await.unwrap().forget();
        }
    }
    pub async fn write(
        &self,
        uri: &str,
        body: &Json,
        auth: Option<String>,
        permit: &moli_runtime::SendPermit,
        live: &(dyn Fn() -> bool + Send + Sync),
    ) -> Result<WriteAnswer, WriteFault> {
        self.on_barrier(uri, Some(body)).await;
        let _slot = tokio::time::timeout_at(permit.deadline().into(), self.slot.lock())
            .await
            .map_err(|_| WriteFault::NotSent)?;
        let mut builder = self.template.request(Method::POST, uri);
        if let Some(auth) = auth {
            builder = builder.header("authorization", auth);
        }
        let request = moli_net::json_body(builder, body).map_err(|_| WriteFault::NotSent)?;
        moli_net::web_once_guarded(
            "127.0.0.1",
            self.port,
            false,
            request,
            permit
                .deadline()
                .saturating_duration_since(std::time::Instant::now()),
            moli_net::MAX_BODY,
            || live() && permit.begin_send(),
        )
        .await
        .map(|(status, headers, bytes)| {
            (
                status.as_u16(),
                bytes,
                headers
                    .get("www-authenticate")
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_owned),
            )
        })
        .map_err(WriteFault::stage)
    }

    pub async fn send(
        &self,
        method: Method,
        uri: &str,
        body: Option<&Json>,
        authorization: Option<String>,
    ) -> anyhow::Result<(u16, moli_net::Body, Option<String>)> {
        if method == Method::POST {
            self.on_barrier(uri, body).await;
        }
        let _slot = self.slot.lock().await;
        let mut builder = self.template.request(method, uri);
        if let Some(auth) = authorization {
            builder = builder.header("authorization", auth);
        }
        let request = match body {
            Some(body) => moli_net::json_body(builder, body)?,
            None => moli_net::empty(builder)?,
        };
        let (status, headers, bytes) = moli_net::web_with_headers(
            "127.0.0.1",
            self.port,
            false,
            request,
            Duration::from_secs(4),
            moli_net::MAX_BODY,
        )
        .await?;
        Ok((
            status.as_u16(),
            bytes,
            headers
                .get("www-authenticate")
                .and_then(|s| s.to_str().ok())
                .map(str::to_owned),
        ))
    }
}
struct Packet {
    method: String,
    path: String,
    body: Vec<u8>,
    authorization: String,
}
async fn packet(stream: &mut TcpStream) -> Option<Packet> {
    let mut header = Vec::new();
    while !header.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        if stream.read_exact(&mut byte).await.is_err() || header.len() > 16384 {
            return None;
        }
        header.push(byte[0]);
    }
    let header = String::from_utf8(header).unwrap();
    let mut words = header.lines().next().unwrap().split_whitespace();
    let method = words.next().unwrap().to_owned();
    let path = words.next().unwrap().to_owned();
    let field = |wanted: &str| {
        header.lines().find_map(|line| {
            line.split_once(':')
                .filter(|(k, _)| k.eq_ignore_ascii_case(wanted))
                .map(|(_, v)| v.trim())
        })
    };
    let size: usize = field("content-length").unwrap_or("0").parse().unwrap();
    assert!(size < 65536);
    let mut body = vec![0; size];
    if stream.read_exact(&mut body).await.is_err() {
        return None;
    }
    Some(Packet {
        method,
        path,
        body,
        authorization: field("authorization").unwrap_or("").to_owned(),
    })
}
struct Active(Arc<Wire>);
impl Drop for Active {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::SeqCst);
    }
}
async fn connection(mut stream: TcpStream, wire: Arc<Wire>) {
    let Some(p) = packet(&mut stream).await else {
        return;
    };
    let active = wire.active.fetch_add(1, Ordering::SeqCst) + 1;
    wire.max_active.fetch_max(active, Ordering::SeqCst);
    let _active = Active(Arc::clone(&wire));
    let nonce = format!("fixture-{}", wire.nonce.load(Ordering::SeqCst));
    let authorized = p.authorization.contains(&format!("nonce=\"{nonce}\""))
        && p.authorization.contains("username=\"fixture-user\"");
    let (status, body, challenge) = if p.method == "GET"
        && p.path == "/6/system"
        && wire.public_system.load(Ordering::SeqCst)
    {
        (200, json!({"name":"Fixture TV"}), String::new())
    } else if !authorized {
        if p.method == "POST" {
            wire.unauthorized_posts.fetch_add(1, Ordering::SeqCst);
        }
        (
            401,
            Json::Null,
            format!(
                "WWW-Authenticate: Digest realm=\"fixture\", nonce=\"{nonce}\", qop=\"auth\"\r\n"
            ),
        )
    } else if p.method == "GET" {
        if p.path != "/6/system" {
            wire.get_seen.add_permits(1);
            wire.get_gate.acquire().await.unwrap().forget();
        }
        let body = match p.path.as_str() {
            "/6/system" => json!({"name":"Fixture TV"}),
            "/6/powerstate" => {
                json!({"powerstate":if wire.power_on.load(Ordering::SeqCst){"On"}else{"Standby"}})
            }
            "/6/audio/volume" => json!({"current":10,"max":60,"muted":false}),
            "/6/ambilight/power" => json!({"power":"On"}),
            "/6/activities/current" => json!({"component":{"packageName":"fixture.app"}}),
            _ => panic!("unexpected JointSpace GET {}", p.path),
        };
        (
            if wire.wake_mode && !wire.available.load(Ordering::SeqCst) {
                503
            } else {
                200
            },
            body,
            String::new(),
        )
    } else {
        assert_eq!(p.method, "POST");
        let body: Json = serde_json::from_slice(&p.body).unwrap();
        if p.path == "/6/powerstate" {
            wire.power_on
                .store(body["powerstate"] == "On", Ordering::SeqCst);
        }
        wire.posts.lock().unwrap().push((p.path.clone(), body));
        wire.post_gate.acquire().await.unwrap().forget();
        if p.path == "/6/powerstate" && wire.lose_standby.load(Ordering::SeqCst) {
            return;
        }
        let status = if p.path == "/6/powerstate" && wire.reject_absolute.load(Ordering::SeqCst) {
            404
        } else {
            200
        };
        (status, json!({}), String::new())
    };
    let bytes = body.to_string();
    let head = format!(
        "HTTP/1.1 {status} OK\r\n{challenge}Content-Length: {}\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    if stream.write_all(head.as_bytes()).await.is_ok() {
        let _ = stream.write_all(bytes.as_bytes()).await;
    }
}
struct SyntheticPhilips {
    config: Config,
    wire: Arc<Wire>,
}
impl Driver for SyntheticPhilips {
    fn kind(&self) -> &'static str {
        "philips"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let tv = Tv {
                http: PinnedHttps::new("127.0.0.1", self.wire.port, Some("00".repeat(32)))?,
                api: 6,
                username: "fixture-user".into(),
                password: "fixture-pass".into(),
                auth: Mutex::new((None, 0)),
                synthetic: Some(Arc::clone(&self.wire)),
            };
            let id = ctx.device_id(&self.config.host);
            orders::run(&self.config, ctx, tv, &id, "Fixture TV").await
        })
    }
}
#[derive(Clone, Copy)]
enum Mode {
    Normal,
    Reading,
    Writing,
    Polling,
}
struct Fixture {
    hub: Hub,
    wire: Arc<Wire>,
    driver: JoinHandle<()>,
    server: JoinHandle<()>,
    cancel: Option<Box<dyn FnOnce() + Send>>,
    udp: Option<JoinHandle<()>>,
    wake: Option<Arc<WakeHarness>>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.driver.abort();
        self.server.abort();
        if let Some(udp) = &self.udp {
            udp.abort();
        }
    }
}
impl Fixture {
    async fn start(mode: Mode, budget: Duration) -> Self {
        Self::start_inner(mode, budget, None).await
    }
    async fn start_inner(
        mode: Mode,
        budget: Duration,
        waking: Option<(Arc<WakeHarness>, JoinHandle<()>)>,
    ) -> Self {
        let (wake, udp) = match waking {
            Some((wake, udp)) => (Some(wake), Some(udp)),
            None => (None, None),
        };
        let host = wake
            .as_ref()
            .map_or_else(|| "127.0.0.1".to_owned(), |wake| wake.host.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let wire = Arc::new(Wire {
            host: host.clone(),
            wake_mode: wake.is_some(),
            poll_trigger: Semaphore::new(0),
            poll_finished: Semaphore::new(0),
            available: AtomicBool::new(wake.is_none()),
            power_on: AtomicBool::new(wake.is_none()),
            hold_on: AtomicBool::new(false),
            on_ready: Semaphore::new(0),
            on_release: Semaphore::new(0),
            template: PinnedHttps::new("127.0.0.1", port, Some("00".repeat(32))).unwrap(),
            port,
            slot: Mutex::new(()),
            posts: StdMutex::new(Vec::new()),
            received: Semaphore::new(0),
            get_seen: Semaphore::new(0),
            get_gate: Semaphore::new(if matches!(mode, Mode::Reading | Mode::Polling) {
                0
            } else {
                128
            }),
            post_gate: Semaphore::new(if matches!(mode, Mode::Writing) {
                0
            } else {
                128
            }),
            nonce: AtomicUsize::new(0),
            public_system: AtomicBool::new(false),
            unauthorized_posts: AtomicUsize::new(0),
            lose_standby: AtomicBool::new(false),
            reject_absolute: AtomicBool::new(false),
            active: AtomicUsize::new(0),
            max_active: AtomicUsize::new(0),
            polling: matches!(mode, Mode::Polling),
        });
        let peer = Arc::clone(&wire);
        let server = tokio::spawn(async move {
            let mut tasks = JoinSet::new();
            loop {
                tokio::select! {
                    accepted=listener.accept()=>{let(stream,_)=accepted.unwrap();tasks.spawn(connection(stream,Arc::clone(&peer)));}
                    done=tasks.join_next(),if !tasks.is_empty()=>{if let Some(result)=done{result.unwrap();}}
                }
            }
        });
        let hub = Hub::new(HubOptions {
            command_timeout: budget,
            ..HubOptions::default()
        })
        .unwrap();
        let cancellation = <_>::default();
        let driver = spawn_driver(
            &hub,
            InstanceId::from("tv"),
            Arc::new(SyntheticPhilips {
                config: Config {
                    host: host.clone(),
                    mac: wake.as_ref().map(|_| "aa:bb:cc:dd:ee:ff".to_owned()),
                    api_version: 6,
                    wake: wake.clone(),
                },
                wire: Arc::clone(&wire),
            }),
            Clone::clone(&cancellation),
        );
        let f = Self {
            hub,
            wire,
            driver,
            server,
            cancel: Some(Box::new(move || cancellation.cancel())),
            udp,
            wake,
        };
        f.wait(|| {
            f.hub
                .device(&DeviceId::from(format!("tv:{host}")))
                .is_some()
        })
        .await;
        f
    }
    async fn wait(&self, condition: impl Fn() -> bool) {
        timeout(Duration::from_secs(2), async {
            while !condition() {
                sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("JointSpace boundary not reached");
    }
    fn command(&self, key: &str, value: Value) -> JoinHandle<Result<(), CommandError>> {
        self.guarded(key, value, None)
    }
    fn guarded(
        &self,
        key: &str,
        value: Value,
        live: Option<Arc<AtomicBool>>,
    ) -> JoinHandle<Result<(), CommandError>> {
        let hub = self.hub.clone();
        let point = PointId::from(format!("tv:{}/{key}", self.wire.host));
        tokio::spawn(async move {
            hub.command_with_permit(
                &point,
                value,
                Origin::Ui,
                None,
                None,
                CommandPermit::new(move |_| live.as_ref().is_none_or(|l| l.load(Ordering::SeqCst))),
            )
            .await
        })
    }
    async fn stop_driver(&mut self) {
        self.cancel.take().unwrap()();
        timeout(Duration::from_millis(500), &mut self.driver)
            .await
            .expect("JointSpace shutdown waited for IO")
            .unwrap();
    }
    async fn stop(mut self) {
        if self.cancel.is_some() {
            self.stop_driver().await;
        }
        self.server.abort();
        let _ = (&mut self.server).await;
        if let Some(udp) = &mut self.udp {
            udp.abort();
            let _ = udp.await;
        }
    }
}
async fn barrier(s: &Semaphore) {
    timeout(Duration::from_secs(2), s.acquire())
        .await
        .expect("JointSpace barrier not reached")
        .unwrap()
        .forget();
}
fn volume(n: i64) -> Value {
    Value::Int(n)
}
#[tokio::test]
async fn an_authorized_volume_uses_digest_and_the_expected_payload() {
    let f = Fixture::start(Mode::Normal, Duration::from_secs(5)).await;
    assert!(f.command("volume", volume(10)).await.unwrap().is_ok());
    assert_eq!(
        *f.wire.posts.lock().unwrap(),
        vec![(
            "/6/audio/volume".into(),
            json!({"muted":false,"current":10})
        )]
    );
    f.stop().await;
}
#[derive(Clone, Copy)]
enum Withdraw {
    Revoke,
    Abandon,
    Expire,
}
async fn withdrew_after_get(kind: Withdraw) {
    let f = Fixture::start(Mode::Reading, Duration::from_secs(2)).await;
    let live = Arc::new(AtomicBool::new(true));
    let call = f.guarded("mute", Value::Bool(true), Some(Arc::clone(&live)));
    barrier(&f.wire.received).await;
    barrier(&f.wire.get_seen).await;
    match kind {
        Withdraw::Revoke => live.store(false, Ordering::SeqCst),
        Withdraw::Abandon => call.abort(),
        Withdraw::Expire => {}
    }
    if matches!(kind, Withdraw::Expire) {
        assert!(call.await.unwrap().is_err());
    } else if matches!(kind, Withdraw::Abandon) {
        assert!(call.await.unwrap_err().is_cancelled());
    } else {
        f.wire.get_gate.add_permits(16);
        assert!(call.await.unwrap().is_err());
    }
    f.wire.get_gate.add_permits(16);
    assert!(f.command("volume", volume(20)).await.unwrap().is_ok());
    assert_eq!(
        *f.wire.posts.lock().unwrap(),
        vec![(
            "/6/audio/volume".into(),
            json!({"muted":false,"current":20})
        )],
        "withdrawn mute crossed its prerequisite GET"
    );
    f.stop().await;
}
#[tokio::test]
async fn revoked_after_a_prerequisite_get_never_posts() {
    withdrew_after_get(Withdraw::Revoke).await;
}
#[tokio::test]
async fn abandoned_after_a_prerequisite_get_never_posts() {
    withdrew_after_get(Withdraw::Abandon).await;
}
#[tokio::test]
async fn expired_after_a_prerequisite_get_never_posts() {
    withdrew_after_get(Withdraw::Expire).await;
}
#[tokio::test]
async fn a_slow_poll_refuses_before_the_hub_deadline() {
    let f = Fixture::start(Mode::Polling, Duration::from_secs(2)).await;
    barrier(&f.wire.get_seen).await;
    let answer = timeout(Duration::from_millis(1800), f.command("volume", volume(20)))
        .await
        .expect("poll blocked reception")
        .unwrap();
    assert!(answer.is_err());
    assert!(f.wire.posts.lock().unwrap().is_empty());
    f.stop().await;
}
#[tokio::test]
async fn a_lost_standby_response_never_sends_a_toggle_or_replays() {
    let f = Fixture::start(Mode::Normal, Duration::from_secs(5)).await;
    f.wire.lose_standby.store(true, Ordering::SeqCst);
    let answer = f.command("power", Value::Bool(false)).await.unwrap();
    assert_eq!(
        *f.wire.posts.lock().unwrap(),
        vec![("/6/powerstate".into(), json!({"powerstate":"Standby"}))],
        "an ambiguous standby must not trigger another action"
    );
    assert!(answer.is_err());
    f.wire.lose_standby.store(false, Ordering::SeqCst);
    assert!(f.command("volume", volume(20)).await.unwrap().is_ok());
    assert_eq!(f.wire.posts.lock().unwrap().len(), 2);
    f.stop().await;
}
#[tokio::test]
async fn a_definite_unsupported_absolute_standby_keeps_its_safe_fallback() {
    let f = Fixture::start(Mode::Normal, Duration::from_secs(5)).await;
    f.wire.reject_absolute.store(true, Ordering::SeqCst);
    assert!(
        f.command("power", Value::Bool(false))
            .await
            .unwrap()
            .is_ok()
    );
    assert_eq!(
        *f.wire.posts.lock().unwrap(),
        vec![
            ("/6/powerstate".into(), json!({"powerstate":"Standby"})),
            ("/6/input/key".into(), json!({"key":"Standby"}))
        ]
    );
    f.stop().await;
}
#[tokio::test]
async fn an_explicit_digest_challenge_can_refresh_without_replaying_an_ambiguous_write() {
    let f = Fixture::start(Mode::Normal, Duration::from_secs(5)).await;
    assert!(f.command("volume", volume(10)).await.unwrap().is_ok());
    f.wire.nonce.store(1, Ordering::SeqCst);
    assert!(f.command("volume", volume(20)).await.unwrap().is_ok());
    assert_eq!(f.wire.posts.lock().unwrap().len(), 2);
    assert!(f.wire.unauthorized_posts.load(Ordering::SeqCst) > 0);
    f.stop().await;
}
#[tokio::test]
async fn revocation_after_post_keeps_the_successful_answer() {
    let f = Fixture::start(Mode::Writing, Duration::from_secs(5)).await;
    let live = Arc::new(AtomicBool::new(true));
    let call = f.guarded("volume", volume(10), Some(Arc::clone(&live)));
    f.wait(|| f.wire.posts.lock().unwrap().len() == 1).await;
    live.store(false, Ordering::SeqCst);
    f.wire.post_gate.add_permits(1);
    assert!(call.await.unwrap().is_ok());
    f.stop().await;
}
#[tokio::test]
async fn saturation_refuses_without_waiting_for_the_first_post() {
    let f = Fixture::start(Mode::Writing, Duration::from_secs(5)).await;
    let first = f.command("volume", volume(10));
    f.wait(|| f.wire.posts.lock().unwrap().len() == 1).await;
    let mut calls = JoinSet::new();
    for _ in 0..8 {
        let call = f.command("volume", volume(20));
        calls.spawn(async move { call.await.unwrap() });
    }
    let answer = timeout(Duration::from_millis(500), calls.join_next())
        .await
        .expect("saturation blocked")
        .unwrap()
        .unwrap();
    assert!(answer.is_err());
    f.wire.post_gate.add_permits(16);
    assert!(first.await.unwrap().is_ok());
    while calls.join_next().await.is_some() {}
    assert!(f.wire.posts.lock().unwrap().len() <= 4);
    f.stop().await;
}
#[tokio::test]
async fn distinct_values_are_admitted_while_the_first_post_is_waiting() {
    let f = Fixture::start(Mode::Writing, Duration::from_secs(5)).await;
    let first = f.command("volume", volume(10));
    barrier(&f.wire.received).await;
    f.wait(|| f.wire.posts.lock().unwrap().len() == 1).await;
    let second = f.command("volume", volume(20));
    barrier(&f.wire.received).await;
    assert_eq!(f.wire.posts.lock().unwrap().len(), 1);
    f.wire.post_gate.add_permits(1);
    assert!(first.await.unwrap().is_ok());
    f.wait(|| f.wire.posts.lock().unwrap().len() == 2).await;
    assert_eq!(
        *f.wire.posts.lock().unwrap(),
        vec![
            (
                "/6/audio/volume".into(),
                json!({"muted":false,"current":10})
            ),
            (
                "/6/audio/volume".into(),
                json!({"muted":false,"current":20})
            )
        ]
    );
    assert_eq!(f.wire.max_active.load(Ordering::SeqCst), 1);
    f.wire.post_gate.add_permits(1);
    assert!(second.await.unwrap().is_ok());
    f.stop().await;
}
#[tokio::test]
async fn shutdown_drops_a_slow_jointspace_read_and_waiting_callers() {
    let mut f = Fixture::start(Mode::Polling, Duration::from_secs(2)).await;
    barrier(&f.wire.get_seen).await;
    let call = f.command("volume", volume(20));
    f.stop_driver().await;
    f.wire.get_gate.add_permits(16);
    assert!(call.await.unwrap().is_err());
    assert!(f.wire.posts.lock().unwrap().is_empty());
    f.stop().await;
}

#[tokio::test]
async fn public_system_cold_cache_still_negotiates_the_protected_post() {
    let f = Fixture::start(Mode::Normal, Duration::from_secs(5)).await;
    f.wire.public_system.store(true, Ordering::SeqCst);
    let answer = f.command("volume", volume(10)).await.unwrap();
    assert_eq!(
        *f.wire.posts.lock().unwrap(),
        vec![(
            "/6/audio/volume".into(),
            json!({"muted":false,"current":10})
        )],
        "public GET must not replace the POST challenge"
    );
    assert!(answer.is_ok());
    f.stop().await;
}

#[tokio::test]
async fn public_system_does_not_validate_an_expired_post_nonce() {
    let f = Fixture::start(Mode::Normal, Duration::from_secs(5)).await;
    assert!(f.command("volume", volume(10)).await.unwrap().is_ok());
    f.wire.public_system.store(true, Ordering::SeqCst);
    f.wire.nonce.store(1, Ordering::SeqCst);
    f.wire.unauthorized_posts.store(0, Ordering::SeqCst);
    let answer = f.command("volume", volume(20)).await.unwrap();
    assert_eq!(
        *f.wire.posts.lock().unwrap(),
        vec![
            (
                "/6/audio/volume".into(),
                json!({"muted":false,"current":10})
            ),
            (
                "/6/audio/volume".into(),
                json!({"muted":false,"current":20})
            )
        ],
        "expired nonce was reused after public GET; rejected POST attempts={}",
        f.wire.unauthorized_posts.load(Ordering::SeqCst)
    );
    assert!(answer.is_ok());
    f.stop().await;
}

impl Fixture {
    async fn waking(host: &str, after: usize, block_bind: bool, budget: Duration) -> Self {
        let wire = WakeHarness::new(host, after, block_bind).await;
        Self::start_inner(Mode::Normal, budget, Some(wire)).await
    }
    async fn drain_udp(&self) {
        self.wait(|| {
            self.wake.as_ref().unwrap().packets.lock().unwrap().len()
                == self.wake.as_ref().unwrap().sent.load(Ordering::SeqCst)
        })
        .await;
    }
    fn on_count(&self) -> usize {
        self.wire
            .posts
            .lock()
            .unwrap()
            .iter()
            .filter(|(path, body)| path == "/6/powerstate" && body["powerstate"] == "On")
            .count()
    }
}

#[tokio::test]
async fn wol_revocation_at_readiness_prevents_every_datagram() {
    let f = Fixture::waking("127.0.0.1", 0, false, Duration::from_secs(5)).await;
    let wake = f.wake.as_ref().unwrap();
    let live = Arc::new(AtomicBool::new(true));
    let call = f.guarded("power", Value::Bool(true), Some(Arc::clone(&live)));
    barrier(&wake.ready_entered).await;
    live.store(false, Ordering::SeqCst);
    wake.release();
    let result = call.await.unwrap();
    f.drain_udp().await;
    assert_eq!(wake.packets.lock().unwrap().len(), 0);
    assert!(result.is_err());
    assert_eq!(f.on_count(), 0);
    f.stop().await;
}
#[tokio::test]
async fn wol_abandon_after_one_packet_stops_the_rest() {
    let f = Fixture::waking("127.0.0.1", 1, false, Duration::from_secs(5)).await;
    let wake = f.wake.as_ref().unwrap();
    let call = f.command("power", Value::Bool(true));
    barrier(&wake.ready_entered).await;
    f.wait(|| wake.packets.lock().unwrap().len() == 1).await;
    call.abort();
    assert!(call.await.unwrap_err().is_cancelled());
    wake.release();
    assert!(f.command("volume", volume(20)).await.unwrap().is_ok());
    f.drain_udp().await;
    assert_eq!(wake.packets.lock().unwrap().len(), 1);
    assert_eq!(f.on_count(), 0);
    f.stop().await;
}
#[tokio::test]
async fn wol_expiration_during_bind_prevents_any_late_datagram() {
    let f = Fixture::waking("127.0.0.1", usize::MAX, true, Duration::from_secs(2)).await;
    let wake = f.wake.as_ref().unwrap();
    let call = f.command("power", Value::Bool(true));
    barrier(&wake.bound).await;
    assert!(call.await.unwrap().is_err());
    wake.bind_release.add_permits(1);
    wake.release();
    assert!(f.command("volume", volume(20)).await.unwrap().is_ok());
    f.drain_udp().await;
    assert!(wake.packets.lock().unwrap().is_empty());
    assert_eq!(f.on_count(), 0);
    f.stop().await;
}
#[tokio::test]
async fn wol_live_request_turns_on_once_within_its_budget() {
    let f = Fixture::waking("127.0.0.1", usize::MAX, false, Duration::from_secs(5)).await;
    f.wire.available.store(true, Ordering::SeqCst);
    assert!(f.command("power", Value::Bool(true)).await.unwrap().is_ok());
    f.drain_udp().await;
    assert_eq!(f.wake.as_ref().unwrap().packets.lock().unwrap().len(), 12);
    assert_eq!(f.on_count(), 1);
    f.stop().await;
}
#[tokio::test]
async fn wol_protocol_counts_and_packet_shape_are_preserved() {
    for (host, count) in [("127.0.0.1", 12), ("fixture.invalid", 6)] {
        let f = Fixture::waking(host, usize::MAX, false, Duration::from_secs(5)).await;
        f.wire.available.store(true, Ordering::SeqCst);
        assert!(f.command("power", Value::Bool(true)).await.unwrap().is_ok());
        f.drain_udp().await;
        {
            let packets = f.wake.as_ref().unwrap().packets.lock().unwrap();
            assert_eq!(packets.len(), count);
            for packet in packets.iter() {
                assert_eq!(packet.len(), 102);
                assert_eq!(&packet[..6], &[255; 6]);
                assert!(
                    packet[6..]
                        .as_chunks::<6>()
                        .0
                        .iter()
                        .all(|mac| *mac == [0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff])
                );
            }
        }
        f.stop().await;
    }
}
#[tokio::test]
async fn wol_reply_ends_emissions_even_when_the_tv_answers_later() {
    let f = Fixture::waking("127.0.0.1", usize::MAX, false, Duration::from_secs(2)).await;
    let answer = f.command("power", Value::Bool(true)).await.unwrap();
    f.drain_udp().await;
    let before = f.wake.as_ref().unwrap().sent.load(Ordering::SeqCst);
    f.wire.available.store(true, Ordering::SeqCst);
    f.wire.poll_trigger.add_permits(1);
    barrier(&f.wire.poll_finished).await;
    f.drain_udp().await;
    assert_eq!(
        f.wake.as_ref().unwrap().sent.load(Ordering::SeqCst),
        before,
        "a completed request must never repeat its burst"
    );
    assert_eq!(f.on_count(), 0);
    assert!(answer.is_err());
    f.stop().await;
}
#[tokio::test]
async fn wol_off_invalidates_an_on_already_waiting_for_transport() {
    let f = Fixture::waking("127.0.0.1", usize::MAX, false, Duration::from_secs(5)).await;
    f.wire.available.store(true, Ordering::SeqCst);
    f.wire.hold_on.store(true, Ordering::SeqCst);
    let on = f.command("power", Value::Bool(true));
    barrier(&f.wire.received).await;
    f.wait(|| f.wake.as_ref().unwrap().sent.load(Ordering::SeqCst) == 12)
        .await;
    f.wire.poll_trigger.add_permits(1);
    barrier(&f.wire.on_ready).await;
    let off = f.command("power", Value::Bool(false));
    barrier(&f.wire.received).await;
    f.wire.on_release.add_permits(1);
    let _ = on.await.unwrap();
    assert!(off.await.unwrap().is_ok());
    assert_eq!(f.on_count(), 0);
    f.stop().await;
}
#[tokio::test]
async fn wol_lost_on_response_is_not_replayed() {
    let f = Fixture::waking("127.0.0.1", usize::MAX, false, Duration::from_secs(5)).await;
    f.wire.available.store(true, Ordering::SeqCst);
    f.wire.lose_standby.store(true, Ordering::SeqCst);
    let call = f.command("power", Value::Bool(true));
    f.wait(|| f.wake.as_ref().unwrap().sent.load(Ordering::SeqCst) == 12)
        .await;
    f.wire.poll_trigger.add_permits(1);
    let answer = call.await.unwrap();
    f.wait(|| f.on_count() == 1).await;
    assert!(f.command("volume", volume(20)).await.unwrap().is_ok());
    assert!(answer.is_err());
    assert_eq!(f.on_count(), 1);
    f.stop().await;
}
#[tokio::test]
async fn wol_shutdown_cancels_a_pending_udp_poll() {
    let mut f = Fixture::waking("127.0.0.1", 0, false, Duration::from_secs(2)).await;
    let call = f.command("power", Value::Bool(true));
    barrier(&f.wake.as_ref().unwrap().ready_entered).await;
    f.stop_driver().await;
    f.wake.as_ref().unwrap().release();
    assert!(call.await.unwrap().is_err());
    assert_eq!(f.wake.as_ref().unwrap().sent.load(Ordering::SeqCst), 0);
    assert_eq!(f.on_count(), 0);
    f.stop().await;
}
#[tokio::test]
async fn wol_saturation_is_refused_while_udp_waits() {
    let f = Fixture::waking("127.0.0.1", 0, false, Duration::from_secs(5)).await;
    let first = f.command("power", Value::Bool(true));
    barrier(&f.wake.as_ref().unwrap().ready_entered).await;
    let mut calls = JoinSet::new();
    for _ in 0..8 {
        let call = f.command("power", Value::Bool(true));
        calls.spawn(async move { call.await.unwrap() });
    }
    let answer = timeout(Duration::from_millis(500), calls.join_next())
        .await
        .expect("wake saturation blocked reception")
        .unwrap()
        .unwrap();
    assert!(answer.is_err());
    f.wire.available.store(true, Ordering::SeqCst);
    f.wake.as_ref().unwrap().release();
    let _ = first.await.unwrap();
    while calls.join_next().await.is_some() {}
    assert!(f.wake.as_ref().unwrap().sent.load(Ordering::SeqCst) <= 48);
    f.stop().await;
}
#[tokio::test]
async fn wol_deadline_is_served_while_a_background_poll_is_held() {
    let f = Fixture::waking("127.0.0.1", usize::MAX, false, Duration::from_secs(2)).await;
    f.wire.get_gate.acquire_many(128).await.unwrap().forget();
    f.wire.poll_trigger.add_permits(1);
    barrier(&f.wire.get_seen).await;
    let answer = timeout(
        Duration::from_millis(1800),
        f.command("power", Value::Bool(true)),
    )
    .await
    .expect("background poll hid wake deadline")
    .unwrap();
    assert!(answer.is_err());
    assert_eq!(f.on_count(), 0);
    f.stop().await;
}

#[tokio::test]
async fn wol_abandon_before_first_packet_never_emits() {
    let f = Fixture::waking("127.0.0.1", 0, false, Duration::from_secs(5)).await;
    let call = f.command("power", Value::Bool(true));
    barrier(&f.wake.as_ref().unwrap().ready_entered).await;
    call.abort();
    assert!(call.await.unwrap_err().is_cancelled());
    f.wake.as_ref().unwrap().release();
    assert!(f.command("volume", volume(20)).await.unwrap().is_ok());
    f.drain_udp().await;
    assert_eq!(f.wake.as_ref().unwrap().sent.load(Ordering::SeqCst), 0);
    assert_eq!(f.on_count(), 0);
    f.stop().await;
}
#[tokio::test]
async fn wol_expiration_after_one_packet_never_completes_the_burst() {
    let f = Fixture::waking("127.0.0.1", 1, false, Duration::from_secs(2)).await;
    let call = f.command("power", Value::Bool(true));
    barrier(&f.wake.as_ref().unwrap().ready_entered).await;
    f.wait(|| f.wake.as_ref().unwrap().packets.lock().unwrap().len() == 1)
        .await;
    let answer = call.await.unwrap().unwrap_err().to_string();
    assert!(
        !answer.contains("ordre non envoyé"),
        "partial wake must remain uncertain: {answer}"
    );
    f.wake.as_ref().unwrap().release();
    assert!(f.command("volume", volume(20)).await.unwrap().is_ok());
    f.drain_udp().await;
    assert_eq!(f.wake.as_ref().unwrap().sent.load(Ordering::SeqCst), 1);
    assert_eq!(f.on_count(), 0);
    f.stop().await;
}
#[tokio::test]
async fn wol_revocation_after_one_packet_preserves_a_partial_outcome() {
    let f = Fixture::waking("127.0.0.1", 1, false, Duration::from_secs(5)).await;
    let live = Arc::new(AtomicBool::new(true));
    let call = f.guarded("power", Value::Bool(true), Some(Arc::clone(&live)));
    barrier(&f.wake.as_ref().unwrap().ready_entered).await;
    live.store(false, Ordering::SeqCst);
    f.wake.as_ref().unwrap().release();
    let answer = call.await.unwrap().unwrap_err().to_string();
    assert!(
        answer.contains("écran non confirmé"),
        "partial wake issue: {answer}"
    );
    f.drain_udp().await;
    assert_eq!(f.wake.as_ref().unwrap().sent.load(Ordering::SeqCst), 1);
    assert_eq!(f.on_count(), 0);
    f.stop().await;
}

#[tokio::test]
async fn wol_revocation_between_rounds_prevents_a_second_round() {
    let f = Fixture::waking("127.0.0.1", 4, false, Duration::from_secs(5)).await;
    let live = Arc::new(AtomicBool::new(true));
    let call = f.guarded("power", Value::Bool(true), Some(Arc::clone(&live)));
    barrier(&f.wake.as_ref().unwrap().ready_entered).await;
    live.store(false, Ordering::SeqCst);
    f.wake.as_ref().unwrap().release();
    assert!(call.await.unwrap().is_err());
    f.drain_udp().await;
    assert_eq!(f.wake.as_ref().unwrap().sent.load(Ordering::SeqCst), 4);
    assert_eq!(f.on_count(), 0);
    f.stop().await;
}

/// Shared, owned loopback wires for composite WoL -> Remote contract tests.
/// Existing scenarios above deliberately keep their original fixture.
#[cfg(test)]
pub(super) struct CompositeWire {
    pub config: Config,
    wire: Arc<Wire>,
    wake: Arc<WakeHarness>,
    server: Option<JoinHandle<()>>,
    udp: Option<JoinHandle<()>>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
}
#[cfg(test)]
impl CompositeWire {
    pub async fn start() -> Self {
        let (wake, udp) = WakeHarness::new("127.0.0.1", usize::MAX, false).await;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let wire = Arc::new(Wire {
            host: "127.0.0.1".into(),
            wake_mode: true,
            poll_trigger: Semaphore::new(0),
            poll_finished: Semaphore::new(0),
            available: AtomicBool::new(true),
            power_on: AtomicBool::new(false),
            hold_on: AtomicBool::new(false),
            on_ready: Semaphore::new(0),
            on_release: Semaphore::new(0),
            template: PinnedHttps::new("127.0.0.1", port, Some("00".repeat(32))).unwrap(),
            port,
            slot: Mutex::new(()),
            posts: StdMutex::new(Vec::new()),
            received: Semaphore::new(0),
            get_seen: Semaphore::new(0),
            get_gate: Semaphore::new(128),
            post_gate: Semaphore::new(128),
            nonce: AtomicUsize::new(0),
            public_system: AtomicBool::new(false),
            unauthorized_posts: AtomicUsize::new(0),
            lose_standby: AtomicBool::new(false),
            reject_absolute: AtomicBool::new(false),
            active: AtomicUsize::new(0),
            max_active: AtomicUsize::new(0),
            polling: false,
        });
        let peer = Arc::clone(&wire);
        let (stop, mut stopped) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            let mut tasks = JoinSet::new();
            loop {
                tokio::select! {
                    _=&mut stopped=>break,
                    accepted=listener.accept()=>{let(stream,_)=accepted.unwrap();tasks.spawn(connection(stream,Arc::clone(&peer)));}
                    done=tasks.join_next(),if !tasks.is_empty()=>{if let Some(result)=done{result.unwrap();}}
                }
            }
            tasks.abort_all();
            while tasks.join_next().await.is_some() {}
        });
        Self {
            config: Config {
                host: "127.0.0.1".into(),
                mac: Some("aa:bb:cc:dd:ee:ff".into()),
                api_version: 6,
                wake: Some(Arc::clone(&wake)),
            },
            wire,
            wake,
            server: Some(server),
            udp: Some(udp),
            stop: Some(stop),
        }
    }
    pub fn tv(&self) -> Tv {
        Tv {
            http: PinnedHttps::new("127.0.0.1", self.wire.port, Some("00".repeat(32))).unwrap(),
            api: 6,
            username: "fixture-user".into(),
            password: "fixture-pass".into(),
            auth: Mutex::new((None, 0)),
            synthetic: Some(Arc::clone(&self.wire)),
        }
    }
    pub fn packets(&self) -> usize {
        self.wake.packets.lock().unwrap().len()
    }
    pub fn on_count(&self) -> usize {
        self.wire
            .posts
            .lock()
            .unwrap()
            .iter()
            .filter(|(path, body)| path == "/6/powerstate" && body["powerstate"] == "On")
            .count()
    }
    pub async fn hold_on_response(&self) {
        self.wire
            .post_gate
            .acquire_many(128)
            .await
            .unwrap()
            .forget();
    }
    pub fn release_on(&self) {
        self.wire.post_gate.add_permits(1);
    }
    pub async fn close(mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(server) = self.server.take() {
            server.await.unwrap();
        }
        if let Some(udp) = self.udp.take() {
            udp.abort();
            let _ = udp.await;
        }
    }
}
#[cfg(test)]
impl Drop for CompositeWire {
    fn drop(&mut self) {
        if let Some(server) = &self.server {
            server.abort();
        }
        if let Some(udp) = &self.udp {
            udp.abort();
        }
    }
}
