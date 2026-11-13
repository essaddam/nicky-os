//! Synthetic speech and WS stages, real Hub/owner and HTTP loopback bootstrap.
use super::*;
use moli_core::{Event, InstanceId, Origin, PointId};
use moli_runtime::{CommandError, CommandPermit, Hub, HubOptions, spawn_driver};
use serde_json::{Value as Json, json};
use std::collections::VecDeque;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, oneshot};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{sleep, timeout};

#[derive(Debug)]
pub(super) struct Gate {
    entered: Semaphore,
    release: Semaphore,
}
impl Gate {
    fn new(held: bool) -> Self {
        Self {
            entered: Semaphore::new(0),
            release: Semaphore::new(if held { 0 } else { 256 }),
        }
    }
    async fn pass(&self) {
        self.entered.add_permits(1);
        self.release.acquire().await.unwrap().forget();
    }
    async fn seen(&self) {
        timeout(Duration::from_secs(3), self.entered.acquire())
            .await
            .unwrap()
            .unwrap()
            .forget();
    }
    fn free(&self) {
        self.release.add_permits(256);
    }
}
#[derive(Clone, Copy)]
enum Held {
    None,
    Speech,
    Connect,
    Load,
    Response,
    Follow,
    Subscribe,
    Pin,
}
#[derive(Debug)]
pub(super) struct Wire {
    speech: Gate,
    connect: Gate,
    load: Gate,
    response: Gate,
    follow: Gate,
    subscribe: Gate,
    pin: Gate,
    load_replies: Mutex<VecDeque<Json>>,
    texts: Mutex<Vec<String>>,
    loads: Mutex<Vec<Json>>,
    events: Mutex<VecDeque<Json>>,
    reject: AtomicBool,
    lose: AtomicBool,
    omit_clip_id: AtomicBool,
    sessions: AtomicUsize,
    pub admitted: Semaphore,
    pub stop: tokio::sync::Notify,
    returned: AtomicBool,
}
impl Wire {
    fn new(held: Held) -> Arc<Self> {
        Arc::new(Self {
            speech: Gate::new(matches!(held, Held::Speech)),
            connect: Gate::new(matches!(held, Held::Connect)),
            load: Gate::new(matches!(held, Held::Load)),
            response: Gate::new(matches!(held, Held::Response)),
            follow: Gate::new(matches!(held, Held::Follow)),
            subscribe: Gate::new(matches!(held, Held::Subscribe)),
            pin: Gate::new(matches!(held, Held::Pin)),
            load_replies: Mutex::new(VecDeque::new()),
            texts: Mutex::new(Vec::new()),
            loads: Mutex::new(Vec::new()),
            events: Mutex::new(VecDeque::from([
                json!([{}, {"audioClips":[{"id":"fixture-clip","status":"DONE"}]}]),
            ])),
            reject: AtomicBool::new(false),
            lose: AtomicBool::new(false),
            omit_clip_id: AtomicBool::new(false),
            sessions: AtomicUsize::new(0),
            admitted: Semaphore::new(0),
            stop: tokio::sync::Notify::new(),
            returned: AtomicBool::new(false),
        })
    }
    pub async fn pin(&self) -> Option<String> {
        self.pin.pass().await;
        None
    }
    pub async fn synthesize(&self, text: &str) -> anyhow::Result<Vec<u8>> {
        self.texts.lock().unwrap().push(text.to_owned());
        self.speech.pass().await;
        Ok(b"fixture wav".to_vec())
    }
    pub async fn connect(self: &Arc<Self>) -> Session {
        self.connect.pass().await;
        self.sessions.fetch_add(1, Ordering::AcqRel);
        Session {
            wire: Arc::clone(self),
            pending: None,
            rpc_tail: VecDeque::new(),
        }
    }
    fn count(&self) -> usize {
        self.loads.lock().unwrap().len()
    }
    fn free(&self) {
        for gate in [
            &self.speech,
            &self.connect,
            &self.load,
            &self.response,
            &self.follow,
            &self.subscribe,
            &self.pin,
        ] {
            gate.free();
        }
    }
}
#[derive(Debug)]
pub(super) struct Session {
    wire: Arc<Wire>,
    pending: Option<Json>,
    rpc_tail: VecDeque<Json>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.wire.sessions.fetch_sub(1, Ordering::AcqRel);
    }
}
impl Session {
    pub async fn send(&mut self, text: &str, allowed: impl Fn() -> bool) -> anyhow::Result<bool> {
        let request: Json = serde_json::from_str(text)?;
        if request[0]["command"] == "loadAudioClip" {
            self.wire.load.pass().await;
            if !allowed() {
                return Ok(false);
            }
            self.wire.loads.lock().unwrap().push(request.clone());
        }
        self.pending = Some(request);
        Ok(true)
    }
    pub async fn recv(&mut self, _limit: Duration) -> anyhow::Result<String> {
        if let Some(reply) = self.rpc_tail.pop_front() {
            return Ok(reply.to_string());
        }
        if let Some(request) = self.pending.take() {
            let command = request[0]["command"].as_str().unwrap_or("");
            let answer = match command {
                "" => json!([{"householdId":"fixture-household"},{}]),
                "getGroups" => json!([{"success":true},{"players":[{"id":"fixture-player"}]}]),
                "subscribe" => {
                    self.wire.subscribe.pass().await;
                    json!([{"success":true},{}])
                }
                "loadAudioClip" => {
                    self.wire.response.pass().await;
                    self.rpc_tail = std::mem::take(&mut *self.wire.load_replies.lock().unwrap());
                    if let Some(reply) = self.rpc_tail.pop_front() {
                        return Ok(reply.to_string());
                    }
                    anyhow::ensure!(
                        !self.wire.lose.load(Ordering::Acquire),
                        "fixture lost reply"
                    );
                    if self.wire.reject.load(Ordering::Acquire) {
                        json!([{"success":false},{"errorCode":"FIXTURE_REFUSED"}])
                    } else if self.wire.omit_clip_id.load(Ordering::Acquire) {
                        json!([{"success":true},{}])
                    } else {
                        json!([{"success":true},{"audioClipId":"fixture-clip"}])
                    }
                }
                _ => json!([{"success":true},{}]),
            };
            return Ok(answer.to_string());
        }
        self.wire.follow.pass().await;
        let event = self.wire.events.lock().unwrap().pop_front();
        if let Some(event) = event {
            Ok(event.to_string())
        } else {
            sleep(Duration::from_millis(20)).await;
            anyhow::bail!("fixture silence")
        }
    }
}
struct Synthetic {
    config: Config,
    speaker: Speaker,
    wire: Arc<Wire>,
}
impl Driver for Synthetic {
    fn kind(&self) -> &'static str {
        "sonos"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let result = orders::run_fixture(
                &self.config,
                ctx,
                self.speaker.clone(),
                Arc::clone(&self.wire),
            )
            .await;
            self.wire.returned.store(true, Ordering::Release);
            result
        })
    }
}
async fn http(mut stream: TcpStream) {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut b = [0];
        if stream.read_exact(&mut b).await.is_err() {
            return;
        }
        head.push(b[0]);
        assert!(head.len() < 16 * 1024);
    }
    let head = String::from_utf8(head).unwrap();
    let length = head
        .lines()
        .find_map(|l| {
            l.split_once(':')
                .filter(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                .map(|(_, v)| v.trim().parse::<usize>().unwrap())
        })
        .unwrap_or(0);
    assert!(length < 64 * 1024);
    let mut body = vec![0; length];
    if stream.read_exact(&mut body).await.is_err() {
        return;
    }
    let xml = if head.starts_with("GET ") {
        "<root><UDN>uuid:fixture-player</UDN><roomName>Fixture</roomName><modelName>Fixture</modelName></root>"
    } else {
        "<root><CurrentTransportState>PLAYING</CurrentTransportState><CurrentVolume>10</CurrentVolume><CurrentMute>0</CurrentMute><TrackURI></TrackURI></root>"
    };
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{xml}",
        xml.len()
    );
    let _ = stream.write_all(response.as_bytes()).await;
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
        self.wire.free();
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
    async fn new(held: Held, budget: Duration) -> Self {
        let f = Self::starting(held, budget).await;
        if matches!(held, Held::Pin) {
            f.wire.pin.seen().await;
        } else {
            wait(|| f.hub.device(&"sonos:fixture-player".into()).is_some()).await;
        }
        f
    }
    async fn force_clean(mut self) {
        self.driver.abort();
        let _ = timeout(Duration::from_secs(2), &mut self.driver)
            .await
            .unwrap();
        self.wire.free();
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
        if let Some(stop) = self.server_stop.take() {
            let _ = stop.send(());
        }
        if let Some(server) = self.server.take() {
            server.await.unwrap();
        }
    }
    async fn starting(held: Held, budget: Duration) -> Self {
        let wire = Wire::new(held);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        assert_ne!(port, 1400);
        assert_ne!(port, 1443);
        let (stop, mut stopped) = oneshot::channel();
        let server = tokio::spawn(async move {
            let mut children = JoinSet::new();
            loop {
                tokio::select! {_=&mut stopped=>break,accepted=listener.accept()=>{let(stream,_)=accepted.unwrap();children.spawn(http(stream));},done=children.join_next(),if !children.is_empty()=>{done.unwrap().unwrap();}}
            }
            children.abort_all();
            while children.join_next().await.is_some() {}
        });
        let hub = Hub::new(HubOptions {
            command_timeout: budget,
            ..HubOptions::default()
        })
        .unwrap();
        let cancellation = <_>::default();
        let driver = spawn_driver(
            &hub,
            InstanceId::from("sonos"),
            Arc::new(Synthetic {
                config: Config {
                    host: "127.0.0.1".into(),
                    announce: Some(announce::Config {
                        media_base: "http://127.0.0.1:0".into(),
                        tts: "127.0.0.1:0".into(),
                        voice: None,
                        volume: 135,
                    }),
                },
                speaker: Speaker::new("127.0.0.1", port),
                wire: Arc::clone(&wire),
            }),
            Clone::clone(&cancellation),
        );
        Self {
            hub,
            wire,
            driver,
            server: Some(server),
            server_stop: Some(stop),
            cancel: Some(Box::new(move || cancellation.cancel())),
        }
    }
    fn call(&self, text: &str) -> JoinHandle<Result<(), CommandError>> {
        self.guarded("announce", Value::from(text), None)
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
                    live.as_ref().is_none_or(|v| v.load(Ordering::Acquire))
                }),
            )
            .await
        })
    }
    async fn finish(mut self) {
        self.wire.stop.notify_one();
        self.wire.free();
        wait(|| self.wire.returned.load(Ordering::Acquire)).await;
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
        timeout(Duration::from_secs(3), &mut self.driver)
            .await
            .unwrap()
            .unwrap();
        if let Some(stop) = self.server_stop.take() {
            let _ = stop.send(());
        }
        if let Some(server) = self.server.take() {
            server.await.unwrap();
        }
        wait(|| self.wire.sessions.load(Ordering::Acquire) == 0).await;
    }
}
async fn wait(condition: impl Fn() -> bool) {
    timeout(Duration::from_secs(3), async {
        while !condition() {
            sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
}
async fn notice(events: &mut tokio::sync::broadcast::Receiver<Event>) -> String {
    timeout(Duration::from_secs(3), async {
        loop {
            if let Event::Notice { notice } = events.recv().await.unwrap() {
                return notice.message;
            }
        }
    })
    .await
    .unwrap()
}
const BUDGET: Duration = Duration::from_secs(4);

#[tokio::test]
async fn sonos_announce_authorized_witness() {
    let f = Fixture::new(Held::None, BUDGET).await;
    let c = f.call("  Fixture sentence  ");
    assert!(c.await.unwrap().is_ok());
    wait(|| f.wire.count() == 1).await;
    {
        let loads = f.wire.loads.lock().unwrap();
        assert_eq!(loads[0][0]["playerId"], "fixture-player");
        assert_eq!(loads[0][1]["volume"], 100);
        assert!(
            loads[0][1]["streamUrl"]
                .as_str()
                .unwrap()
                .starts_with("http://127.0.0.1:0/api/media/")
        );
    }
    assert_eq!(*f.wire.texts.lock().unwrap(), ["Fixture sentence"]);
    f.finish().await;
}
#[tokio::test]
async fn sonos_announce_abandon_before_load() {
    let f = Fixture::new(Held::Speech, BUDGET).await;
    let c = f.call("Old");
    f.wire.speech.seen().await;
    c.abort();
    let _ = c.await;
    f.wire.free();
    sleep(Duration::from_millis(60)).await;
    assert_eq!(f.wire.count(), 0);
    assert!(f.call("New").await.unwrap().is_ok());
    wait(|| f.wire.count() == 1).await;
    f.finish().await;
}
#[tokio::test]
async fn sonos_announce_revoke_before_load() {
    let f = Fixture::new(Held::Connect, BUDGET).await;
    let live = Arc::new(AtomicBool::new(true));
    let c = f.guarded("announce", Value::from("Old"), Some(Arc::clone(&live)));
    f.wire.connect.seen().await;
    live.store(false, Ordering::Release);
    f.wire.free();
    let _ = c.await;
    sleep(Duration::from_millis(40)).await;
    assert_eq!(f.wire.count(), 0);
    f.finish().await;
}
#[tokio::test]
async fn sonos_announce_expire_before_load() {
    let f = Fixture::new(Held::Speech, Duration::from_millis(1900)).await;
    let c = f.call("Late");
    f.wire.speech.seen().await;
    let result = timeout(Duration::from_secs(3), c).await.unwrap().unwrap();
    f.wire.free();
    sleep(Duration::from_millis(40)).await;
    assert!(result.is_err(), "no immediate success for a queued clip");
    assert_eq!(f.wire.count(), 0);
    f.finish().await;
}
#[tokio::test]
async fn sonos_announce_slow_work_keeps_receiving() {
    let f = Fixture::new(Held::Connect, BUDGET).await;
    let c = f.call("Old");
    f.wire.connect.seen().await;
    let quiet = f.guarded("quiet", Value::Bool(true), None);
    assert!(
        timeout(Duration::from_millis(500), quiet)
            .await
            .unwrap()
            .unwrap()
            .is_ok()
    );
    let volume = f.guarded("volume", Value::Int(23), None);
    assert!(
        timeout(Duration::from_secs(1), volume)
            .await
            .unwrap()
            .unwrap()
            .is_ok()
    );
    f.wire.free();
    let _ = c.await;
    f.finish().await;
}
#[tokio::test]
async fn sonos_announce_fifo_and_three_places() {
    let f = Fixture::new(Held::Response, BUDGET).await;
    let first = f.call("First");
    f.wire.response.seen().await;
    assert!(
        !first.is_finished(),
        "reply must wait for loadAudioClip response"
    );
    let second = f.call("Second");
    let third = f.call("Third");
    timeout(Duration::from_secs(1), async {
        for _ in 0..3 {
            f.wire.admitted.acquire().await.unwrap().forget();
        }
    })
    .await
    .unwrap();
    assert!(f.call("Fourth").await.unwrap().is_err());
    f.wire.free();
    assert!(first.await.unwrap().is_ok());
    assert!(second.await.unwrap().is_ok());
    assert!(third.await.unwrap().is_ok());
    assert_eq!(*f.wire.texts.lock().unwrap(), ["First", "Second", "Third"]);
    assert_eq!(f.wire.count(), 3);
    f.finish().await;
    let f = Fixture::new(Held::Follow, BUDGET).await;
    assert!(f.call("Retained").await.unwrap().is_ok());
    f.wire.follow.seen().await;
    let second = f.call("Queued second");
    let third = f.call("Queued third");
    timeout(Duration::from_secs(1), async {
        for _ in 0..3 {
            f.wire.admitted.acquire().await.unwrap().forget();
        }
    })
    .await
    .unwrap();
    assert!(
        f.call("Fourth").await.unwrap().is_err(),
        "completed reply still occupies its retained result slot"
    );
    f.wire.free();
    assert!(second.await.unwrap().is_ok());
    assert!(third.await.unwrap().is_ok());
    assert_eq!(f.wire.count(), 3);
    f.finish().await;
}
#[tokio::test]
async fn sonos_announce_quiet_before_load() {
    let f = Fixture::new(Held::Load, BUDGET).await;
    let c = f.call("Old");
    f.wire.load.seen().await;
    assert!(
        f.guarded("quiet", Value::Bool(true), None)
            .await
            .unwrap()
            .is_ok()
    );
    assert!(
        f.guarded("quiet", Value::Bool(false), None)
            .await
            .unwrap()
            .is_ok()
    );
    f.wire.free();
    let _ = c.await;
    sleep(Duration::from_millis(40)).await;
    assert_eq!(
        f.wire.count(),
        0,
        "quiet invalidates old epoch even after lifted"
    );
    f.finish().await;
}
#[tokio::test]
async fn sonos_announce_rpc_after_departure() {
    for reject in [true, false] {
        let f = Fixture::new(Held::Response, BUDGET).await;
        let mut events = f.hub.subscribe();
        let c = f.call("Sent");
        f.wire.response.seen().await;
        c.abort();
        let _ = c.await;
        f.wire.reject.store(reject, Ordering::Release);
        f.wire.free();
        let result = notice(&mut events).await;
        assert!(if reject {
            result.contains("FIXTURE_REFUSED")
        } else {
            result.contains("accept")
        });
        assert_eq!(f.wire.count(), 1);
        f.finish().await;
    }
}
#[tokio::test]
async fn sonos_announce_lost_reply_never_replays() {
    let f = Fixture::new(Held::Response, BUDGET).await;
    let mut events = f.hub.subscribe();
    let caller = f.call("Lost");
    f.wire.response.seen().await;
    caller.abort();
    let _ = caller.await;
    f.wire.lose.store(true, Ordering::Release);
    f.wire.response.free();
    let _ = notice(&mut events).await;
    assert_eq!(f.wire.count(), 1);
    f.wire.lose.store(false, Ordering::Release);
    assert!(f.call("New").await.unwrap().is_ok());
    wait(|| f.wire.count() == 2).await;
    sleep(Duration::from_millis(30)).await;
    assert_eq!(f.wire.count(), 2);
    f.finish().await;
}
#[tokio::test]
async fn sonos_announce_follow_is_not_physical_success() {
    let f = Fixture::new(Held::Follow, BUDGET).await;
    let mut events = f.hub.subscribe();
    *f.wire.events.lock().unwrap() = VecDeque::from([
        json!([{}, {"audioClips":[{"id":"other","status":"DONE"}]}]),
        json!([{}, {"audioClips":[{"id":"fixture-clip","status":"ERROR","errorCode":"FIXTURE_FETCH"}]}]),
    ]);
    assert!(f.call("Accepted").await.unwrap().is_ok());
    f.wire.follow.free();
    assert!(notice(&mut events).await.contains("FIXTURE_FETCH"));
    f.finish().await;
    for missing_id in [false, true] {
        let f = Fixture::new(Held::Follow, BUDGET).await;
        f.wire.omit_clip_id.store(missing_id, Ordering::Release);
        f.wire.events.lock().unwrap().clear();
        let mut events = f.hub.subscribe();
        assert!(f.call("Accepted but unconfirmed").await.unwrap().is_ok());
        f.wire.follow.free();
        assert!(notice(&mut events).await.contains("confirm"));
        assert_eq!(f.wire.count(), 1);
        f.finish().await;
    }
}
#[tokio::test]
async fn sonos_announce_shutdown_and_drop() {
    let f = Fixture::new(Held::Speech, BUDGET).await;
    let c = f.call("Old");
    f.wire.speech.seen().await;
    let wire = Arc::clone(&f.wire);
    f.wire.stop.notify_one();
    wait(|| f.wire.returned.load(Ordering::Acquire)).await;
    f.finish().await;
    let _ = c.await;
    sleep(Duration::from_millis(40)).await;
    assert_eq!(
        wire.count(),
        0,
        "no detached announcement after run stopped"
    );
    let mut f = Fixture::new(Held::Speech, BUDGET).await;
    let c = f.call("Forced drop");
    f.wire.speech.seen().await;
    f.driver.abort();
    assert!(
        timeout(Duration::from_secs(2), &mut f.driver)
            .await
            .unwrap()
            .unwrap_err()
            .is_cancelled()
    );
    assert!(
        !f.wire.returned.load(Ordering::Acquire),
        "forced drop is not a normal return"
    );
    f.wire.free();
    let _ = c.await;
    sleep(Duration::from_millis(40)).await;
    assert_eq!(f.wire.count(), 0);
    if let Some(stop) = f.server_stop.take() {
        let _ = stop.send(());
    }
    if let Some(server) = f.server.take() {
        server.await.unwrap();
    }
    drop(f);
    let f = Fixture::new(Held::Response, BUDGET).await;
    let mut events = f.hub.subscribe();
    let c = f.call("Already sent");
    f.wire.response.seen().await;
    f.wire.stop.notify_one();
    sleep(Duration::from_millis(20)).await;
    assert!(
        !f.wire.returned.load(Ordering::Acquire),
        "normal close still acquires the submitted RPC"
    );
    f.wire.response.free();
    wait(|| f.wire.returned.load(Ordering::Acquire)).await;
    assert!(notice(&mut events).await.contains("accept"));
    assert_eq!(f.wire.count(), 1);
    let _ = c.await;
    f.finish().await;
}

#[tokio::test]
async fn sonos_announce_r1_foreign_ack_does_not_accept_load() {
    for command in ["subscribe", "getGroups"] {
        let f = Fixture::new(Held::None, BUDGET).await;
        *f.wire.load_replies.lock().unwrap() = VecDeque::from([
            json!([{"namespace":if command=="subscribe"{"audioClip:1"}else{"groups:1"},"command":command,"playerId":"fixture-player","success":true},{}]),
            json!([{"namespace":"audioClip:1","command":"loadAudioClip","playerId":"fixture-player","success":false},{"_objectType":"globalError","errorCode":"FIXTURE_R1_REFUSED"}]),
        ]);
        let result = f.call("Foreign acknowledgement").await.unwrap();
        let count = f.wire.count();
        f.finish().await;
        assert!(
            result.is_err(),
            "foreign RPC must never make load successful"
        );
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("FIXTURE_R1_REFUSED")
        );
        assert_eq!(count, 1);
    }
}
#[tokio::test]
async fn sonos_announce_r1_malformed_does_not_accept_load() {
    for reply in [
        json!({}),
        json!([{}, {}]),
        json!([null, {}]),
        json!([{"success":true}]),
        json!([{"success":"true"},{}]),
    ] {
        let f = Fixture::new(Held::None, BUDGET).await;
        f.wire.load_replies.lock().unwrap().push_back(reply);
        let result = f.call("Malformed acknowledgement").await.unwrap();
        let count = f.wire.count();
        f.finish().await;
        assert!(result.is_err());
        assert_eq!(count, 1);
    }
}
#[tokio::test]
async fn sonos_announce_r1_subscription_timeout_never_reuses_ambiguous_socket() {
    let f = Fixture::new(Held::Subscribe, Duration::from_secs(20)).await;
    *f.wire.load_replies.lock().unwrap() = VecDeque::from([
        json!([{"namespace":"audioClip:1","command":"subscribe","playerId":"fixture-player","success":true},{}]),
        json!([{"namespace":"audioClip:1","command":"loadAudioClip","playerId":"fixture-player","success":false},{"errorCode":"FIXTURE_R1_REFUSED"}]),
    ]);
    let caller = f.call("Late subscription ACK");
    f.wire.subscribe.seen().await;
    let result = timeout(Duration::from_secs(13), caller)
        .await
        .unwrap()
        .unwrap();
    let count = f.wire.count();
    f.finish().await;
    assert!(result.is_err());
    assert_eq!(count, 0, "ambiguous preparation closes before any load");
}
#[tokio::test]
async fn sonos_announce_r1_real_ack_without_clip_and_late_caller_are_preserved() {
    for departed in [false, true] {
        let f = Fixture::new(Held::Response, BUDGET).await;
        let mut events = f.hub.subscribe();
        f.wire
            .load_replies
            .lock()
            .unwrap()
            .push_back(json!([{"success":true},{}]));
        let caller = f.call("Legitimate bare ACK");
        f.wire.response.seen().await;
        if departed {
            caller.abort();
            let _ = caller.await;
            f.wire.response.free();
            assert!(notice(&mut events).await.contains("accept"));
        } else {
            f.wire.response.free();
            assert!(caller.await.unwrap().is_ok());
        }
        assert!(notice(&mut events).await.contains("confirm"));
        assert_eq!(f.wire.count(), 1);
        f.finish().await;
    }
}
#[tokio::test]
async fn sonos_announce_r2_parallel_owners_and_pin_are_distinct() {
    let (a, b, pin) = tokio::join!(
        Fixture::starting(Held::Speech, BUDGET),
        Fixture::starting(Held::Speech, BUDGET),
        Fixture::starting(Held::Pin, BUDGET)
    );
    let independent = timeout(Duration::from_secs(2), async {
        tokio::join!(
            wait(|| a.hub.device(&"sonos:fixture-player".into()).is_some()),
            wait(|| b.hub.device(&"sonos:fixture-player".into()).is_some()),
            pin.wire.pin.seen()
        );
    })
    .await
    .is_ok();
    if !independent {
        a.force_clean().await;
        b.force_clean().await;
        pin.force_clean().await;
        panic!("speech owners blocked by another owner's pin; all fixtures collected");
    }
    let pin_held = pin.hub.device(&"sonos:fixture-player".into()).is_none();
    let ca = a.call("Owner A");
    let cb = b.call("Owner B");
    tokio::join!(a.wire.speech.seen(), b.wire.speech.seen());
    let texts_a = a.wire.texts.lock().unwrap().clone();
    let texts_b = b.wire.texts.lock().unwrap().clone();
    let pin_count = pin.wire.count();
    pin.wire.pin.free();
    wait(|| pin.hub.device(&"sonos:fixture-player".into()).is_some()).await;
    a.wire.free();
    b.wire.free();
    let first_a = ca.await.unwrap();
    let first_b = cb.await.unwrap();
    b.finish().await;
    let after_b = a.call("A after B dropped").await.unwrap();
    let count_a = a.wire.count();
    let final_pin_count = pin.wire.count();
    pin.finish().await;
    a.finish().await;
    assert!(pin_held);
    assert_eq!(texts_a, ["Owner A"]);
    assert_eq!(texts_b, ["Owner B"]);
    assert_eq!(pin_count, 0);
    assert!(first_a.is_ok());
    assert!(first_b.is_ok());
    assert!(after_b.is_ok());
    assert_eq!(count_a, 2);
    assert_eq!(final_pin_count, 0);
}
