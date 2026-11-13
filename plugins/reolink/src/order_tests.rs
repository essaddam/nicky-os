//! Owned synthetic driver/voice/RTSP fixtures. No account, vault, LAN or real audio.
use super::*;
use moli_core::{InstanceId, Origin, PointId};
use moli_runtime::voice::{Answer, Pcm, Said, VoiceBrain};
use moli_runtime::{CommandError, Hub, HubOptions, spawn_driver};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::task::{Context, Poll, Waker};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Notify, Semaphore, oneshot};
use tokio::task::{AbortHandle, JoinError, JoinHandle};
use tokio::time::{sleep, timeout};

const WAIT: Duration = Duration::from_secs(3);
type Checked<T> = Result<T, String>;
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}
async fn seen(s: &Semaphore, label: &str) -> Checked<()> {
    timeout(WAIT, s.acquire())
        .await
        .map_err(|e| format!("{label}: {e}"))?
        .map_err(|e| format!("{label}: {e}"))?
        .forget();
    Ok(())
}
async fn wait(label: &str, test: impl Fn() -> bool) -> Checked<()> {
    timeout(WAIT, async {
        while !test() {
            sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .map_err(|e| format!("{label}: {e}"))
}

#[derive(Debug)]
pub(super) struct Gate {
    held: AtomicBool,
    entered: Semaphore,
    waker: Mutex<Option<Waker>>,
    wake: Notify,
}
impl Gate {
    fn new(held: bool) -> Self {
        Self {
            held: AtomicBool::new(held),
            entered: Semaphore::new(0),
            waker: Mutex::new(None),
            wake: Notify::new(),
        }
    }
    pub fn free(&self) {
        self.held.store(false, Ordering::Release);
        if let Some(w) = lock(&self.waker).take() {
            w.wake();
        }
        self.wake.notify_waiters();
    }
    async fn pass(&self) {
        self.entered.add_permits(1);
        while self.held.load(Ordering::Acquire) {
            let wake = self.wake.notified();
            if !self.held.load(Ordering::Acquire) {
                break;
            }
            wake.await;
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
}
struct Task {
    label: String,
    abort: Option<AbortHandle>,
    join: Pin<Box<dyn Future<Output = Result<Checked<()>, JoinError>> + Send>>,
    cancelled: bool,
}
#[derive(Default)]
struct Registry {
    tasks: Mutex<Vec<Task>>,
    bad: Mutex<Vec<String>>,
}
impl std::fmt::Debug for Registry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Registry")
            .field("pending", &lock(&self.tasks).len())
            .finish_non_exhaustive()
    }
}
impl Registry {
    fn own(&self, label: &str, task: JoinHandle<Checked<()>>) {
        let abort = task.abort_handle();
        lock(&self.tasks).push(Task {
            label: label.into(),
            abort: Some(abort),
            join: Box::pin(task),
            cancelled: false,
        });
    }
    fn unit(&self, label: &str, task: JoinHandle<()>) {
        let abort = task.abort_handle();
        lock(&self.tasks).push(Task {
            label: label.into(),
            abort: Some(abort),
            join: Box::pin(async move { task.await.map(|()| Ok(())) }),
            cancelled: false,
        });
    }
    fn spawn(&self, label: &str, work: impl Future<Output = Checked<()>> + Send + 'static) {
        self.own(label, tokio::spawn(work));
    }
    fn abort_all(&self) {
        for task in &mut *lock(&self.tasks) {
            task.cancelled = true;
            if let Some(abort) = &task.abort {
                abort.abort();
            }
        }
    }
    async fn collect_task(&self, mut task: Task) -> Checked<()> {
        let first = timeout(WAIT, &mut task.join).await;
        let watchdog = first.is_err();
        let joined = if let Ok(joined) = first {
            Some(joined)
        } else {
            task.cancelled = true;
            if let Some(abort) = &task.abort {
                abort.abort();
            }
            timeout(WAIT, &mut task.join).await.ok()
        };
        let mut error = None;
        let detail = match joined {
            Some(Ok(Ok(()))) => "Complete".to_owned(),
            Some(Err(e)) if e.is_cancelled() && task.cancelled => "CancelledExpected".to_owned(),
            Some(Ok(Err(e))) => {
                error = Some(e.clone());
                format!("FixtureError({e})")
            }
            Some(Err(e)) => {
                error = Some(e.to_string());
                format!("JoinError({e})")
            }
            None => {
                let label = task.label.clone();
                lock(&self.tasks).push(task);
                return Err(format!("{label} Unconfirmed"));
            }
        };
        eprintln!(
            "REOLINK-COLLECT {}: {detail}; watchdog={watchdog}",
            task.label
        );
        if watchdog {
            return Err(format!("{} watchdog", task.label));
        }
        if let Some(error) = error {
            return Err(error);
        }
        Ok(())
    }
    async fn collect_one(&self, id: tokio::task::Id) -> Checked<()> {
        let mut task = {
            let mut tasks = lock(&self.tasks);
            let at = tasks
                .iter()
                .position(|t| t.abort.as_ref().is_some_and(|a| a.id() == id))
                .ok_or("caller handle not owned")?;
            tasks.remove(at)
        };
        task.cancelled = true;
        if let Some(abort) = &task.abort {
            abort.abort();
        }
        self.collect_task(task).await
    }
    async fn collect(&self) -> Checked<()> {
        let mut errors = Vec::new();
        loop {
            let pending = std::mem::take(&mut *lock(&self.tasks));
            if pending.is_empty() {
                break;
            }
            for task in pending {
                if let Err(error) = self.collect_task(task).await {
                    errors.push(error);
                }
            }
            if !errors.is_empty() {
                break;
            }
        }
        errors.extend(lock(&self.bad).iter().cloned());
        if self.tasks.is_poisoned() || self.bad.is_poisoned() {
            errors.push("registry poison".into());
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("; "))
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Held {
    None,
    Tts,
    Scan,
    Poll,
    Setup,
    PlayRefused,
    Flood,
    PartialSetup,
    PartialAudio,
}
#[derive(Debug)]
pub(super) struct Wire {
    registry: Arc<Registry>,
    pub station: std::net::SocketAddr,
    tts: Gate,
    scan: Gate,
    poll: Gate,
    setup: Gate,
    partial: Gate,
    partial_kind: usize,
    partial_once: AtomicBool,
    reject_play: AtomicBool,
    ready: AtomicBool,
    pub returned: AtomicBool,
    pub stop: Notify,
    stop_seen: Semaphore,
    pub commands: AtomicUsize,
    deadlines: Mutex<Vec<std::time::Instant>>,
    interphone: Option<door::Interphone>,
    visitor: AtomicBool,
    person: AtomicBool,
    polls_applied: AtomicUsize,
    play_received: Semaphore,
    jobs_done: AtomicUsize,
    business: AtomicUsize,
    audio: AtomicUsize,
    setup_written: AtomicUsize,
    pcm_samples: AtomicUsize,
    setup_response: Gate,
    setup_received: Semaphore,
    tts_texts: Mutex<Vec<String>>,
    teardown: Mutex<Vec<String>>,
    sockets: AtomicUsize,
    flood: AtomicBool,
    drain_reads: AtomicUsize,
    max_drain_reads: AtomicUsize,
}
impl Wire {
    fn new(
        registry: Arc<Registry>,
        at: std::net::SocketAddr,
        held: Held,
        interphone: Option<door::Interphone>,
    ) -> Arc<Self> {
        Arc::new(Self {
            registry,
            station: at,
            tts: Gate::new(held == Held::Tts),
            scan: Gate::new(held == Held::Scan),
            poll: Gate::new(held == Held::Poll),
            setup: Gate::new(held == Held::Setup),
            partial: Gate::new(matches!(held, Held::PartialSetup | Held::PartialAudio)),
            partial_kind: if held == Held::PartialAudio { 3 } else { 1 },
            partial_once: AtomicBool::new(matches!(held, Held::PartialSetup | Held::PartialAudio)),
            reject_play: AtomicBool::new(held == Held::PlayRefused),
            ready: AtomicBool::new(false),
            returned: AtomicBool::new(false),
            stop: Notify::new(),
            stop_seen: Semaphore::new(0),
            commands: AtomicUsize::new(0),
            deadlines: Mutex::new(Vec::new()),
            interphone,
            visitor: AtomicBool::new(false),
            person: AtomicBool::new(false),
            polls_applied: AtomicUsize::new(0),
            play_received: Semaphore::new(0),
            jobs_done: AtomicUsize::new(0),
            business: AtomicUsize::new(0),
            audio: AtomicUsize::new(0),
            setup_written: AtomicUsize::new(0),
            pcm_samples: AtomicUsize::new(1600),
            setup_response: Gate::new(false),
            setup_received: Semaphore::new(0),
            tts_texts: Mutex::new(Vec::new()),
            teardown: Mutex::new(Vec::new()),
            sockets: AtomicUsize::new(0),
            flood: AtomicBool::new(held == Held::Flood),
            drain_reads: AtomicUsize::new(0),
            max_drain_reads: AtomicUsize::new(0),
        })
    }

    pub fn collected(&self, label: &str, error: Option<&JoinError>, expected: bool) {
        let detail = match error {
            None => "Complete",
            Some(error) if expected && error.is_cancelled() => "CancelledExpected",
            Some(error) => {
                lock(&self.registry.bad).push(format!("{label} unexpected JoinError: {error}"));
                "JoinError"
            }
        };
        eprintln!("REOLINK-CHILD {label}: {detail}");
    }
    pub fn adopt_set<T: Send + 'static>(
        &self,
        label: &'static str,
        mut set: tokio::task::JoinSet<T>,
    ) {
        let future = async move {
            while let Some(joined) = set.join_next().await {
                match joined {
                    Ok(_) => eprintln!("REOLINK-CHILD {label}: Complete"),
                    Err(error) if error.is_cancelled() => {
                        eprintln!("REOLINK-CHILD {label}: CancelledExpected");
                    }
                    Err(error) => {
                        return Ok(Err(format!("{label} unexpected child JoinError: {error}")));
                    }
                }
            }
            Ok(Ok(()))
        };
        lock(&self.registry.tasks).push(Task {
            label: format!("collected {label} set"),
            abort: None,
            join: Box::pin(future),
            cancelled: true,
        });
    }
    pub fn job(self: &Arc<Self>) -> JobLife {
        JobLife(Arc::clone(self))
    }
    pub fn poll_applied(&self) {
        self.polls_applied.fetch_add(1, Ordering::AcqRel);
    }
    pub fn became_ready(&self) {
        self.ready.store(true, Ordering::Release);
    }
    pub async fn next(&self, ctx: &mut DriverCtx) -> Option<CommandRequest> {
        let command = tokio::select! {biased;()=self.stop.notified()=>{self.stop_seen.add_permits(1);None},command=ctx.next_command()=>command};
        if let Some(command) = &command {
            lock(&self.deadlines).push(command.deadline);
            self.commands.fetch_add(1, Ordering::AcqRel);
        }
        command
    }
    pub fn snapshot() -> Image {
        Image {
            content_type: "image/jpeg".into(),
            bytes: vec![0xff, 0xd8, 0xff, 0xd9],
        }
    }
    pub async fn http(&self, cmd: &str, _body: &Json) -> anyhow::Result<Vec<Json>> {
        let answer = match cmd {
            "Login" => json!({"Token":{"name":"fixture-token","leaseTime":3600}}),
            "GetDevInfo" => {
                self.scan.pass().await;
                json!({"DevInfo":{"model":"Fixture"}})
            }
            "GetChannelstatus" => {
                json!({"status":[{"channel":0,"uid":"fixture-camera","name":"Fixture","online":1}]})
            }
            "GetEvents" => {
                if self.ready.load(Ordering::Acquire) {
                    self.poll.pass().await;
                }
                json!({"md":{"support":1,"alarm_state":0},"visitor":{"support":1,"alarm_state":i64::from(self.visitor.load(Ordering::Acquire))},"ai":{"people":{"support":1,"alarm_state":i64::from(self.person.load(Ordering::Acquire))}}})
            }
            _ => anyhow::bail!("unprepared fixture HTTP method"),
        };
        Ok(vec![json!({"cmd":cmd,"code":0,"value":answer})])
    }
    fn free(&self) {
        self.tts.free();
        self.scan.free();
        self.poll.free();
        self.setup.free();
        self.partial.free();
        self.setup_response.free();
        self.flood.store(false, Ordering::Release);
    }
    pub fn drain(self: &Arc<Self>) -> DrainLife {
        self.drain_reads.store(0, Ordering::Release);
        DrainLife(Arc::clone(self))
    }
}
pub(super) struct JobLife(Arc<Wire>);
impl Drop for JobLife {
    fn drop(&mut self) {
        self.0.jobs_done.fetch_add(1, Ordering::AcqRel);
    }
}
pub(super) struct DrainLife(Arc<Wire>);
impl Drop for DrainLife {
    fn drop(&mut self) {
        self.0
            .max_drain_reads
            .fetch_max(self.0.drain_reads.load(Ordering::Acquire), Ordering::AcqRel);
    }
}

#[derive(Debug)]
struct Brain(Arc<Wire>);
impl VoiceBrain for Brain {
    fn hear(&self, _: Vec<u8>) -> BoxFuture<'_, Result<String, String>> {
        Box::pin(async { Err("unused synthetic speech recognizer".into()) })
    }
    fn answer(&self, _: Vec<Said>) -> BoxFuture<'_, Result<Answer, String>> {
        Box::pin(async { Err("unused synthetic conversation".into()) })
    }
    fn voice_url(&self, _: &str, _: &str) -> Option<String> {
        None
    }
    fn voice_pcm(&self, text: &str) -> BoxFuture<'_, Result<Pcm, String>> {
        lock(&self.0.tts_texts).push(text.into());
        Box::pin(async {
            self.0.tts.pass().await;
            Ok(Pcm {
                samples: vec![0; self.0.pcm_samples.load(Ordering::Acquire)],
                rate: 16000,
            })
        })
    }
    fn is_goodbye(&self, _: &str) -> bool {
        false
    }
}

pub(super) struct Stream {
    inner: TcpStream,
    wire: Arc<Wire>,
    left: usize,
    kind: u8,
    written: usize,
    entered: bool,
    partial: bool,
    partial_entered: bool,
    flood_left: usize,
}
impl Stream {
    pub fn new(inner: TcpStream, wire: Arc<Wire>) -> Self {
        wire.sockets.fetch_add(1, Ordering::AcqRel);
        Self {
            inner,
            wire,
            left: 0,
            kind: 0,
            written: 0,
            entered: false,
            partial: false,
            partial_entered: false,
            flood_left: 64,
        }
    }
    pub fn drain_span(&self) -> DrainLife {
        self.wire.drain()
    }
    pub fn try_read(&self, bytes: &mut [u8]) -> std::io::Result<usize> {
        if self.wire.flood.load(Ordering::Acquire) {
            let count = self.wire.drain_reads.fetch_add(1, Ordering::AcqRel);
            if count < self.flood_left {
                let n = bytes.len().min(8192);
                bytes[..n].fill(0);
                let size = u16::try_from(n - 4)
                    .map_err(|_| std::io::ErrorKind::InvalidData)?
                    .to_be_bytes();
                bytes[..4].copy_from_slice(&[b'$', 1, size[0], size[1]]);
                return Ok(n);
            }
            return Err(std::io::ErrorKind::WouldBlock.into());
        }
        self.inner.try_read(bytes)
    }
}
impl Drop for Stream {
    fn drop(&mut self) {
        self.wire.sockets.fetch_sub(1, Ordering::AcqRel);
    }
}
impl AsyncRead for Stream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}
impl AsyncWrite for Stream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        if self.left == 0 {
            self.left = data.len();
            self.written = 0;
            self.entered = false;
            self.partial = false;
            self.partial_entered = false;
            self.kind = if data.starts_with(b"SETUP ") {
                1
            } else if data.starts_with(b"PLAY ") {
                2
            } else if data.first() == Some(&b'$') {
                3
            } else {
                0
            };
        }
        if self.written == 0 && usize::from(self.kind) == self.wire.partial_kind && !self.partial {
            self.partial = self.wire.partial_once.swap(false, Ordering::AcqRel);
        }
        if self.partial && self.written > 0 {
            if !self.partial_entered {
                self.partial_entered = true;
                self.wire.partial.entered.add_permits(1);
            }
            if self.wire.partial.pending(cx) {
                return Poll::Pending;
            }
        }
        if self.kind == 1 && self.written == 0 {
            if !self.entered {
                self.entered = true;
                self.wire.setup.entered.add_permits(1);
            }
            if self.wire.setup.pending(cx) {
                return Poll::Pending;
            }
        }
        let size = if self.partial && self.written == 0 {
            data.len().min(8)
        } else {
            data.len()
        };
        match Pin::new(&mut self.inner).poll_write(cx, &data[..size]) {
            Poll::Ready(Ok(n)) => {
                self.left -= n;
                self.written += n;
                if self.kind != 0 {
                    self.wire.business.fetch_add(n, Ordering::AcqRel);
                }
                if self.left == 0 && self.kind == 1 {
                    self.wire.setup_written.fetch_add(1, Ordering::AcqRel);
                }
                Poll::Ready(Ok(n))
            }
            other => other,
        }
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

async fn peer(mut stream: TcpStream, wire: Arc<Wire>, id: usize) -> Checked<()> {
    let mut bytes = Vec::new();
    loop {
        let mut chunk = [0; 2048];
        let n = match stream.read(&mut chunk).await {
            Ok(n) => n,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::BrokenPipe
                ) =>
            {
                return Ok(());
            }
            Err(e) => return Err(e.to_string()),
        };
        if n == 0 {
            return Ok(());
        }
        bytes.extend_from_slice(&chunk[..n]);
        loop {
            if bytes.first() == Some(&b'$') {
                if bytes.len() < 4 {
                    break;
                }
                let size = 4 + usize::from(u16::from_be_bytes([bytes[2], bytes[3]]));
                if bytes.len() < size {
                    break;
                }
                wire.audio.fetch_add(1, Ordering::AcqRel);
                bytes.drain(..size);
                continue;
            }
            let Some(end) = bytes.windows(4).position(|x| x == b"\r\n\r\n") else {
                break;
            };
            let text = String::from_utf8(bytes[..end].to_vec()).map_err(|e| e.to_string())?;
            bytes.drain(..end + 4);
            let method = text.split_whitespace().next().ok_or("empty request")?;
            let seq = text
                .lines()
                .find_map(|l| l.strip_prefix("CSeq: "))
                .ok_or("no CSeq")?;
            let mut body = String::new();
            let mut extra = String::new();
            let status = if method == "PLAY" && wire.reject_play.load(Ordering::Acquire) {
                500
            } else {
                200
            };
            match method {
                "DESCRIBE" => {
                    body="v=0\r\ns=Fixture\r\nm=audio 0 RTP/AVP 0\r\na=control:track1\r\na=rtpmap:0 PCMU/8000\r\na=sendonly\r\nm=audio 0 RTP/AVP 97\r\na=control:track2\r\na=rtpmap:97 MPEG4-GENERIC/16000\r\na=fmtp:97 sizelength=13;indexlength=3;indexdeltalength=3;config=1408\r\na=recvonly\r\n".into();
                }
                "SETUP" => {
                    wire.setup_received.add_permits(1);
                    wire.setup_response.pass().await;
                    extra = format!("Session: fixture-{id}\r\n");
                }
                "PLAY" => {
                    wire.play_received.add_permits(1);
                }
                "TEARDOWN" => lock(&wire.teardown).push(
                    text.lines()
                        .find_map(|l| l.strip_prefix("Session: "))
                        .unwrap_or_default()
                        .into(),
                ),
                _ => return Err(format!("unexpected RTSP method {method}")),
            }
            let response = format!(
                "RTSP/1.0 {status} Fixture\r\nCSeq: {seq}\r\n{extra}Content-Length: {}\r\n\r\n{body}",
                body.len()
            );
            if let Err(e) = stream.write_all(response.as_bytes()).await {
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::BrokenPipe | std::io::ErrorKind::ConnectionReset
                ) {
                    return Ok(());
                }
                return Err(e.to_string());
            }
        }
    }
}

#[derive(Debug)]
struct Synthetic {
    wire: Arc<Wire>,
}
impl Driver for Synthetic {
    fn kind(&self) -> &'static str {
        "reolink"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let result = fixture_run(ctx, Arc::clone(&self.wire)).await;
            if let Err(error) = result {
                lock(&self.wire.registry.bad).push(format!("driver: {error:#}"));
            }
            self.wire.returned.store(true, Ordering::Release);
            // Keep supervision from restarting this deliberately stopped fixture.
            // The real serve future has returned; the supervisor is cancelled by clean.
            std::future::pending::<anyhow::Result<()>>().await
        })
    }
}
pub(super) async fn fixture_run(ctx: &mut DriverCtx, wire: Arc<Wire>) -> anyhow::Result<()> {
    let config = Config {
        host: "127.0.0.1".into(),
        port: 1,
        rtsp_port: wire.station.port(),
        interphone: wire.interphone.clone(),
    };
    let station = rtsp::Station {
        host: config.host.clone(),
        port: config.rtsp_port,
        user: "fixture-user".into(),
        password: "fixture-password".into(),
        wire: Some(Arc::clone(&wire)),
    };
    let session = Arc::new(Session {
        http: PinnedHttps::new("127.0.0.1", 1, Some("00".repeat(32)))?,
        username: "fixture-user".into(),
        password: "fixture-password".into(),
        token: Arc::new(Mutex::new(None)),
        wire: Some(Arc::clone(&wire)),
    });
    let doors = Arc::new(door::Doors::new(station, config.interphone.clone()));
    let channel = Channel {
        number: 0,
        uid: "fixture-camera".into(),
        name: "Fixture".into(),
        online: true,
        events: vec!["md", "visitor"],
        talks: Some(true),
    };
    // A cached definition makes a request valid before the fresh scan completes.
    ctx.upsert_device(channel_device(ctx, "Fixture", &channel));
    serve(ctx, &session, &doors).await
}

struct Call {
    receive: oneshot::Receiver<Result<(), CommandError>>,
    abort: AbortHandle,
    registry: Arc<Registry>,
}
impl Call {
    async fn reply(&mut self) -> Checked<Result<(), CommandError>> {
        timeout(Duration::from_secs(14), &mut self.receive)
            .await
            .map_err(|e| format!("caller watchdog: {e}"))?
            .map_err(|e| format!("caller result: {e}"))
    }
    async fn within(&mut self, d: Duration) -> Checked<Option<Result<(), CommandError>>> {
        match timeout(d, &mut self.receive).await {
            Err(_) => Ok(None),
            Ok(result) => result
                .map(Some)
                .map_err(|e| format!("caller observation: {e}")),
        }
    }
    async fn abandon(self) -> Checked<()> {
        self.abort.abort();
        self.registry.collect_one(self.abort.id()).await
    }
}
struct Fixture {
    hub: Hub,
    wire: Arc<Wire>,
    cancel: Option<Box<dyn FnOnce() + Send>>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.wire.free();
        self.wire.registry.abort_all();
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
    }
}
impl Fixture {
    async fn new(held: Held) -> Checked<Self> {
        Self::configured(held, None).await
    }
    async fn configured(held: Held, interphone: Option<door::Interphone>) -> Checked<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| e.to_string())?;
        let at = listener.local_addr().map_err(|e| e.to_string())?;
        let registry = Arc::new(Registry::default());
        let wire = Wire::new(Arc::clone(&registry), at, held, interphone);
        let remote = Arc::clone(&wire);
        let tasks = Arc::clone(&registry);
        registry.spawn("listener", async move {
            let mut id = 0;
            loop {
                let (stream, _) = listener.accept().await.map_err(|e| e.to_string())?;
                id += 1;
                tasks.spawn("peer", peer(stream, Arc::clone(&remote), id));
            }
        });
        let hub = Hub::new(HubOptions {
            command_timeout: Duration::from_millis(2400),
            ..HubOptions::default()
        })
        .map_err(|e| e.to_string())?;
        hub.set_voice_brain(Arc::new(Brain(Arc::clone(&wire))));
        let cancellation = <_>::default();
        let driver = spawn_driver(
            &hub,
            InstanceId::from("reolink"),
            Arc::new(Synthetic {
                wire: Arc::clone(&wire),
            }),
            Clone::clone(&cancellation),
        );
        registry.unit("supervisor", driver);
        let fixture = Self {
            hub,
            wire,
            cancel: Some(Box::new(move || cancellation.cancel())),
        };
        let ready = if held == Held::Scan {
            seen(&fixture.wire.scan.entered, "initial scan entered").await
        } else {
            wait("fixture ready", || {
                fixture.wire.ready.load(Ordering::Acquire)
            })
            .await
        };
        if let Err(e) = ready {
            let cleanup = fixture.clean().await;
            return Err(format!("{e}; cleanup={cleanup:?}"));
        }
        Ok(fixture)
    }
    fn call(&self) -> Call {
        self.call_text("Fixture phrase")
    }
    fn call_text(&self, text: &str) -> Call {
        let text = text.to_owned();
        let hub = self.hub.clone();
        let (send, receive) = oneshot::channel();
        let task = tokio::spawn(async move {
            let result = hub
                .command(
                    &PointId::from("reolink:fixture-camera/say"),
                    Value::Text(text.into()),
                    Origin::Api,
                    None,
                )
                .await;
            let _ = send.send(result);
            Ok(())
        });
        let abort = task.abort_handle();
        self.wire.registry.own("caller", task);
        Call {
            receive,
            abort,
            registry: Arc::clone(&self.wire.registry),
        }
    }
    async fn clean(mut self) -> Checked<()> {
        self.wire.free();
        if !self.wire.returned.load(Ordering::Acquire) {
            self.wire.stop.notify_one();
        }
        let stopped = wait("serve returned", || {
            self.wire.returned.load(Ordering::Acquire)
        })
        .await;
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
        self.wire.registry.abort_all();
        let collected = self.wire.registry.collect().await;
        let sockets = wait("stream sockets closed", || {
            self.wire.sockets.load(Ordering::Acquire) == 0
        })
        .await;
        if self.wire.deadlines.is_poisoned()
            || self.wire.tts_texts.is_poisoned()
            || self.wire.teardown.is_poisoned()
            || self.wire.tts.waker.is_poisoned()
            || self.wire.setup.waker.is_poisoned()
            || self.wire.partial.waker.is_poisoned()
        {
            return Err("fixture synchronization poison".into());
        }
        stopped?;
        collected?;
        sockets?;
        Ok(())
    }
}
async fn scenario<T>(
    held: Held,
    observe: impl for<'a> FnOnce(&'a Fixture) -> Pin<Box<dyn Future<Output = Checked<T>> + 'a>>,
) -> Checked<T> {
    let f = Fixture::new(held).await?;
    let observed = observe(&f).await;
    let cleanup = f.clean().await;
    match (observed, cleanup) {
        (Ok(v), Ok(())) => Ok(v),
        (Err(e), Ok(())) | (Ok(_), Err(e)) => Err(e),
        (Err(e), Err(c)) => Err(format!("{e}; cleanup: {c}")),
    }
}
fn classified<T>(result: Checked<T>) -> T {
    result.unwrap_or_else(|e| panic!("FIXTURE INVALID, not a functional red or PASS: {e}"))
}

#[tokio::test]
async fn reolink_orders_tts_revoke_before_emission() {
    let (early, reply, bytes, audio) = classified(
        scenario(Held::Tts, |f| {
            Box::pin(async move {
                f.hub
                    .set_write_authority(&DeviceId::from("reolink:fixture-camera"), 1, true)
                    .map_err(|e| e.to_string())?;
                let mut call = f.call();
                seen(&f.wire.tts.entered, "TTS entered").await?;
                let early = call.within(Duration::from_millis(150)).await?;
                f.hub
                    .set_write_authority(&DeviceId::from("reolink:fixture-camera"), 2, false)
                    .map_err(|e| e.to_string())?;
                let early_none = early.is_none();
                f.wire.tts.free();
                let reply = if let Some(reply) = early {
                    reply
                } else {
                    call.reply().await?
                };
                wait("speech task completed", || {
                    f.wire.jobs_done.load(Ordering::Acquire) >= 1
                })
                .await?;
                Ok((
                    early_none,
                    reply,
                    f.wire.business.load(Ordering::Acquire),
                    f.wire.audio.load(Ordering::Acquire),
                ))
            })
        })
        .await,
    );
    assert!(
        early,
        "preparation must retain the caller, not acknowledge a detached speech"
    );
    assert!(reply.is_err());
    assert_eq!(
        (bytes, audio),
        (0, 0),
        "revoked TTS output must not start SETUP/audio"
    );
}
#[tokio::test]
async fn reolink_orders_pending_zero_revoke() {
    let (reply, bytes, audio) = classified(
        scenario(Held::Setup, |f| {
            Box::pin(async move {
                f.hub
                    .set_write_authority(&DeviceId::from("reolink:fixture-camera"), 1, true)
                    .map_err(|e| e.to_string())?;
                let mut call = f.call();
                seen(&f.wire.setup.entered, "last SETUP poll Pending").await?;
                f.hub
                    .set_write_authority(&DeviceId::from("reolink:fixture-camera"), 2, false)
                    .map_err(|e| e.to_string())?;
                f.wire.setup.free();
                let reply = call.reply().await?;
                wait("pending speech collected", || {
                    f.wire.jobs_done.load(Ordering::Acquire) >= 1
                })
                .await?;
                Ok((
                    reply,
                    f.wire.business.load(Ordering::Acquire),
                    f.wire.audio.load(Ordering::Acquire),
                ))
            })
        })
        .await,
    );
    assert!(reply.is_err());
    assert_eq!(
        (bytes, audio),
        (0, 0),
        "a revoked Pending writer remains Zero"
    );
}
#[tokio::test]
async fn reolink_orders_initial_scan_is_reactive() {
    let early = classified(
        scenario(Held::Scan, |f| {
            Box::pin(async move {
                let mut call = f.call();
                let early = call.within(Duration::from_millis(400)).await?;
                f.wire.scan.free();
                if early.is_none() {
                    let _ = call.reply().await?;
                }
                Ok(early)
            })
        })
        .await,
    );
    assert!(
        matches!(early, Some(Err(CommandError::Driver(_)))),
        "cached command must be refused during the fresh scan, before Hub timeout"
    );
}
#[tokio::test]
async fn reolink_orders_poll_is_reactive() {
    let early = classified(
        scenario(Held::Poll, |f| {
            Box::pin(async move {
                seen(&f.wire.poll.entered, "poll held").await?;
                let mut call = f.call();
                let early = call.within(Duration::from_millis(600)).await?;
                f.wire.poll.free();
                if early.is_none() {
                    let _ = call.reply().await?;
                }
                Ok(early)
            })
        })
        .await,
    );
    assert!(
        matches!(early, Some(Ok(()))),
        "a held HTTP poll must not block a ready speaker command"
    );
}
#[tokio::test]
async fn reolink_orders_setup_id_survives_play_refusal() {
    let (reply, ids, audio) = classified(
        scenario(Held::PlayRefused, |f| {
            Box::pin(async move {
                let reply = f.call().reply().await?;
                wait("failed speech completed", || {
                    f.wire.jobs_done.load(Ordering::Acquire) >= 1
                })
                .await?;
                if f.wire.setup_written.load(Ordering::Acquire) == 0
                    || f.wire.play_received.available_permits() == 0
                {
                    return Err("speech PLAY-refusal stimulus was not reached".into());
                }
                Ok((
                    reply,
                    lock(&f.wire.teardown).clone(),
                    f.wire.audio.load(Ordering::Acquire),
                ))
            })
        })
        .await,
    );
    assert!(reply.is_err());
    assert_eq!(audio, 0);
    assert_eq!(
        ids.len(),
        1,
        "the SETUP session must be torn down even if PLAY failed"
    );
    assert!(ids[0].starts_with("fixture-"));
}
#[tokio::test]
async fn reolink_orders_normal_stop_owns_pending_speech() {
    let (done_before_release, bytes) = classified(
        scenario(Held::Tts, |f| {
            Box::pin(async move {
                let mut call = f.call();
                seen(&f.wire.tts.entered, "stop TTS entered").await?;
                f.wire.stop.notify_one();
                seen(&f.wire.stop_seen, "normal stop consumed").await?;
                wait("normal serve returned", || {
                    f.wire.returned.load(Ordering::Acquire)
                })
                .await?;
                let done = f.wire.jobs_done.load(Ordering::Acquire);
                f.wire.tts.free();
                let _ = call.reply().await?;
                Ok((done, f.wire.business.load(Ordering::Acquire)))
            })
        })
        .await,
    );
    assert_eq!(
        done_before_release, 1,
        "normal serve return requires owned speech collected"
    );
    assert_eq!(bytes, 0);
}
#[tokio::test]
async fn reolink_orders_drain_has_a_finite_budget() {
    let (reply, reads) = classified(
        scenario(Held::Flood, |f| {
            Box::pin(async move {
                let reply = f.call().reply().await?;
                wait("drain speech done", || {
                    f.wire.jobs_done.load(Ordering::Acquire) >= 1
                })
                .await?;
                Ok((reply, f.wire.max_drain_reads.load(Ordering::Acquire)))
            })
        })
        .await,
    );
    assert!(reply.is_ok());
    assert!(
        reads > 0 && reads <= 32,
        "drain must yield after its existing inbox budget, observed {reads} ready reads"
    );
}

#[tokio::test]
async fn reolink_orders_tts_caller_left() {
    let (bytes, audio) = classified(
        scenario(Held::Tts, |f| {
            Box::pin(async move {
                let call = f.call();
                seen(&f.wire.tts.entered, "caller leaves during TTS").await?;
                call.abandon().await?;
                f.wire.tts.free();
                wait("abandoned speech ended", || {
                    f.wire.jobs_done.load(Ordering::Acquire) >= 1
                })
                .await?;
                Ok((
                    f.wire.business.load(Ordering::Acquire),
                    f.wire.audio.load(Ordering::Acquire),
                ))
            })
        })
        .await,
    );
    assert_eq!(
        (bytes, audio),
        (0, 0),
        "unhanded speech must not leave after caller cancellation or premature reply"
    );
}
#[tokio::test]
async fn reolink_orders_total_capacity_is_bounded() {
    let overflow = classified(
        scenario(Held::Tts, |f| {
            Box::pin(async move {
                let mut calls = Vec::new();
                for number in 1..=64 {
                    calls.push(f.call());
                    wait("admitted request", || {
                        f.wire.commands.load(Ordering::Acquire) >= number
                    })
                    .await?;
                }
                seen(&f.wire.tts.entered, "capacity TTS held").await?;
                let mut extra = f.call();
                let overflow = extra.within(Duration::from_millis(400)).await?;
                f.wire.stop.notify_one();
                if overflow.is_none() {
                    f.wire.tts.free();
                    let _ = extra.reply().await?;
                }
                drop(calls);
                Ok(overflow)
            })
        })
        .await,
    );
    assert!(
        matches!(overflow,Some(Err(CommandError::Driver(ref error)))if error.contains(&moli_i18n::tr!("pilotes.ordres.trop"))),
        "pending/active/retained work must share the existing total budget"
    );
}

// Additional positive/cleanup witnesses of the successor; not part of the original red snapshot.
#[tokio::test]
async fn reolink_stream_microphone_setup_is_closed_on_play_error() {
    let (failed, ids) = classified(
        scenario(Held::PlayRefused, |f| {
            Box::pin(async move {
                let station = rtsp::Station {
                    host: "127.0.0.1".into(),
                    port: f.wire.station.port(),
                    user: "fixture-user".into(),
                    password: "fixture-password".into(),
                    wire: Some(Arc::clone(&f.wire)),
                };
                let (_stop, stopping) = tokio::sync::watch::channel(false);
                let quiet = Notify::new();
                let result = listen::sentence(
                    &station,
                    0,
                    Duration::from_secs(1),
                    &quiet,
                    crate::orders::Lease::new(stopping, None),
                )
                .await;
                if f.wire.setup_written.load(Ordering::Acquire) == 0
                    || f.wire.play_received.available_permits() == 0
                {
                    return Err("microphone PLAY-refusal stimulus was not reached".into());
                }
                Ok((result.is_err(), lock(&f.wire.teardown).clone()))
            })
        })
        .await,
    );
    assert!(failed);
    assert_eq!(
        ids.len(),
        1,
        "microphone must retain its SETUP session before PLAY"
    );
}
#[tokio::test]
async fn reolink_stream_fifo_keeps_the_station_serial() {
    let (replies, texts) = classified(
        scenario(Held::Tts, |f| {
            Box::pin(async move {
                let mut first = f.call_text("first");
                seen(&f.wire.tts.entered, "FIFO first TTS").await?;
                let mut second = f.call_text("second");
                wait("FIFO second admitted", || {
                    f.wire.commands.load(Ordering::Acquire) >= 2
                })
                .await?;
                f.wire.tts.free();
                let replies = [first.reply().await?, second.reply().await?];
                wait("FIFO speech jobs ended", || {
                    f.wire.jobs_done.load(Ordering::Acquire) >= 2
                })
                .await?;
                Ok((replies, lock(&f.wire.tts_texts).clone()))
            })
        })
        .await,
    );
    assert!(replies.iter().all(Result::is_ok));
    assert_eq!(texts, ["first", "second"]);
}
#[tokio::test]
async fn reolink_stream_full_setup_reply_is_acquired_after_caller_left() {
    let (ids, audio) = classified(
        scenario(Held::None, |f| {
            Box::pin(async move {
                f.wire.setup_response.held.store(true, Ordering::Release);
                let call = f.call();
                seen(&f.wire.setup_received, "SETUP handed before caller left").await?;
                call.abandon().await?;
                // Let the Hub observe cancellation; the released response belongs to the same request.
                wait("caller no longer owns the request", || {
                    f.wire.setup_written.load(Ordering::Acquire) >= 1
                })
                .await?;
                f.wire.setup_response.free();
                wait("handed setup work acquired", || {
                    f.wire.jobs_done.load(Ordering::Acquire) >= 1
                })
                .await?;
                Ok((
                    lock(&f.wire.teardown).clone(),
                    f.wire.audio.load(Ordering::Acquire),
                ))
            })
        })
        .await,
    );
    assert_eq!(audio, 0);
    assert_eq!(
        ids.len(),
        1,
        "retained SETUP reply provides the actual cleanup ID"
    );
}
#[tokio::test]
async fn reolink_stream_reply_does_not_free_retained_capacity() {
    let overflow = classified(
        scenario(Held::None, |f| {
            Box::pin(async move {
                f.wire.pcm_samples.store(32000, Ordering::Release);
                let mut first = f.call();
                let answer = first.reply().await?;
                if answer.is_err() {
                    return Err("live prefix was not handed".into());
                }
                let mut calls = Vec::new();
                for number in 2..=64 {
                    calls.push(f.call());
                    wait("retained-capacity request admitted", || {
                        f.wire.commands.load(Ordering::Acquire) >= number
                    })
                    .await?;
                }
                let mut extra = f.call();
                let overflow = extra.within(Duration::from_millis(400)).await?;
                f.wire.stop.notify_one();
                if overflow.is_none() {
                    let _ = extra.reply().await?;
                }
                drop(calls);
                Ok(overflow)
            })
        })
        .await,
    );
    assert!(
        matches!(overflow,Some(Err(CommandError::Driver(ref error)))if error.contains(&moli_i18n::tr!("pilotes.ordres.trop"))),
        "handed audio still occupies a credit until its owned work ends"
    );
}

#[tokio::test]
async fn reolink_stream_expiry_before_handoff_never_emits_later() {
    let (reply, bytes, audio) = classified(
        scenario(Held::Tts, |f| {
            Box::pin(async move {
                let mut call = f.call();
                seen(&f.wire.tts.entered, "expired TTS entered").await?;
                let deadline = lock(&f.wire.deadlines)
                    .first()
                    .copied()
                    .ok_or("no actual request deadline")?;
                tokio::time::sleep_until(tokio::time::Instant::from_std(
                    deadline + Duration::from_millis(10),
                ))
                .await;
                f.wire.tts.free();
                let reply = call.reply().await?;
                wait("expired speech collected", || {
                    f.wire.jobs_done.load(Ordering::Acquire) >= 1
                })
                .await?;
                Ok((
                    reply,
                    f.wire.business.load(Ordering::Acquire),
                    f.wire.audio.load(Ordering::Acquire),
                ))
            })
        })
        .await,
    );
    assert!(reply.is_err());
    assert_eq!(
        (bytes, audio),
        (0, 0),
        "the original deadline is never renewed after TTS"
    );
}
async fn visit_stop(by_name: bool) -> Checked<(usize, usize, Vec<String>)> {
    let config = door::Interphone {
        greeting: Some("Fixture greeting".into()),
        thanks: Some("Fixture thanks".into()),
        wait_s: 1,
        watch_s: 3,
        reply_s: 1,
        by_name,
    };
    let f = Fixture::configured(if by_name { Held::None } else { Held::Tts }, Some(config)).await?;
    let observed = async {
        wait("initial event baseline applied", || {
            f.wire.polls_applied.load(Ordering::Acquire) >= 1
        })
        .await?;
        if by_name {
            f.wire.person.store(true, Ordering::Release);
            seen(&f.wire.play_received, "watch microphone PLAY").await?;
        } else {
            f.wire.visitor.store(true, Ordering::Release);
            seen(&f.wire.tts.entered, "visit greeting TTS").await?;
        }
        f.wire.stop.notify_one();
        seen(&f.wire.stop_seen, "visit stop consumed").await?;
        wait("visit root returned", || {
            f.wire.returned.load(Ordering::Acquire)
        })
        .await?;
        Ok((
            f.wire.jobs_done.load(Ordering::Acquire),
            f.wire.audio.load(Ordering::Acquire),
            lock(&f.wire.teardown).clone(),
        ))
    }
    .await;
    let clean = f.clean().await;
    match (observed, clean) {
        (Ok(v), Ok(())) => Ok(v),
        (Err(e), Ok(())) | (Ok(_), Err(e)) => Err(e),
        (Err(e), Err(c)) => Err(format!("{e}; cleanup {c}")),
    }
}
#[tokio::test]
async fn reolink_stream_visit_and_watch_are_owned_at_stop() {
    let (rang, watch) =
        classified(async { Ok((visit_stop(false).await?, visit_stop(true).await?)) }.await);
    assert_eq!(
        (rang.0, rang.1),
        (1, 0),
        "pending greeting is collected before normal root return"
    );
    assert_eq!(
        (watch.0, watch.1),
        (1, 0),
        "microphone watch is collected without creating speech"
    );
    assert_eq!(watch.2.len(), 1, "watch's actual SETUP is torn down");
}

async fn partial_stop(held: Held) -> Checked<(Result<(), CommandError>, usize, usize, usize)> {
    scenario(held, |f| {
        Box::pin(async move {
            let mut call = f.call();
            seen(&f.wire.partial.entered, "partial transport bytes written").await?;
            f.wire.stop.notify_one();
            seen(&f.wire.stop_seen, "partial stop consumed").await?;
            let reply = call.reply().await?;
            wait("partial work collected", || {
                f.wire.returned.load(Ordering::Acquire)
            })
            .await?;
            Ok((
                reply,
                f.wire.business.load(Ordering::Acquire),
                f.wire.audio.load(Ordering::Acquire),
                lock(&f.wire.teardown).len(),
            ))
        })
    })
    .await
}
#[tokio::test]
async fn reolink_stream_partial_frame_stops_without_false_zero() {
    let cases = classified(
        async {
            Ok([
                partial_stop(Held::PartialSetup).await?,
                partial_stop(Held::PartialAudio).await?,
            ])
        }
        .await,
    );
    for (reply, bytes, audio, teardown) in cases {
        assert!(
            matches!(reply,Err(CommandError::Driver(ref error))if error.contains(&moli_i18n::tr!("pilotes.tuya.sans_accuse"))),
            "partial is uncertain, never a zero-byte refusal"
        );
        assert!(bytes > 0);
        assert_eq!(audio, 0);
        assert_eq!(
            teardown, 0,
            "an unaligned partial frame closes instead of appending a false cleanup frame"
        );
    }
}
