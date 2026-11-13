//! HTTP loopback contracts only. No Sonos, discovery, TTS or WebSocket dial.
use super::*;
use moli_core::{InstanceId, Origin, PointId};
use moli_runtime::{CommandError, CommandPermit, Hub, HubOptions, spawn_driver};
use std::sync::{
    Mutex as StdMutex,
    atomic::{AtomicBool, AtomicI64, AtomicU16, AtomicUsize, Ordering},
};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, oneshot};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{sleep, timeout};
#[derive(Clone, Copy)]
enum Mode {
    Normal,
    BeforeSend,
    Poll,
    Response,
    Describe,
    Pin,
}
#[derive(Debug)]
struct Seen {
    action: String,
    body: String,
}
#[derive(Debug)]
pub(super) struct Wire {
    port: u16,
    setters: StdMutex<Vec<Seen>>,
    reads: AtomicUsize,
    pub before_entered: Semaphore,
    pub before_release: Semaphore,
    poll_entered: Semaphore,
    poll_release: Semaphore,
    response_seen: Semaphore,
    response_release: Semaphore,
    describe_seen: Semaphore,
    describe_release: Semaphore,
    pub pin_entered: Semaphore,
    pub pin_release: Semaphore,
    status: AtomicU16,
    lose: AtomicBool,
    actual_volume: AtomicI64,
    actual_mute: AtomicBool,
    actual_playing: AtomicBool,
    returned: AtomicBool,
    pub stop: tokio::sync::Notify,
    pub admitted: AtomicUsize,
}
impl Wire {
    pub async fn before_send(&self) {
        self.before_entered.add_permits(1);
        self.before_release.acquire().await.unwrap().forget();
    }
    fn count(&self) -> usize {
        self.setters.lock().unwrap().len()
    }
}
struct Synthetic {
    config: Config,
    speaker: Speaker,
    cached: bool,
}
impl Driver for Synthetic {
    fn kind(&self) -> &'static str {
        "sonos"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            if self.cached {
                let id = ctx.device_id("fixture-player");
                ctx.upsert_device(device(
                    ctx,
                    &id,
                    "Fixture",
                    "Fixture",
                    self.config.announce.is_some(),
                ));
                let old = ctx.device_id("retired-player");
                ctx.upsert_device(device(
                    ctx,
                    &old,
                    "Old fixture",
                    "Fixture",
                    self.config.announce.is_some(),
                ));
            }
            let result = run_at(&self.config, ctx, self.speaker.clone()).await;
            if let Some(wire) = &self.speaker.wire {
                wire.returned.store(true, Ordering::Release);
            }
            result
        })
    }
}
async fn request(stream: &mut TcpStream) -> Option<(String, String, String)> {
    let mut header = Vec::new();
    while !header.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        if stream.read_exact(&mut byte).await.is_err() {
            return None;
        }
        header.push(byte[0]);
        assert!(header.len() < 16 * 1024);
    }
    let header = String::from_utf8(header).unwrap();
    let path = header
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .to_owned();
    let value = |key: &str| {
        header.lines().find_map(|line| {
            line.split_once(':')
                .filter(|(name, _)| name.eq_ignore_ascii_case(key))
                .map(|(_, v)| v.trim())
        })
    };
    let len = value("content-length")
        .unwrap_or("0")
        .parse::<usize>()
        .unwrap();
    assert!(len < 64 * 1024);
    let mut body = vec![0; len];
    stream.read_exact(&mut body).await.ok()?;
    let action = value("soapaction")
        .and_then(|a| a.trim_matches('"').rsplit_once('#'))
        .map_or("", |(_, a)| a)
        .to_owned();
    Some((path, action, String::from_utf8(body).unwrap()))
}
async fn connection(mut stream: TcpStream, wire: Arc<Wire>) {
    let Some((path, action, body)) = request(&mut stream).await else {
        return;
    };
    let (status, xml) = if path == "/xml/device_description.xml" {
        wire.describe_seen.add_permits(1);
        wire.describe_release.acquire().await.unwrap().forget();
        (200,"<root><device><UDN>uuid:fixture-player</UDN><roomName>Fixture</roomName><modelName>Fixture</modelName></device></root>".to_owned())
    } else if action.starts_with("Get") {
        wire.reads.fetch_add(1, Ordering::AcqRel);
        if action == "GetTransportInfo" {
            wire.poll_entered.add_permits(1);
            wire.poll_release.acquire().await.unwrap().forget();
        }
        let data = match action.as_str() {
            "GetTransportInfo" => format!(
                "<CurrentTransportState>{}</CurrentTransportState>",
                if wire.actual_playing.load(Ordering::Acquire) {
                    "PLAYING"
                } else {
                    "PAUSED"
                }
            ),
            "GetVolume" => format!(
                "<CurrentVolume>{}</CurrentVolume>",
                wire.actual_volume.load(Ordering::Acquire)
            ),
            "GetMute" => format!(
                "<CurrentMute>{}</CurrentMute>",
                u8::from(wire.actual_mute.load(Ordering::Acquire))
            ),
            "GetPositionInfo" => {
                "<TrackURI>fixture:music</TrackURI><TrackMetaData></TrackMetaData>".to_owned()
            }
            _ => panic!("unexpected read {action}"),
        };
        (200, data)
    } else {
        assert!(matches!(
            action.as_str(),
            "Play" | "Pause" | "SetVolume" | "SetMute"
        ));
        if wire.status.load(Ordering::Acquire) == 200 {
            match action.as_str() {
                "Play" => wire.actual_playing.store(true, Ordering::Release),
                "Pause" => wire.actual_playing.store(false, Ordering::Release),
                "SetVolume" => wire.actual_volume.store(
                    tag(&body, "DesiredVolume").unwrap().parse().unwrap(),
                    Ordering::Release,
                ),
                "SetMute" => wire
                    .actual_mute
                    .store(tag(&body, "DesiredMute") == Some("1"), Ordering::Release),
                _ => unreachable!(),
            }
        }
        wire.setters.lock().unwrap().push(Seen { action, body });
        wire.response_seen.add_permits(1);
        wire.response_release.acquire().await.unwrap().forget();
        if wire.lose.load(Ordering::Acquire) {
            return;
        }
        let status = wire.status.load(Ordering::Acquire);
        (
            status,
            if status == 200 {
                "<ok/>"
            } else {
                "<s:Fault><errorCode>701</errorCode></s:Fault>"
            }
            .to_owned(),
        )
    };
    let head = format!(
        "HTTP/1.1 {status} Fixture\r\nContent-Length: {}\r\nConnection: close\r\nContent-Type: text/xml\r\n\r\n",
        xml.len()
    );
    if stream.write_all(head.as_bytes()).await.is_ok() {
        let _ = stream.write_all(xml.as_bytes()).await;
    }
}
struct Fixture {
    hub: Hub,
    wire: Arc<Wire>,
    driver: JoinHandle<()>,
    server: Option<JoinHandle<()>>,
    server_stop: Option<oneshot::Sender<()>>,
    cancel: Option<Box<dyn FnOnce() + Send>>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
        self.driver.abort();
        if let Some(server) = &self.server {
            server.abort();
        }
    }
}
impl Fixture {
    async fn new(mode: Mode, budget: Duration, speaks: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        assert_ne!(port, 1400);
        let permits = |held: bool| if held { 0 } else { 128 };
        let wire = Arc::new(Wire {
            port,
            setters: StdMutex::new(Vec::new()),
            reads: AtomicUsize::new(0),
            before_entered: Semaphore::new(0),
            before_release: Semaphore::new(permits(matches!(mode, Mode::BeforeSend))),
            poll_entered: Semaphore::new(0),
            poll_release: Semaphore::new(permits(matches!(mode, Mode::Poll))),
            response_seen: Semaphore::new(0),
            response_release: Semaphore::new(permits(matches!(mode, Mode::Response))),
            describe_seen: Semaphore::new(0),
            describe_release: Semaphore::new(permits(matches!(mode, Mode::Describe))),
            pin_entered: Semaphore::new(0),
            pin_release: Semaphore::new(permits(matches!(mode, Mode::Pin))),
            status: AtomicU16::new(200),
            lose: AtomicBool::new(false),
            actual_volume: AtomicI64::new(10),
            actual_mute: AtomicBool::new(false),
            actual_playing: AtomicBool::new(true),
            returned: AtomicBool::new(false),
            stop: tokio::sync::Notify::new(),
            admitted: AtomicUsize::new(0),
        });
        let (stop, mut stopped) = oneshot::channel();
        let remote = Arc::clone(&wire);
        let server = tokio::spawn(async move {
            let mut handlers = JoinSet::new();
            loop {
                tokio::select! {_=&mut stopped=>break,accepted=listener.accept()=>{let(stream,_)=accepted.unwrap();handlers.spawn(connection(stream,Arc::clone(&remote)));},done=handlers.join_next(),if !handlers.is_empty()=>{done.unwrap().unwrap();}}
            }
            handlers.abort_all();
            while handlers.join_next().await.is_some() {}
        });
        let hub = Hub::new(HubOptions {
            command_timeout: budget,
            ..HubOptions::default()
        })
        .unwrap();
        let cancellation = <_>::default();
        let config = Config {
            host: "127.0.0.1".into(),
            announce: speaks.then(|| announce::Config {
                media_base: "http://127.0.0.1:0".into(),
                tts: "127.0.0.1:0".into(),
                voice: None,
                volume: 1,
            }),
        };
        let driver = spawn_driver(
            &hub,
            InstanceId::from("sonos"),
            Arc::new(Synthetic {
                config,
                speaker: Speaker {
                    host: Arc::from("127.0.0.1"),
                    port: wire.port,
                    wire: Some(Arc::clone(&wire)),
                },
                cached: matches!(mode, Mode::Describe | Mode::Pin),
            }),
            Clone::clone(&cancellation),
        );
        let f = Self {
            hub,
            wire,
            driver,
            server: Some(server),
            server_stop: Some(stop),
            cancel: Some(Box::new(move || cancellation.cancel())),
        };
        if matches!(mode, Mode::Describe) {
            barrier(&f.wire.describe_seen).await;
        } else if matches!(mode, Mode::Pin) {
            barrier(&f.wire.pin_entered).await;
        } else {
            f.wait(|| f.hub.device(&"sonos:fixture-player".into()).is_some())
                .await;
        }
        f
    }
    async fn wait(&self, condition: impl Fn() -> bool) {
        timeout(Duration::from_secs(2), async {
            while !condition() {
                sleep(Duration::from_millis(2)).await;
            }
        })
        .await
        .unwrap();
    }
    fn call(&self, key: &str, value: Value) -> JoinHandle<Result<(), CommandError>> {
        self.guarded(key, value, None)
    }
    fn guarded(
        &self,
        key: &str,
        value: Value,
        live: Option<Arc<AtomicBool>>,
    ) -> JoinHandle<Result<(), CommandError>> {
        let hub = self.hub.clone();
        let point = PointId::from(format!("sonos:fixture-player/{key}"));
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
    async fn finish(mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
        timeout(Duration::from_secs(2), &mut self.driver)
            .await
            .unwrap()
            .unwrap();
        if let Some(stop) = self.server_stop.take() {
            let _ = stop.send(());
        }
        if let Some(server) = self.server.take() {
            server.await.unwrap();
        }
    }
}
async fn barrier(semaphore: &Semaphore) {
    timeout(Duration::from_secs(2), semaphore.acquire())
        .await
        .unwrap()
        .unwrap()
        .forget();
}
#[tokio::test]
async fn sonos_soap_authorized_witness_preserves_the_action_and_payload() {
    let f = Fixture::new(Mode::Normal, Duration::from_secs(5), false).await;
    assert!(f.call("volume", Value::Int(23)).await.unwrap().is_ok());
    assert_eq!(f.wire.count(), 1);
    {
        let seen = f.wire.setters.lock().unwrap();
        assert_eq!(seen[0].action, "SetVolume");
        assert!(seen[0].body.contains("<DesiredVolume>23</DesiredVolume>"));
    }
    f.finish().await;
}
#[tokio::test]
async fn sonos_soap_revocation_while_transport_is_held_prevents_the_setter() {
    let f = Fixture::new(Mode::BeforeSend, Duration::from_secs(5), false).await;
    let live = Arc::new(AtomicBool::new(true));
    let call = f.guarded("mute", Value::Bool(true), Some(Arc::clone(&live)));
    barrier(&f.wire.before_entered).await;
    live.store(false, Ordering::Release);
    f.wire.before_release.add_permits(1);
    let result = call.await.unwrap();
    assert_eq!(
        f.wire.count(),
        0,
        "revoked setter emitted after preparation wait"
    );
    assert!(result.is_err());
    f.finish().await;
}
#[tokio::test]
async fn sonos_soap_abandonment_after_claim_prevents_the_setter() {
    let f = Fixture::new(Mode::BeforeSend, Duration::from_secs(5), false).await;
    let call = f.call("playing", Value::Bool(false));
    barrier(&f.wire.before_entered).await;
    call.abort();
    assert!(call.await.unwrap_err().is_cancelled());
    f.wire.before_release.add_permits(1);
    f.wire.before_release.add_permits(128);
    assert!(f.call("volume", Value::Int(99)).await.unwrap().is_ok());
    assert_eq!(f.wire.count(), 1, "caller gone but first SOAP still left");
    assert!(
        f.wire
            .setters
            .lock()
            .unwrap()
            .iter()
            .all(|s| s.action != "Pause")
    );
    f.finish().await;
}
#[tokio::test]
async fn sonos_soap_expiration_during_preparation_prevents_late_setter() {
    let f = Fixture::new(Mode::BeforeSend, Duration::from_secs(2), false).await;
    let call = f.call("volume", Value::Int(23));
    barrier(&f.wire.before_entered).await;
    assert!(call.await.unwrap().is_err());
    f.wire.before_release.add_permits(1);
    f.wire.before_release.add_permits(128);
    let second = f.call("volume", Value::Int(99));
    assert!(second.await.unwrap().is_ok());
    assert_eq!(f.wire.count(), 1, "expired setter emitted after release");
    assert!(
        f.wire
            .setters
            .lock()
            .unwrap()
            .iter()
            .all(|s| !s.body.contains("<DesiredVolume>23</DesiredVolume>"))
    );
    f.finish().await;
}
#[tokio::test]
async fn sonos_soap_slow_poll_still_serves_quiet_and_its_reply() {
    let f = Fixture::new(Mode::Poll, Duration::from_secs(2), true).await;
    barrier(&f.wire.poll_entered).await;
    let reply = timeout(
        Duration::from_millis(500),
        f.call("quiet", Value::Bool(true)),
    )
    .await
    .expect("poll blocked quiet reception")
    .unwrap();
    assert!(reply.is_ok());
    let Value::Int(until) = f
        .hub
        .state(&PointId::from("sonos:fixture-player/quiet_until"))
        .unwrap()
        .value
    else {
        panic!("quiet until must stay milliseconds");
    };
    let expected = i128::from(moli_core::now_ms()) + i128::try_from(QUIET_FOR.as_millis()).unwrap();
    assert!((i128::from(until) - expected).abs() < 2000);
    assert!(
        timeout(Duration::from_millis(500), f.call("volume", Value::Int(55)))
            .await
            .unwrap()
            .unwrap()
            .is_ok(),
        "held poll must not hide setter"
    );
    f.wire.poll_release.add_permits(1);
    f.finish().await;
}

#[tokio::test]
async fn sonos_soap_two_admissions_remain_fifo_while_the_first_result_waits() {
    let f = Fixture::new(Mode::Response, Duration::from_secs(5), false).await;
    let first = f.call("volume", Value::Int(21));
    barrier(&f.wire.response_seen).await;
    let second = f.call("volume", Value::Int(22));
    timeout(Duration::from_millis(500), async {
        while f.wire.admitted.load(Ordering::Acquire) < 2 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("first RPC hid the second admission");
    assert!(!first.is_finished());
    assert_eq!(f.wire.count(), 1);
    f.wire.response_release.add_permits(128);
    assert!(first.await.unwrap().is_ok());
    assert!(second.await.unwrap().is_ok());
    {
        let sent = f.wire.setters.lock().unwrap();
        assert_eq!(sent.len(), 2);
        assert!(sent[0].body.contains("<DesiredVolume>21</DesiredVolume>"));
        assert!(sent[1].body.contains("<DesiredVolume>22</DesiredVolume>"));
    }
    f.finish().await;
    let f = Fixture::new(Mode::Response, Duration::from_secs(5), false).await;
    let mut callers = Vec::new();
    for n in 0..4 {
        callers.push(f.call("volume", Value::Int(30 + n)));
        if n == 0 {
            barrier(&f.wire.response_seen).await;
        }
        f.wait(|| f.wire.admitted.load(Ordering::Acquire) == usize::try_from(n + 1).unwrap())
            .await;
    }
    assert!(
        timeout(Duration::from_millis(250), f.call("volume", Value::Int(90)))
            .await
            .unwrap()
            .unwrap()
            .is_err()
    );
    assert_eq!(f.wire.count(), 1);
    for caller in callers {
        caller.abort();
        assert!(caller.await.unwrap_err().is_cancelled());
    }
    f.wire.response_release.add_permits(128);
    f.finish().await;
}
#[tokio::test]
async fn sonos_soap_success_after_caller_departure_preserves_the_acquired_state() {
    let f = Fixture::new(Mode::Response, Duration::from_secs(5), false).await;
    let mut events = f.hub.subscribe();
    let call = f.call("volume", Value::Int(77));
    barrier(&f.wire.response_seen).await;
    call.abort();
    assert!(call.await.unwrap_err().is_cancelled());
    f.wire.response_release.add_permits(1);
    let reached = timeout(Duration::from_secs(2), async {
        loop {
            if f.hub
                .state(&PointId::from("sonos:fixture-player/volume"))
                .is_some_and(|v| v.value.as_f64() == Some(77.0))
            {
                break;
            }
            sleep(Duration::from_millis(2)).await;
        }
    })
    .await;
    if reached.is_err() {
        let mut observations = Vec::new();
        while let Ok(event) = events.try_recv() {
            observations.push(event);
        }
        panic!(
            "acquired state absent: actual_volume={}, state={:?}, setters={:?}, events={observations:?}",
            f.wire.actual_volume.load(Ordering::Acquire),
            f.hub.state(&PointId::from("sonos:fixture-player/volume")),
            f.wire.setters.lock().unwrap()
        );
    }
    assert_eq!(f.wire.count(), 1);
    f.finish().await;
}
#[tokio::test]
async fn sonos_soap_failure_after_caller_departure_is_preserved_in_a_notice() {
    let f = Fixture::new(Mode::Response, Duration::from_secs(5), false).await;
    f.wire.status.store(500, Ordering::Release);
    let mut events = f.hub.subscribe();
    let call = f.call("mute", Value::Bool(true));
    barrier(&f.wire.response_seen).await;
    call.abort();
    assert!(call.await.unwrap_err().is_cancelled());
    f.wire.response_release.add_permits(1);
    timeout(Duration::from_secs(1), async {
        loop {
            if let moli_core::Event::Notice { notice } = events.recv().await.unwrap() {
                assert!(notice.message.contains("701"));
                break;
            }
        }
    })
    .await
    .expect("late SOAP failure was lost with the caller");
    assert_eq!(f.wire.count(), 1);
    f.finish().await;
}
#[tokio::test]
async fn sonos_soap_lost_response_is_not_replayed_on_a_new_connection() {
    let f = Fixture::new(Mode::Normal, Duration::from_secs(5), false).await;
    f.wire.lose.store(true, Ordering::Release);
    assert!(f.call("mute", Value::Bool(true)).await.unwrap().is_err());
    assert_eq!(f.wire.count(), 1);
    f.wire.lose.store(false, Ordering::Release);
    assert!(f.call("mute", Value::Bool(false)).await.unwrap().is_ok());
    assert_eq!(f.wire.count(), 2);
    f.finish().await;
}
#[tokio::test]
async fn sonos_soap_cached_commands_are_refused_while_description_is_pending() {
    let f = Fixture::new(Mode::Describe, Duration::from_secs(2), false).await;
    let answer = timeout(
        Duration::from_millis(500),
        f.call("playing", Value::Bool(true)),
    )
    .await
    .expect("description hid cached command deadline")
    .unwrap();
    assert!(answer.is_err());
    assert_eq!(f.wire.count(), 0);
    f.wire.describe_release.add_permits(128);
    f.wait(|| f.wire.reads.load(Ordering::Acquire) > 0).await;
    assert!(
        f.hub
            .command(
                &PointId::from("sonos:retired-player/playing"),
                Value::Bool(true),
                Origin::Ui,
                None,
            )
            .await
            .is_err()
    );
    assert_eq!(f.wire.count(), 0);
    f.finish().await;
}
#[tokio::test]
async fn sonos_soap_cached_commands_are_refused_while_the_pin_job_is_pending() {
    let f = Fixture::new(Mode::Pin, Duration::from_secs(2), true).await;
    let answer = timeout(Duration::from_millis(500), f.call("volume", Value::Int(33)))
        .await
        .expect("pin job hid cached command deadline")
        .unwrap();
    assert!(answer.is_err());
    assert_eq!(f.wire.count(), 0);
    f.wire.pin_release.add_permits(128);
    f.finish().await;
    let f = Fixture::new(Mode::Pin, Duration::from_secs(5), true).await;
    f.wire.stop.notify_one();
    f.wait(|| f.wire.returned.load(Ordering::Acquire)).await;
    assert_eq!(f.wire.count(), 0);
    f.finish().await;
    let f = Fixture::new(Mode::Response, Duration::from_secs(5), false).await;
    let call = f.call("mute", Value::Bool(true));
    barrier(&f.wire.response_seen).await;
    f.wire.stop.notify_one();
    assert!(call.await.unwrap().is_err());
    f.wire.response_release.add_permits(1);
    f.wait(|| f.wire.returned.load(Ordering::Acquire)).await;
    assert!(
        f.hub
            .state(&PointId::from("sonos:fixture-player/mute"))
            .is_some_and(|s| s.value == Value::Bool(true))
    );
    f.finish().await;
    let mut f = Fixture::new(Mode::Response, Duration::from_secs(5), false).await;
    let call = f.call("mute", Value::Bool(true));
    barrier(&f.wire.response_seen).await;
    let wire = Arc::clone(&f.wire);
    f.cancel.take().unwrap()();
    assert!(call.await.unwrap().is_err());
    f.finish().await;
    assert!(
        !wire.returned.load(Ordering::Acquire),
        "forced supervisor Drop is not normal collection"
    );
}
