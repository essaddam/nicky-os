//! Real Hub and KLAP client against a loopback peer with fictional credentials.
use super::*;
use moli_core::{InstanceId, Origin, PointId};
use moli_runtime::{CommandError, CommandPermit, Hub, HubOptions, spawn_driver};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{sleep, timeout};

fn auth() -> [u8; 32] {
    sha256(&[b"test-auth"])
}
fn info() -> Json {
    json!({"device_id":"fixture-bulb","device_on":false,"model":"fixture","nickname":"Rml4dHVyZQ=="})
}

#[derive(Debug)]
pub(super) struct LookBarrier {
    pub entered: Semaphore,
    pub release: Semaphore,
}

struct PeerSession {
    crypto: Session,
    proof: [u8; 32],
}

pub(super) struct Wire {
    port: u16,
    sessions: Mutex<HashMap<String, PeerSession>>,
    next: AtomicUsize,
    pub received: Semaphore,
    handshake_seen: Semaphore,
    handshake_gate: Semaphore,
    reads: AtomicUsize,
    read_gate: Semaphore,
    writes: Mutex<Vec<bool>>,
    write_gate: Semaphore,
    lose_write: AtomicBool,
    fail_read: AtomicBool,
    active: AtomicUsize,
    max_active: AtomicUsize,
    pub polling: bool,
    pub relocation: bool,
    look: Arc<LookBarrier>,
}

struct Active(Arc<Wire>);
impl Drop for Active {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::SeqCst);
    }
}

struct Packet {
    path: String,
    cookie: Option<String>,
    body: Vec<u8>,
}

async fn packet(stream: &mut TcpStream) -> Option<Packet> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        if stream.read_exact(&mut byte).await.is_err() || head.len() > 16_384 {
            return None;
        }
        head.push(byte[0]);
    }
    let head = String::from_utf8(head).unwrap();
    let path = head
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap();
    let field = |wanted: &str| {
        head.lines().find_map(|line| {
            line.split_once(':')
                .filter(|(key, _)| key.eq_ignore_ascii_case(wanted))
                .map(|(_, value)| value.trim())
        })
    };
    let size: usize = field("content-length").unwrap_or("0").parse().unwrap();
    assert!(size < 64 * 1024);
    let mut body = vec![0; size];
    if stream.read_exact(&mut body).await.is_err() {
        return None;
    }
    Some(Packet {
        path: path.to_owned(),
        cookie: field("cookie").map(str::to_owned),
        body,
    })
}

async fn connection(mut stream: TcpStream, wire: Arc<Wire>) {
    let Some(Packet { path, cookie, body }) = packet(&mut stream).await else {
        return;
    };
    let active = wire.active.fetch_add(1, Ordering::SeqCst) + 1;
    wire.max_active.fetch_max(active, Ordering::SeqCst);
    let _active = Active(Arc::clone(&wire));
    let (status, answer, cookie) = if path == "/app/handshake1" {
        let local: [u8; 16] = body.try_into().unwrap();
        let remote = [23u8; 16];
        let cookie = format!(
            "TP_SESSIONID=fixture-{}",
            wire.next.fetch_add(1, Ordering::SeqCst)
        );
        let crypto = Session::derive(&local, &remote, &auth(), cookie.clone());
        wire.sessions.lock().unwrap().insert(
            cookie.clone(),
            PeerSession {
                crypto,
                proof: sha256(&[&remote, &local, &auth()]),
            },
        );
        (
            200,
            [&remote[..], &sha256(&[&local, &remote, &auth()])].concat(),
            Some(cookie),
        )
    } else if path == "/app/handshake2" {
        let cookie = cookie.as_deref().unwrap();
        assert_eq!(
            body,
            wire.sessions.lock().unwrap().get(cookie).unwrap().proof
        );
        wire.handshake_seen.add_permits(1);
        wire.handshake_gate.acquire().await.unwrap().forget();
        (200, Vec::new(), None)
    } else if let Some(seq) = path.strip_prefix("/app/request?seq=") {
        let seq: i32 = seq.parse().unwrap();
        let cookie = cookie.as_deref().unwrap();
        let request: Json = {
            let mut sessions = wire.sessions.lock().unwrap();
            let peer = sessions.get_mut(cookie).unwrap();
            peer.crypto.seq = seq;
            serde_json::from_slice(&peer.crypto.decrypt(&body).unwrap()).unwrap()
        };
        let method = request["method"].as_str().unwrap();
        let result = match method {
            "get_device_info" => {
                wire.reads.fetch_add(1, Ordering::SeqCst);
                wire.read_gate.acquire().await.unwrap().forget();
                info()
            }
            "set_device_info" => {
                wire.writes
                    .lock()
                    .unwrap()
                    .push(request["params"]["device_on"].as_bool().unwrap());
                wire.write_gate.acquire().await.unwrap().forget();
                if wire.lose_write.load(Ordering::SeqCst) {
                    return;
                }
                json!({})
            }
            _ => panic!("unexpected KLAP method {method}"),
        };
        if method == "get_device_info" && wire.fail_read.load(Ordering::SeqCst) {
            (403, Vec::new(), None)
        } else {
            let answer = json!({"error_code":0,"result":result}).to_string();
            let mut sessions = wire.sessions.lock().unwrap();
            let peer = sessions.get_mut(cookie).unwrap();
            peer.crypto.seq = seq.wrapping_sub(1);
            (200, peer.crypto.encrypt(answer.as_bytes()).0, None)
        }
    } else {
        panic!("unexpected KLAP path {path}");
    };
    let cookie = cookie.map_or_else(String::new, |c| format!("Set-Cookie: {c}; Path=/\r\n"));
    let head = format!(
        "HTTP/1.1 {status} OK\r\n{cookie}Content-Length: {}\r\nConnection: close\r\n\r\n",
        answer.len()
    );
    if stream.write_all(head.as_bytes()).await.is_ok() {
        let _ = stream.write_all(&answer).await;
    }
}

struct SyntheticTapo {
    tapo: Tapo,
    wire: Arc<Wire>,
}
impl Driver for SyntheticTapo {
    fn kind(&self) -> &'static str {
        "tapo"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let native = "fixture-bulb".to_owned();
            let id = ctx.device_id(&native);
            ctx.upsert_device(device(ctx, &id, &info()));
            ctx.ready();
            orders::run(
                &self.tapo,
                ctx,
                orders::Connected {
                    bulb: Bulb {
                        host: "127.0.0.1".into(),
                        port: self.wire.port,
                        auth: auth(),
                        session: None,
                    },
                    id,
                    native,
                    configured: "127.0.0.1".into(),
                    follow: self.wire.relocation,
                    mac: Some("aabbccddeeff".into()),
                    wire: Some(Arc::clone(&self.wire)),
                },
            )
            .await
        })
    }
}

#[derive(Clone, Copy)]
enum Mode {
    Normal,
    Handshake,
    Reading,
    Writing,
    Relocating,
}
struct Fixture {
    hub: Hub,
    wire: Arc<Wire>,
    driver: JoinHandle<()>,
    server: JoinHandle<()>,
    cancel: Option<Box<dyn FnOnce() + Send>>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.driver.abort();
        self.server.abort();
    }
}
impl Fixture {
    async fn start(mode: Mode, budget: Duration) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let wire = Arc::new(Wire {
            port,
            sessions: Mutex::new(HashMap::new()),
            next: AtomicUsize::new(0),
            received: Semaphore::new(0),
            handshake_seen: Semaphore::new(0),
            handshake_gate: Semaphore::new(if matches!(mode, Mode::Handshake) {
                0
            } else {
                128
            }),
            reads: AtomicUsize::new(0),
            read_gate: Semaphore::new(if matches!(mode, Mode::Reading) {
                0
            } else {
                128
            }),
            writes: Mutex::new(Vec::new()),
            write_gate: Semaphore::new(if matches!(mode, Mode::Writing) {
                0
            } else {
                128
            }),
            lose_write: AtomicBool::new(false),
            fail_read: AtomicBool::new(matches!(mode, Mode::Relocating)),
            active: AtomicUsize::new(0),
            max_active: AtomicUsize::new(0),
            polling: matches!(mode, Mode::Reading | Mode::Relocating),
            relocation: matches!(mode, Mode::Relocating),
            look: Arc::new(LookBarrier {
                entered: Semaphore::new(0),
                release: Semaphore::new(0),
            }),
        });
        let server_wire = Arc::clone(&wire);
        let server = tokio::spawn(async move {
            let mut tasks = JoinSet::new();
            loop {
                tokio::select! {
                    accepted=listener.accept()=>{let(stream,_)=accepted.unwrap();tasks.spawn(connection(stream,Arc::clone(&server_wire)));}
                    done=tasks.join_next(),if !tasks.is_empty()=>{if let Some(result)=done{result.unwrap();}}
                }
            }
        });
        let hub = Hub::new(HubOptions {
            command_timeout: budget,
            ..HubOptions::default()
        })
        .unwrap();
        let mut tapo = Tapo::new(Config {
            host: "127.0.0.1".into(),
            port,
            mac: None,
        });
        if wire.relocation {
            tapo.test_look = Some(Arc::clone(&wire.look));
        }
        let cancellation = <_>::default();
        let driver = spawn_driver(
            &hub,
            InstanceId::from("tapo"),
            Arc::new(SyntheticTapo {
                tapo,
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
        };
        f.wait(|| f.hub.device(&DeviceId::from("tapo:fixture-bulb")).is_some())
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
        .expect("KLAP boundary not reached");
    }
    fn command(&self, on: bool) -> JoinHandle<Result<(), CommandError>> {
        self.guarded(on, None)
    }
    fn guarded(
        &self,
        on: bool,
        live: Option<Arc<AtomicBool>>,
    ) -> JoinHandle<Result<(), CommandError>> {
        let hub = self.hub.clone();
        tokio::spawn(async move {
            let permit = CommandPermit::new(move |_| {
                live.as_ref().is_none_or(|live| live.load(Ordering::SeqCst))
            });
            hub.command_with_permit(
                &PointId::from("tapo:fixture-bulb/on"),
                Value::Bool(on),
                Origin::Ui,
                None,
                None,
                permit,
            )
            .await
        })
    }
    async fn stop_driver(&mut self) {
        self.cancel.take().unwrap()();
        timeout(Duration::from_millis(500), &mut self.driver)
            .await
            .expect("driver shutdown waited for KLAP")
            .unwrap();
    }
    async fn stop(mut self) {
        if self.cancel.is_some() {
            self.stop_driver().await;
        }
        self.server.abort();
        let _ = (&mut self.server).await;
    }
}
async fn barrier(gate: &Semaphore) {
    timeout(Duration::from_secs(2), gate.acquire())
        .await
        .expect("KLAP barrier not reached")
        .unwrap()
        .forget();
}

#[tokio::test]
async fn a_permitted_order_uses_the_real_klap_exchange() {
    let f = Fixture::start(Mode::Normal, Duration::from_secs(5)).await;
    assert!(f.command(true).await.unwrap().is_ok());
    assert_eq!(*f.wire.writes.lock().unwrap(), vec![true]);
    f.stop().await;
}

#[derive(Clone, Copy)]
enum Withdraw {
    Revoke,
    Abandon,
    Expire,
}
async fn withdrawn_during_handshake(withdraw: Withdraw) {
    let f = Fixture::start(Mode::Handshake, Duration::from_secs(2)).await;
    let live = Arc::new(AtomicBool::new(true));
    let call = f.guarded(true, Some(Arc::clone(&live)));
    barrier(&f.wire.received).await;
    barrier(&f.wire.handshake_seen).await;
    match withdraw {
        Withdraw::Revoke => live.store(false, Ordering::SeqCst),
        Withdraw::Abandon => {
            call.abort();
        }
        Withdraw::Expire => {}
    }
    if matches!(withdraw, Withdraw::Expire) {
        assert!(call.await.unwrap().is_err());
    } else if matches!(withdraw, Withdraw::Abandon) {
        assert!(call.await.unwrap_err().is_cancelled());
    } else {
        f.wire.handshake_gate.add_permits(16);
        assert!(call.await.unwrap().is_err());
    }
    f.wire.handshake_gate.add_permits(16);
    assert!(f.command(false).await.unwrap().is_ok());
    assert_eq!(
        *f.wire.writes.lock().unwrap(),
        vec![false],
        "withdrawn command crossed the handshake wait"
    );
    f.stop().await;
}
#[tokio::test]
async fn revoked_during_handshake_never_emits() {
    withdrawn_during_handshake(Withdraw::Revoke).await;
}
#[tokio::test]
async fn abandoned_during_handshake_never_emits() {
    withdrawn_during_handshake(Withdraw::Abandon).await;
}
#[tokio::test]
async fn expired_during_handshake_never_emits() {
    withdrawn_during_handshake(Withdraw::Expire).await;
}

#[tokio::test]
async fn a_slow_read_refuses_an_order_before_the_hub_deadline() {
    let f = Fixture::start(Mode::Reading, Duration::from_secs(2)).await;
    f.wait(|| f.wire.reads.load(Ordering::SeqCst) > 0).await;
    let result = timeout(Duration::from_millis(1800), f.command(true))
        .await
        .expect("reading blocked driver deadline")
        .unwrap();
    assert!(result.is_err());
    assert!(f.wire.writes.lock().unwrap().is_empty());
    f.stop().await;
}
#[tokio::test]
async fn a_slow_local_relocation_does_not_block_deadlines() {
    let f = Fixture::start(Mode::Relocating, Duration::from_secs(2)).await;
    barrier(&f.wire.look.entered).await;
    let result = timeout(Duration::from_millis(1800), f.command(true))
        .await
        .expect("relocation blocked driver deadline")
        .unwrap();
    assert!(result.is_err());
    assert!(f.wire.writes.lock().unwrap().is_empty());
    f.stop().await;
}
#[tokio::test]
async fn a_lost_write_response_is_never_replayed_in_a_fresh_session() {
    let f = Fixture::start(Mode::Normal, Duration::from_secs(5)).await;
    f.wire.lose_write.store(true, Ordering::SeqCst);
    assert!(f.command(true).await.unwrap().is_err());
    f.wire.lose_write.store(false, Ordering::SeqCst);
    assert!(f.command(false).await.unwrap().is_ok());
    assert_eq!(*f.wire.writes.lock().unwrap(), vec![true, false]);
    f.stop().await;
}
#[tokio::test]
async fn saturation_is_refused_while_a_write_waits() {
    let f = Fixture::start(Mode::Writing, Duration::from_secs(5)).await;
    let first = f.command(true);
    f.wait(|| f.wire.writes.lock().unwrap().len() == 1).await;
    let mut calls = JoinSet::new();
    for _ in 0..8 {
        let call = f.command(false);
        calls.spawn(async move { call.await.unwrap() });
    }
    let result = timeout(Duration::from_millis(500), calls.join_next())
        .await
        .expect("saturation did not refuse")
        .unwrap()
        .unwrap();
    assert!(result.is_err());
    f.wire.write_gate.add_permits(16);
    assert!(first.await.unwrap().is_ok());
    while calls.join_next().await.is_some() {}
    assert!(f.wire.writes.lock().unwrap().len() <= 4);
    f.stop().await;
}
#[tokio::test]
async fn distinct_fifo_values_share_one_protocol_owner() {
    let f = Fixture::start(Mode::Writing, Duration::from_secs(5)).await;
    let first = f.command(true);
    f.wait(|| f.wire.writes.lock().unwrap().len() == 1).await;
    let second = f.command(false);
    f.wire.write_gate.add_permits(2);
    assert!(first.await.unwrap().is_ok());
    assert!(second.await.unwrap().is_ok());
    assert_eq!(*f.wire.writes.lock().unwrap(), vec![true, false]);
    assert_eq!(f.wire.max_active.load(Ordering::SeqCst), 1);
    f.stop().await;
}

#[tokio::test]
async fn queued_distinct_values_are_admitted_before_the_first_response_and_stay_fifo() {
    let f = Fixture::start(Mode::Writing, Duration::from_secs(5)).await;
    let first = f.command(true);
    barrier(&f.wire.received).await;
    f.wait(|| f.wire.writes.lock().unwrap().len() == 1).await;
    let second = f.command(false);
    barrier(&f.wire.received).await;
    assert_eq!(*f.wire.writes.lock().unwrap(), vec![true]);
    f.wire.write_gate.add_permits(1);
    assert!(first.await.unwrap().is_ok());
    f.wait(|| f.wire.writes.lock().unwrap().len() == 2).await;
    assert_eq!(*f.wire.writes.lock().unwrap(), vec![true, false]);
    assert_eq!(f.wire.max_active.load(Ordering::SeqCst), 1);
    f.wire.write_gate.add_permits(1);
    assert!(second.await.unwrap().is_ok());
    f.stop().await;
}
#[tokio::test]
async fn revocation_after_emission_preserves_the_successful_answer() {
    let f = Fixture::start(Mode::Writing, Duration::from_secs(5)).await;
    let live = Arc::new(AtomicBool::new(true));
    let call = f.guarded(true, Some(Arc::clone(&live)));
    f.wait(|| f.wire.writes.lock().unwrap().len() == 1).await;
    live.store(false, Ordering::SeqCst);
    f.wire.write_gate.add_permits(1);
    assert!(call.await.unwrap().is_ok());
    assert_eq!(*f.wire.writes.lock().unwrap(), vec![true]);
    f.stop().await;
}
#[tokio::test]
async fn shutdown_drops_protocol_waits_and_refuses_queued_commands() {
    let mut f = Fixture::start(Mode::Reading, Duration::from_secs(2)).await;
    f.wait(|| f.wire.reads.load(Ordering::SeqCst) > 0).await;
    let call = f.command(true);
    f.stop_driver().await;
    f.wire.read_gate.add_permits(8);
    assert!(call.await.unwrap().is_err());
    assert!(f.wire.writes.lock().unwrap().is_empty());
    f.stop().await;
}
