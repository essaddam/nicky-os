//! Real Hub and private HTTP loopback only; no bot, token file or global wire.
use super::*;
use moli_core::{Event, InstanceId, Origin, PointId, Value};
use moli_runtime::{CommandError, CommandPermit, CommandRequest, Hub, HubOptions, spawn_driver};
use serde_json::json;
use std::collections::VecDeque;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use std::time::Instant;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, oneshot};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{sleep, timeout};

const BUDGET: Duration = Duration::from_secs(5);
const WAIT: Duration = Duration::from_secs(2);

#[derive(Debug)]
struct Gate {
    entered: Semaphore,
    release: Semaphore,
}
impl Gate {
    fn new(permits: usize) -> Self {
        Self {
            entered: Semaphore::new(0),
            release: Semaphore::new(permits),
        }
    }
    async fn pass(&self) {
        self.entered.add_permits(1);
        self.release.acquire().await.unwrap().forget();
    }
    async fn seen(&self) {
        timeout(WAIT, self.entered.acquire())
            .await
            .unwrap()
            .unwrap()
            .forget();
    }
    fn free(&self) {
        self.release.add_permits(256);
    }
}

#[derive(Clone, Debug)]
enum Answer {
    Ok,
    Refused(u16, String),
    InvalidJson,
    Lost,
}
impl Answer {
    fn response(&self) -> Option<(u16, String)> {
        match self {
            Self::Ok => Some((
                200,
                json!({"ok":true,"result":{"message_id":7}}).to_string(),
            )),
            Self::Refused(status, text) => {
                Some((*status, json!({"ok":false,"description":text}).to_string()))
            }
            Self::InvalidJson => Some((200, "not-json".into())),
            Self::Lost => None,
        }
    }
}

#[derive(Debug)]
pub(super) struct Wire {
    pub port: u16,
    token_text: String,
    token_gate: Gate,
    bootstrap: Gate,
    bootstrap_answer: Option<Answer>,
    before: Gate,
    response: Gate,
    after: Gate,
    posts: Mutex<Vec<Json>>,
    answers: Mutex<VecDeque<Answer>>,
    deadlines: Mutex<Vec<Instant>>,
    pub ready: AtomicBool,
    pub returned: AtomicBool,
    pub returned_ok: AtomicBool,
    pub stop: tokio::sync::Notify,
    admitted: Semaphore,
    active: AtomicUsize,
    peak: AtomicUsize,
    discoveries: AtomicUsize,
}
#[derive(Debug)]
pub(super) struct Active(Arc<Wire>);
impl Drop for Active {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::AcqRel);
    }
}
impl Wire {
    pub async fn token(&self) -> String {
        self.token_gate.pass().await;
        self.token_text.clone()
    }
    pub async fn before_call(self: &Arc<Self>, method: &str) -> Option<Active> {
        if method != "sendMessage" {
            return None;
        }
        self.before.pass().await;
        let active = self.active.fetch_add(1, Ordering::AcqRel) + 1;
        self.peak.fetch_max(active, Ordering::AcqRel);
        Some(Active(Arc::clone(self)))
    }
    pub fn admit(&self, command: &CommandRequest) {
        self.deadlines.lock().unwrap().push(command.deadline);
        self.admitted.add_permits(1);
    }
    pub async fn after_call(&self, method: &str) {
        if method == "sendMessage" {
            self.after.pass().await;
        }
    }
    fn posts(&self) -> Vec<Json> {
        self.posts.lock().unwrap().clone()
    }
    fn free(&self) {
        for gate in [
            &self.token_gate,
            &self.bootstrap,
            &self.before,
            &self.response,
            &self.after,
        ] {
            gate.free();
        }
    }
}

struct Synthetic {
    config: Config,
    wire: Arc<Wire>,
}
impl Driver for Synthetic {
    fn kind(&self) -> &'static str {
        "telegram"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            // The same identity was cached before this start; bootstrap must serve it.
            ctx.upsert_device(Device {
                id: ctx.device_id("bot"),
                instance: ctx.instance().clone(),
                native_name: "Fixture bot".into(),
                manufacturer: None,
                model: None,
                description: None,
                native_room: None,
                members: Vec::new(),
                points: vec![PointSpec {
                    key: "notify".into(),
                    label: "Fixture notify".into(),
                    kind: Kind::Text,
                    access: Access {
                        read: false,
                        write: true,
                    },
                    unit: None,
                    semantic: Semantic::Other,
                }],
            });
            run_fixture(&self.config, ctx, Arc::clone(&self.wire)).await
        })
    }
}

async fn request(stream: &mut TcpStream) -> Option<(String, Json)> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        stream.read_exact(&mut byte).await.ok()?;
        head.push(byte[0]);
        assert!(head.len() < 16 * 1024);
    }
    let head = String::from_utf8(head).unwrap();
    let path = head.lines().next()?.split_whitespace().nth(1)?.to_owned();
    let size = head
        .lines()
        .find_map(|line| {
            line.split_once(':')
                .filter(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                .map(|(_, value)| value.trim().parse::<usize>().unwrap())
        })
        .unwrap_or(0);
    assert!(size < 64 * 1024);
    let mut body = vec![0; size];
    stream.read_exact(&mut body).await.ok()?;
    Some((path, serde_json::from_slice(&body).unwrap()))
}

async fn connection(mut stream: TcpStream, wire: Arc<Wire>) {
    let Some((path, body)) = request(&mut stream).await else {
        return;
    };
    let reply = if path.ends_with("/getMe") {
        wire.discoveries.fetch_add(1, Ordering::AcqRel);
        wire.bootstrap.pass().await;
        wire.bootstrap_answer.as_ref().map_or_else(
            || {
                Some((
                    200,
                    json!({"ok":true,"result":{"username":"fixture_bot"}}).to_string(),
                ))
            },
            Answer::response,
        )
    } else {
        assert!(path.ends_with("/sendMessage"));
        wire.posts.lock().unwrap().push(body);
        let answer = wire
            .answers
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(Answer::Ok);
        wire.response.pass().await;
        answer.response()
    };
    if let Some((status, body)) = reply {
        let head = format!(
            "HTTP/1.1 {status} Fixture\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        if stream.write_all(head.as_bytes()).await.is_ok() {
            let _ = stream.write_all(body.as_bytes()).await;
        }
    }
}

struct Options {
    chats: Vec<i64>,
    budget: Duration,
    before: usize,
    responses: usize,
    bootstrap: usize,
    bootstrap_answer: Option<Answer>,
    after: usize,
    invalid_token: bool,
    answers: Vec<Answer>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            chats: vec![11],
            budget: BUDGET,
            before: 256,
            responses: 256,
            bootstrap: 256,
            bootstrap_answer: None,
            after: 256,
            invalid_token: false,
            answers: Vec::new(),
        }
    }
}

struct Call(JoinHandle<Result<(), CommandError>>);
impl Drop for Call {
    fn drop(&mut self) {
        self.0.abort();
    }
}
impl Call {
    async fn reply(&mut self) -> Result<(), CommandError> {
        timeout(BUDGET + WAIT, &mut self.0).await.unwrap().unwrap()
    }
    async fn within(&mut self, limit: Duration) -> Option<Result<(), CommandError>> {
        timeout(limit, &mut self.0).await.ok().map(Result::unwrap)
    }
    async fn abandon(mut self) {
        self.0.abort();
        let _ = (&mut self.0).await;
    }
}

struct Fixture {
    hub: Hub,
    wire: Arc<Wire>,
    config: Config,
    driver: JoinHandle<()>,
    server: Option<JoinHandle<()>>,
    stop_server: Option<oneshot::Sender<()>>,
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
    async fn new(options: Options) -> Self {
        let expects_ready =
            options.bootstrap > 0 && !options.invalid_token && options.bootstrap_answer.is_none();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let wire = Arc::new(Wire {
            port: listener.local_addr().unwrap().port(),
            token_text: if options.invalid_token {
                "fixture-invalid".into()
            } else {
                format!("42:{}", "fixture_token_".repeat(3))
            },
            token_gate: Gate::new(256),
            bootstrap: Gate::new(options.bootstrap),
            bootstrap_answer: options.bootstrap_answer,
            before: Gate::new(options.before),
            response: Gate::new(options.responses),
            after: Gate::new(options.after),
            posts: Mutex::new(Vec::new()),
            answers: Mutex::new(options.answers.into()),
            deadlines: Mutex::new(Vec::new()),
            ready: AtomicBool::new(false),
            returned: AtomicBool::new(false),
            returned_ok: AtomicBool::new(false),
            stop: tokio::sync::Notify::new(),
            admitted: Semaphore::new(0),
            active: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
            discoveries: AtomicUsize::new(0),
        });
        let (stop_server, mut stopped) = oneshot::channel();
        let remote = Arc::clone(&wire);
        let server = tokio::spawn(async move {
            let mut children = JoinSet::new();
            loop {
                tokio::select! {
                    _ = &mut stopped => break,
                    accepted = listener.accept() => {
                        let (stream, _) = accepted.unwrap();
                        children.spawn(connection(stream, Arc::clone(&remote)));
                    }
                    done = children.join_next(), if !children.is_empty() => { done.unwrap().unwrap(); }
                }
            }
            children.abort_all();
            while children.join_next().await.is_some() {}
        });
        let hub = Hub::new(HubOptions {
            command_timeout: options.budget,
            ..HubOptions::default()
        })
        .unwrap();
        let config = Config {
            token_file: PathBuf::from("/fixture/never-opened"),
            chats: options.chats,
        };
        let (driver, cancel) = Self::spawn(&hub, &config, &wire);
        let f = Self {
            hub,
            wire,
            config,
            driver,
            server: Some(server),
            stop_server: Some(stop_server),
            cancel: Some(cancel),
        };
        f.wire.token_gate.seen().await;
        if expects_ready {
            wait(|| f.wire.ready.load(Ordering::Acquire)).await;
        } else if !options.invalid_token {
            f.wire.bootstrap.seen().await;
        }
        f
    }
    fn spawn(
        hub: &Hub,
        config: &Config,
        wire: &Arc<Wire>,
    ) -> (JoinHandle<()>, Box<dyn FnOnce() + Send>) {
        let cancellation = <_>::default();
        let driver = spawn_driver(
            hub,
            InstanceId::from("telegram"),
            Arc::new(Synthetic {
                config: config.clone(),
                wire: Arc::clone(wire),
            }),
            Clone::clone(&cancellation),
        );
        (driver, Box::new(move || cancellation.cancel()))
    }
    fn call(&self, text: &str) -> Call {
        self.guarded(text, Arc::new(AtomicBool::new(true)))
    }
    fn guarded(&self, text: &str, live: Arc<AtomicBool>) -> Call {
        let hub = self.hub.clone();
        let text = Value::from(text);
        Call(tokio::spawn(async move {
            hub.command_with_permit(
                &PointId::from("telegram:bot/notify"),
                text,
                Origin::Ui,
                None,
                None,
                CommandPermit::new(move |_| live.load(Ordering::Acquire)),
            )
            .await
        }))
    }
    async fn restart(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
        timeout(WAIT, &mut self.driver).await.unwrap().unwrap();
        self.wire.ready.store(false, Ordering::Release);
        self.wire.returned.store(false, Ordering::Release);
        self.wire.returned_ok.store(false, Ordering::Release);
        let (driver, cancel) = Self::spawn(&self.hub, &self.config, &self.wire);
        self.driver = driver;
        self.cancel = Some(cancel);
        wait(|| self.wire.ready.load(Ordering::Acquire)).await;
    }
    async fn clean(mut self) {
        self.wire.free();
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
        if timeout(WAIT, &mut self.driver).await.is_err() {
            self.driver.abort();
            let _ = (&mut self.driver).await;
        }
        if let Some(stop) = self.stop_server.take() {
            let _ = stop.send(());
        }
        if let Some(server) = self.server.take() {
            timeout(WAIT, server).await.unwrap().unwrap();
        }
    }
}

async fn wait(condition: impl Fn() -> bool) {
    timeout(WAIT, async {
        while !condition() {
            sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
}
async fn admitted(wire: &Wire, limit: Duration) -> bool {
    if let Ok(Ok(permit)) = timeout(limit, wire.admitted.acquire()).await {
        permit.forget();
        true
    } else {
        false
    }
}
async fn notice(events: &mut tokio::sync::broadcast::Receiver<Event>) -> Option<String> {
    timeout(WAIT, async {
        loop {
            if let Event::Notice { notice } = events.recv().await.ok()? {
                return Some(notice.message);
            }
        }
    })
    .await
    .ok()
    .flatten()
}

#[tokio::test]
async fn telegram_orders_authorized_witness() {
    let f = Fixture::new(Options {
        chats: vec![11, 11],
        ..Options::default()
    })
    .await;
    let length = MAX_TEXT.min(moli_core::MAX_TEXT).saturating_sub(8);
    let text = format!("  {}  ", "é".repeat(length));
    let mut call = f.call(&text);
    let result = call.reply().await;
    let posts = f.wire.posts();
    let peak = f.wire.peak.load(Ordering::Acquire);
    let discoveries = f.wire.discoveries.load(Ordering::Acquire);
    f.clean().await;
    assert!(result.is_ok());
    assert_eq!(discoveries, 1);
    assert_eq!(
        posts.len(),
        2,
        "configured duplicate recipients are preserved"
    );
    for post in posts {
        assert_eq!(post["chat_id"], 11);
        assert_eq!(post["disable_web_page_preview"], true);
        let sent = post["text"].as_str().unwrap();
        assert_eq!(sent.chars().count(), length);
        assert_eq!(sent, "é".repeat(length));
    }
    assert_eq!(peak, 1);
    // Hub's text bound is smaller than Telegram's; exercise that cut locally.
    let cut = message(&"é".repeat(MAX_TEXT + 2)).unwrap();
    assert_eq!(cut, format!("{}…", "é".repeat(MAX_TEXT)));
}

#[tokio::test]
async fn telegram_orders_abandon_before_first() {
    let f = Fixture::new(Options {
        before: 0,
        ..Options::default()
    })
    .await;
    let call = f.call("old");
    f.wire.before.seen().await;
    call.abandon().await;
    f.wire.before.free();
    let mut witness = f.call("new");
    let result = witness.reply().await;
    let posts = f.wire.posts();
    f.clean().await;
    assert!(result.is_ok(), "live witness must use the same endpoint");
    assert_eq!(posts.len(), 1, "abandoned preparation emitted a POST");
    assert_eq!(posts[0]["text"], "new");
}

async fn revoked_at(before: usize, authority: bool) -> (Result<(), CommandError>, Vec<Json>) {
    let f = Fixture::new(Options {
        chats: vec![11, 22],
        before,
        ..Options::default()
    })
    .await;
    let device = moli_core::DeviceId::from("telegram:bot");
    if authority {
        f.hub.set_write_authority(&device, 1, true).unwrap();
    }
    let live = Arc::new(AtomicBool::new(true));
    let mut call = f.guarded("revoked", Arc::clone(&live));
    for _ in 0..=before {
        f.wire.before.seen().await;
    }
    if authority {
        f.hub.set_write_authority(&device, 2, false).unwrap();
    } else {
        live.store(false, Ordering::Release);
    }
    f.wire.before.free();
    let result = call.reply().await;
    let posts = f.wire.posts();
    f.clean().await;
    (result, posts)
}

#[tokio::test]
async fn telegram_orders_revoke_before_each_destination() {
    let mut observed = Vec::new();
    for authority in [false, true] {
        observed.push((
            revoked_at(0, authority).await,
            revoked_at(1, authority).await,
        ));
    }
    for (first, second) in observed {
        assert!(first.0.is_err());
        assert!(
            first.1.is_empty(),
            "revocation before first handoff must emit nothing"
        );
        assert!(second.0.is_err());
        assert_eq!(
            second.1.len(),
            1,
            "second destination was no longer authorized"
        );
        assert_eq!(second.1[0]["chat_id"], 11);
        assert!(
            second.0.unwrap_err().to_string().contains("1/2"),
            "accepted prefix must survive revocation"
        );
    }
}

async fn expired_during_preparation() -> (bool, Vec<Json>) {
    let f = Fixture::new(Options {
        before: 0,
        budget: Duration::from_millis(1800),
        ..Options::default()
    })
    .await;
    let mut old = f.call("expired");
    f.wire.before.seen().await;
    let expired = old.reply().await.is_err();
    f.wire.before.free();
    let mut witness = f.call("witness");
    let witness_ok = witness.reply().await.is_ok();
    let posts = f.wire.posts();
    f.clean().await;
    (expired && witness_ok, posts)
}

#[tokio::test]
async fn telegram_orders_expire_while_waiting() {
    let preparation = expired_during_preparation().await;
    let f = Fixture::new(Options {
        chats: vec![11, 22],
        responses: 0,
        budget: Duration::from_millis(1800),
        ..Options::default()
    })
    .await;
    let mut first = f.call("first");
    f.wire.response.seen().await;
    let mut queued = f.call("expired-in-queue");
    let first_result = first.reply().await;
    let queued_result = queued.reply().await;
    f.wire.free();
    // A new witness flushes the sequential legacy path before inspecting traffic.
    let mut witness = f.call("witness");
    let witness_ok = witness.reply().await.is_ok();
    let posts = f.wire.posts();
    f.clean().await;
    assert!(preparation.0);
    assert_eq!(
        preparation.1.len(),
        1,
        "expired preparation was sent after release"
    );
    assert_eq!(preparation.1[0]["text"], "witness");
    assert!(first_result.is_err() && queued_result.is_err() && witness_ok);
    assert_eq!(
        posts.iter().filter(|p| p["text"] == "first").count(),
        1,
        "no second destination after expiry"
    );
    assert!(!posts.iter().any(|p| p["text"] == "expired-in-queue"));
}

#[tokio::test]
async fn telegram_orders_slow_post_keeps_receiving() {
    let f = Fixture::new(Options {
        responses: 0,
        ..Options::default()
    })
    .await;
    let mut first = f.call("first");
    f.wire.response.seen().await;
    let first_admitted = admitted(&f.wire, WAIT).await;
    let mut second = f.call("second");
    let second_admitted = admitted(&f.wire, Duration::from_secs(1)).await;
    f.wire.free();
    let first_ok = first.reply().await.is_ok();
    let second_ok = second.reply().await.is_ok();
    f.clean().await;
    assert!(first_admitted && first_ok && second_ok);
    assert!(
        second_admitted,
        "held response blocked next_command reception"
    );
}

#[tokio::test]
async fn telegram_orders_fifo_capacity_four() {
    let f = Fixture::new(Options {
        responses: 0,
        budget: Duration::from_secs(12),
        ..Options::default()
    })
    .await;
    let mut calls = vec![f.call("one")];
    f.wire.response.seen().await;
    let mut all_admitted = admitted(&f.wire, WAIT).await;
    for text in ["two", "three", "four"] {
        calls.push(f.call(text));
        all_admitted &= admitted(&f.wire, Duration::from_millis(250)).await;
    }
    let mut fifth = f.call("five");
    let refused = fifth.within(Duration::from_millis(500)).await;
    let rejected_immediately = matches!(&refused, Some(Err(_)));
    f.wire.free();
    let mut accepted = true;
    for call in &mut calls {
        accepted &= call.reply().await.is_ok();
    }
    if refused.is_none() {
        let _ = fifth.reply().await;
    }
    let posts = f.wire.posts();
    let peak = f.wire.peak.load(Ordering::Acquire);
    f.clean().await;
    assert!(
        all_admitted && accepted,
        "four complete commands must be owned while the response waits"
    );
    assert!(
        rejected_immediately,
        "fifth command must not consume an unbounded Hub wait"
    );
    assert_eq!(peak, 1);
    let texts: Vec<_> = posts.iter().map(|p| p["text"].as_str().unwrap()).collect();
    assert_eq!(texts, ["one", "two", "three", "four"]);
}

async fn partial_failure(answer: Answer) -> (Result<(), CommandError>, Vec<Json>) {
    let f = Fixture::new(Options {
        chats: vec![11, 22, 33],
        answers: vec![Answer::Ok, answer],
        ..Options::default()
    })
    .await;
    let mut call = f.call("partial");
    let result = call.reply().await;
    let posts = f.wire.posts();
    f.clean().await;
    (result, posts)
}

async fn late_failure() -> (Option<String>, Vec<Json>) {
    let f = Fixture::new(Options {
        chats: vec![11, 22, 33],
        responses: 1,
        answers: vec![Answer::Ok, Answer::Refused(403, "chat not found".into())],
        ..Options::default()
    })
    .await;
    let mut events = f.hub.subscribe();
    let call = f.call("late-refusal");
    f.wire.response.seen().await;
    f.wire.response.seen().await;
    call.abandon().await;
    f.wire.response.free();
    let late = notice(&mut events).await;
    let posts = f.wire.posts();
    f.clean().await;
    (late, posts)
}

async fn success_after_caller_left() -> bool {
    let f = Fixture::new(Options {
        responses: 0,
        ..Options::default()
    })
    .await;
    let call = f.call("late-success");
    f.wire.response.seen().await;
    call.abandon().await;
    f.wire.response.free();
    let recorded = timeout(WAIT, async {
        loop {
            if f.hub.journal(32).iter().any(|entry| {
                entry.outcome == moli_core::Outcome::Ok && matches!(&entry.action,
                    moli_core::Action::Command { value: Value::Text(text), .. } if text.as_ref() == "late-success")
            }) { break; }
            sleep(Duration::from_millis(2)).await;
        }
    }).await.is_ok();
    f.clean().await;
    recorded
}

#[tokio::test]
async fn telegram_orders_partial_and_late_failure() {
    let mut failures = Vec::new();
    for answer in [
        Answer::Refused(403, "chat not found".into()),
        Answer::InvalidJson,
        Answer::Lost,
    ] {
        failures.push(partial_failure(answer).await);
    }
    let late = late_failure().await;
    let late_success = success_after_caller_left().await;
    for (result, posts) in failures {
        assert_eq!(
            posts.len(),
            2,
            "third recipient must not follow a failed attempt"
        );
        assert!(result.is_err());
        assert!(
            result.unwrap_err().to_string().contains("1/3"),
            "accepted prefix missing from partial result"
        );
    }
    assert_eq!(late.1.len(), 2);
    let text = late.0.expect("late refusal must become a notice");
    assert!(text.contains("1/3"));
    assert!(text.contains("/start"));
    assert!(!text.contains("late-refusal"));
    assert!(
        late_success,
        "an accepted response must stay acquired and journaled after caller departure"
    );
}

async fn retained_result_capacity() -> (bool, bool, usize) {
    let f = Fixture::new(Options {
        after: 0,
        budget: Duration::from_millis(2400),
        ..Options::default()
    })
    .await;
    let mut first = f.call("retained");
    f.wire.after.seen().await;
    let result = first.reply().await;
    let still_owned = f.wire.active.load(Ordering::Acquire) == 1;
    let mut queued: Vec<_> = ["two", "three", "four"].map(|text| f.call(text)).into();
    let mut fifth = f.call("five");
    let refused = fifth.within(Duration::from_millis(200)).await;
    let bounded = matches!(&refused, Some(Err(_)));
    f.wire.free();
    for call in &mut queued {
        let _ = call.reply().await;
    }
    if refused.is_none() {
        let _ = fifth.reply().await;
    }
    let count = f.wire.posts().len();
    f.clean().await;
    (result.is_err() && still_owned, bounded, count)
}

#[tokio::test]
async fn telegram_orders_deadline_races_with_result() {
    let retained = retained_result_capacity().await;
    let f = Fixture::new(Options {
        chats: vec![11, 22],
        after: 0,
        budget: Duration::from_millis(2400),
        ..Options::default()
    })
    .await;
    let mut call = f.call("deadline-edge");
    f.wire.after.seen().await;
    let deadline = f.wire.deadlines.lock().unwrap()[0];
    let reply_by = deadline
        .checked_sub(moli_runtime::orders::REPLY_MARGIN)
        .unwrap();
    // Real std::Instant deadline: release the completed response at the same edge.
    tokio::time::sleep_until(tokio::time::Instant::from_std(reply_by)).await;
    f.wire.after.free();
    let result = call.reply().await;
    let posts = f.wire.posts();
    f.clean().await;
    assert!(
        retained.0,
        "answered command must keep its uncollected result owned"
    );
    assert!(
        retained.1,
        "retained result still occupies one of the four places"
    );
    assert_eq!(
        retained.2, 4,
        "fifth command must not leave after result collection"
    );
    assert!(result.is_err());
    assert!(
        !result
            .unwrap_err()
            .to_string()
            .contains(&moli_i18n::tr!("pilotes.ordres.sans_reponse"))
    );
    assert_eq!(
        posts.len(),
        1,
        "deadline must not renew for second recipient"
    );
}

#[tokio::test]
async fn telegram_orders_lost_answer_is_not_replayed() {
    let mut observed = Vec::new();
    for answer in [Answer::Lost, Answer::Refused(429, "retry later".into())] {
        let mut f = Fixture::new(Options {
            answers: vec![answer],
            ..Options::default()
        })
        .await;
        let mut first = f.call("old");
        let failed = first.reply().await.is_err();
        let old_count = f.wire.posts().len();
        f.restart().await;
        let mut next = f.call("new");
        let new_ok = next.reply().await.is_ok();
        let posts = f.wire.posts();
        let discoveries = f.wire.discoveries.load(Ordering::Acquire);
        f.clean().await;
        observed.push((failed, old_count, new_ok, posts, discoveries));
    }
    for (failed, old_count, new_ok, posts, discoveries) in observed {
        assert!(failed && new_ok);
        assert_eq!(old_count, 1, "no implicit retry after loss or 429");
        assert_eq!(discoveries, 2, "new owner bootstraps independently");
        assert_eq!(posts.len(), 2);
        assert_eq!(posts[0]["text"], "old");
        assert_eq!(posts[1]["text"], "new");
    }
}

async fn bootstrap_refusal(invalid_token: bool, status: Option<u16>) -> (bool, usize, usize) {
    let f = Fixture::new(Options {
        bootstrap: if status.is_some() { 256 } else { 0 },
        invalid_token,
        bootstrap_answer: status.map(|s| Answer::Refused(s, "fixture token refused".into())),
        budget: Duration::from_millis(1800),
        ..Options::default()
    })
    .await;
    let mut command = f.call("cached-during-bootstrap");
    let result = command.reply().await;
    let driver_refused = matches!(result, Err(CommandError::Driver(_)));
    let count = f.wire.posts().len();
    let discoveries = f.wire.discoveries.load(Ordering::Acquire);
    f.clean().await;
    (driver_refused, count, discoveries)
}

async fn normal_shutdown(response_already_sent: bool) -> (bool, usize, bool) {
    let f = Fixture::new(Options {
        before: if response_already_sent { 256 } else { 0 },
        responses: 0,
        ..Options::default()
    })
    .await;
    let mut command = f.call("stopping");
    if response_already_sent {
        f.wire.response.seen().await;
    } else {
        f.wire.before.seen().await;
    }
    let mut queued = f.call("queued-at-stop");
    tokio::task::yield_now().await;
    f.wire.stop.notify_one();
    if response_already_sent {
        f.wire.response.free();
    }
    let returned_without_forcing = timeout(Duration::from_millis(700), async {
        while !f.wire.returned.load(Ordering::Acquire) {
            sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .is_ok()
        && f.wire.returned_ok.load(Ordering::Acquire);
    f.wire.free();
    let _ = command.reply().await;
    let queued_refused = queued.reply().await.is_err();
    let count = f.wire.posts().len();
    f.clean().await;
    (returned_without_forcing, count, queued_refused)
}

#[tokio::test]
async fn telegram_orders_initialization_and_shutdown() {
    let slow_bootstrap = bootstrap_refusal(false, None).await;
    let invalid_token = bootstrap_refusal(true, None).await;
    let refused_401 = bootstrap_refusal(false, Some(401)).await;
    let refused_404 = bootstrap_refusal(false, Some(404)).await;
    let before = normal_shutdown(false).await;
    let after = normal_shutdown(true).await;
    assert!(
        slow_bootstrap.0 && invalid_token.0,
        "cached commands must be refused before Hub timeout during bootstrap/waiting"
    );
    assert_eq!(slow_bootstrap.1 + invalid_token.1, 0);
    for refused in [refused_401, refused_404] {
        assert!(
            refused.0,
            "explicit token refusal keeps receiving cached commands"
        );
        assert_eq!(refused.1, 0);
        assert_eq!(refused.2, 1, "refused getMe must not be retried");
    }
    assert!(
        before.0,
        "normal stop must interrupt a preparation without waiting for its gate"
    );
    assert_eq!(before.1, 0);
    assert!(after.0, "normal stop must collect a returned response");
    assert_eq!(after.1, 1);
    assert!(
        before.2 && after.2,
        "queued command must be refused at shutdown"
    );
}

#[tokio::test]
async fn telegram_orders_diagnostics_do_not_echo_inputs() {
    let token = format!("42:{}", "fixture_token_".repeat(3));
    let text = "fixture-message-sentinel";
    let why = format!("chat not found: /bot{token}/sendMessage chat_id=112233 {text}");
    let f = Fixture::new(Options {
        chats: vec![112_233],
        answers: vec![Answer::Refused(403, why)],
        ..Options::default()
    })
    .await;
    let mut call = f.call(text);
    let result = call.reply().await;
    let posts = f.wire.posts();
    f.clean().await;
    let error = result.unwrap_err().to_string();
    assert!(error.contains("/start"));
    for sentinel in [token.as_str(), "/bot", "112233", text] {
        assert!(
            !error.contains(sentinel),
            "unsafe downstream echo reached the result"
        );
    }
    assert_eq!(
        posts[0]["text"], text,
        "diagnostics must not change execution text"
    );
}

struct TimeoutObservation {
    reply: Result<(), CommandError>,
    late: Option<String>,
    posts: Vec<Json>,
    deadline: Instant,
    finished: Instant,
}

async fn held_second_destination(after_handoff: bool) -> TimeoutObservation {
    let f = Fixture::new(Options {
        chats: vec![11, 22, 33],
        before: if after_handoff { 256 } else { 1 },
        responses: if after_handoff { 1 } else { 256 },
        budget: Duration::from_millis(2400),
        ..Options::default()
    })
    .await;
    let mut events = f.hub.subscribe();
    let mut command = f.call("timeout-second-fixture");
    let gate = if after_handoff {
        &f.wire.response
    } else {
        &f.wire.before
    };
    // A completed successfully. B is held either before its final callback,
    // or after the server received its request. Neither gate is released yet.
    gate.seen().await;
    gate.seen().await;
    let deadline = f.wire.deadlines.lock().unwrap()[0];
    let reply = command.reply().await;
    let late = notice(&mut events).await;
    let finished = Instant::now();
    let posts = f.wire.posts();
    f.clean().await;
    TimeoutObservation {
        reply,
        late,
        posts,
        deadline,
        finished,
    }
}

fn assert_second_timeout(observed: TimeoutObservation, after_handoff: bool) {
    let chats: Vec<_> = observed
        .posts
        .iter()
        .map(|post| post["chat_id"].as_i64().unwrap())
        .collect();
    assert_eq!(
        chats,
        if after_handoff {
            vec![11, 22]
        } else {
            vec![11]
        },
        "A accepted, B only when handed off, C never sent"
    );
    assert!(
        observed.finished <= observed.deadline + WAIT,
        "recipient deadline must not renew"
    );
    let reply = observed.reply.unwrap_err().to_string();
    let late = observed
        .late
        .expect("outer timeout must retain its late outcome");
    for text in [&reply, &late] {
        assert!(
            text.contains("1/3"),
            "accepted prefix A must survive in reply and notice: {text}"
        );
        let expected = moli_i18n::tr!(if after_handoff {
            "pilotes.telegram.non_confirme"
        } else {
            "pilotes.telegram.non_envoye"
        });
        assert!(
            text.contains(&expected),
            "current attempt stage lost: {text}"
        );
        let forbidden = moli_i18n::tr!(if after_handoff {
            "pilotes.telegram.non_envoye"
        } else {
            "pilotes.telegram.non_confirme"
        });
        assert!(
            !text.contains(&forbidden),
            "current attempt stage contradicted: {text}"
        );
    }
}

#[tokio::test]
async fn telegram_orders_timeout_r1_before_second_handoff() {
    let observed = held_second_destination(false).await;
    assert_second_timeout(observed, false);
}

#[tokio::test]
async fn telegram_orders_timeout_r1_after_second_handoff() {
    let observed = held_second_destination(true).await;
    assert_second_timeout(observed, true);
}
