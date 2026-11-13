//! Real Hub and local synthetic HTTP printer; no device or supplier access.
use super::*;
use moli_core::{InstanceId, Origin, PointId};
use moli_runtime::{CommandError, CommandPermit, Hub, HubOptions, spawn_driver};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    sync::Semaphore,
    task::{JoinHandle, JoinSet},
    time::{sleep, timeout},
};

struct Wire {
    posts: Mutex<Vec<u16>>,
    cancelled_jobs: Mutex<Vec<i32>>,
    reads: AtomicUsize,
    prints: AtomicUsize,
    print_gate: Semaphore,
    read_gate: Semaphore,
    post_gate: Semaphore,
    fail: AtomicBool,
    disconnect: AtomicBool,
    paper_out: AtomicBool,
}

async fn connection(mut stream: TcpStream, wire: Arc<Wire>) {
    let mut headers = Vec::new();
    while !headers.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        if stream.read_exact(&mut byte).await.is_err() || headers.len() > 16_384 {
            return;
        }
        headers.push(byte[0]);
    }
    let header = String::from_utf8(headers).unwrap();
    let size: usize = header
        .lines()
        .find_map(|line| {
            line.split_once(':')
                .filter(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                .map(|(_, v)| v.trim().parse().unwrap())
        })
        .unwrap();
    assert!(size < 1024 * 1024);
    let mut body = vec![0; size];
    if stream.read_exact(&mut body).await.is_err() {
        return;
    }
    let op = u16::from_be_bytes([body[2], body[3]]);
    let command = op == proto::IDENTIFY_PRINTER || op == proto::CANCEL_JOB;
    if command {
        wire.posts.lock().unwrap().push(op);
        if op == proto::CANCEL_JOB {
            let request = proto::parse(&body).unwrap();
            wire.cancelled_jobs
                .lock()
                .unwrap()
                .push(request.int("job-id").unwrap());
        }
        wire.post_gate.acquire().await.unwrap().forget();
    } else if op == proto::PRINT_JOB {
        wire.prints.fetch_add(1, Ordering::SeqCst);
        wire.print_gate.acquire().await.unwrap().forget();
    } else if op == proto::GET_PRINTER_ATTRIBUTES {
        wire.reads.fetch_add(1, Ordering::SeqCst);
        wire.read_gate.acquire().await.unwrap().forget();
    }
    if command && wire.disconnect.load(Ordering::SeqCst) {
        return;
    }
    let status = if command && wire.fail.load(Ordering::SeqCst) {
        0x0400
    } else {
        0
    };
    let id = u32::from_be_bytes(body[4..8].try_into().unwrap());
    let mut response = proto::Request::new(status, id, "ipp://fixture/ipp/print");
    if op == proto::GET_PRINTER_ATTRIBUTES {
        response = response
            .integer(
                "printer-state",
                if wire.paper_out.load(Ordering::SeqCst) {
                    5
                } else {
                    3
                },
            )
            .mime("document-format-supported", "image/jpeg");
    }
    if op == proto::PRINT_JOB {
        response = response.integer("job-id", 7);
    }
    if op == proto::GET_JOB_ATTRIBUTES {
        response = response.integer("job-state", 5);
    }
    let bytes = response.encode(&[]);
    let reply = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    if stream.write_all(reply.as_bytes()).await.is_ok() {
        let _ = stream.write_all(&bytes).await;
    }
}

struct Fixture {
    hub: Hub,
    wire: Arc<Wire>,
    server: JoinHandle<()>,
    driver: JoinHandle<()>,
    cancel: Option<Box<dyn FnOnce() + Send>>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.driver.abort();
        self.server.abort();
    }
}

impl Fixture {
    async fn start(block_read: bool, block_post: bool, limit: Duration) -> Self {
        Self::start_with_pause(block_read, block_post, limit, None).await
    }

    async fn start_with_pause(
        block_read: bool,
        block_post: bool,
        limit: Duration,
        pause: Option<Arc<NewsPause>>,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let wire = Arc::new(Wire {
            posts: Mutex::new(Vec::new()),
            cancelled_jobs: Mutex::new(Vec::new()),
            reads: AtomicUsize::new(0),
            prints: AtomicUsize::new(0),
            print_gate: Semaphore::new(0),
            read_gate: Semaphore::new(if block_read { 0 } else { 64 }),
            post_gate: Semaphore::new(if block_post { 0 } else { 64 }),
            fail: AtomicBool::new(false),
            disconnect: AtomicBool::new(false),
            paper_out: AtomicBool::new(false),
        });
        let server_wire = Arc::clone(&wire);
        let server = tokio::spawn(async move {
            let mut connections = JoinSet::new();
            loop {
                tokio::select! {
                    accepted = listener.accept() => {
                        let (stream, _) = accepted.unwrap();
                        connections.spawn(connection(stream, Arc::clone(&server_wire)));
                    }
                    _ = connections.join_next(), if !connections.is_empty() => {}
                }
            }
        });
        let hub = Hub::new(HubOptions {
            command_timeout: limit,
            ..HubOptions::default()
        })
        .unwrap();
        let cancel = <_>::default();
        let config = Config {
            host: "127.0.0.1".into(),
            port,
            path: "/ipp/print".into(),
        };
        let printer: Arc<dyn Driver> = match pause {
            Some(pause) => Arc::new(PausedIpp { config, pause }),
            None => Arc::new(Ipp::new(config)),
        };
        let driver = spawn_driver(
            &hub,
            InstanceId::from("printer"),
            printer,
            Clone::clone(&cancel),
        );
        let fixture = Self {
            hub,
            wire,
            server,
            driver,
            cancel: Some(Box::new(move || cancel.cancel())),
        };
        fixture
            .wait_for(|| fixture.wire.reads.load(Ordering::SeqCst) > 0)
            .await;
        fixture
    }

    async fn wait_for(&self, condition: impl Fn() -> bool) {
        timeout(Duration::from_secs(2), async {
            while !condition() {
                sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("fixture did not reach the requested boundary");
    }

    fn command(&self, on: bool) -> JoinHandle<Result<(), CommandError>> {
        let hub = self.hub.clone();
        tokio::spawn(async move {
            hub.command(
                &PointId::from("printer:127.0.0.1/identify"),
                Value::Bool(on),
                Origin::Ui,
                None,
            )
            .await
        })
    }

    async fn stop(mut self) {
        self.cancel.take().unwrap()();
        timeout(Duration::from_millis(500), &mut self.driver)
            .await
            .expect("driver shutdown waited for network")
            .unwrap();
        self.server.abort();
        let _ = (&mut self.server).await;
    }
}

/// Hold Taken in the real run loop's bounded news queue after worker parsed it.
pub(super) struct NewsPause {
    pub queued: AtomicBool,
    pub released: AtomicBool,
    pub resumed: AtomicBool,
    pub release: Semaphore,
}

impl NewsPause {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            queued: AtomicBool::new(false),
            released: AtomicBool::new(false),
            resumed: AtomicBool::new(false),
            release: Semaphore::new(0),
        })
    }

    fn resume(&self) {
        self.released.store(true, Ordering::SeqCst);
        self.release.add_permits(1);
    }
}

struct PausedIpp {
    config: Config,
    pause: Arc<NewsPause>,
}

impl Driver for PausedIpp {
    fn kind(&self) -> &'static str {
        "ipp"
    }

    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(orders::run_inner(
            &self.config,
            ctx,
            Some(Arc::clone(&self.pause)),
        ))
    }
}

async fn cancel_after_taken_was_queued(refuse: bool) {
    let pause = NewsPause::new();
    let fixture = Fixture::start_with_pause(
        false,
        false,
        Duration::from_secs(5),
        Some(Arc::clone(&pause)),
    )
    .await;
    fixture.wire.print_gate.add_permits(1);
    fixture.print().await;
    fixture
        .wait_for(|| pause.queued.load(Ordering::SeqCst))
        .await;
    // The actual worker has accepted job7; Taken has not been applied by run.
    fixture.wire.fail.store(refuse, Ordering::SeqCst);
    let result = fixture.cancel_job().await;
    pause.resume();
    fixture
        .wait_for(|| pause.resumed.load(Ordering::SeqCst))
        .await;
    assert_eq!(
        *fixture.wire.cancelled_jobs.lock().unwrap(),
        vec![7],
        "the accepted job must be cancelled exactly once"
    );
    assert_eq!(
        result.is_err(),
        refuse,
        "remote refusal must not become local success"
    );
    let job_state = fixture
        .hub
        .state(&PointId::from("printer:127.0.0.1/job"))
        .unwrap()
        .value;
    assert_eq!(
        job_state == Value::Text(moli_i18n::tr!("pilotes.ipp.impression_annulee").into()),
        !refuse
    );
    if refuse {
        fixture.wire.fail.store(false, Ordering::SeqCst);
        assert!(
            fixture.cancel_job().await.is_ok(),
            "retain the job id for a new explicit cancellation"
        );
        assert_eq!(*fixture.wire.cancelled_jobs.lock().unwrap(), vec![7, 7]);
    } else {
        assert!(
            fixture.cancel_job().await.is_err(),
            "a delayed Taken must not resurrect the cancelled job"
        );
        assert_eq!(*fixture.wire.cancelled_jobs.lock().unwrap(), vec![7]);
    }
    assert_eq!(fixture.wire.prints.load(Ordering::SeqCst), 1);
    fixture.stop().await;
}

#[tokio::test]
async fn delayed_taken_cancel_success_targets_the_accepted_job_once() {
    cancel_after_taken_was_queued(false).await;
}

#[tokio::test]
async fn delayed_taken_cancel_refusal_retains_the_accepted_job() {
    cancel_after_taken_was_queued(true).await;
}

#[tokio::test]
async fn a_slow_read_does_not_block_an_order_or_shutdown() {
    let fixture = Fixture::start(true, false, Duration::from_secs(5)).await;
    let answer = timeout(Duration::from_millis(500), fixture.command(true))
        .await
        .expect("a reading blocked the command")
        .unwrap();
    assert!(answer.is_ok());
    assert_eq!(fixture.wire.posts.lock().unwrap().len(), 1);
    fixture.stop().await;
}

#[tokio::test]
async fn an_abandoned_queued_order_never_leaves_and_fifo_is_preserved() {
    let fixture = Fixture::start(false, true, Duration::from_secs(5)).await;
    let first = fixture.command(true);
    fixture
        .wait_for(|| fixture.wire.posts.lock().unwrap().len() == 1)
        .await;
    let abandoned = fixture.command(true);
    sleep(Duration::from_millis(30)).await;
    abandoned.abort();
    assert!(abandoned.await.unwrap_err().is_cancelled());
    fixture.wire.post_gate.add_permits(8);
    assert!(first.await.unwrap().is_ok());
    assert!(fixture.command(true).await.unwrap().is_ok());
    {
        let posts = fixture.wire.posts.lock().unwrap();
        assert_eq!(posts.len(), 2);
        assert!(posts.iter().all(|op| *op == proto::IDENTIFY_PRINTER));
    }
    fixture.stop().await;
}

#[tokio::test]
async fn expiration_while_queued_is_refused_before_transport() {
    let fixture = Fixture::start(false, true, Duration::from_secs(2)).await;
    let first = fixture.command(true);
    fixture
        .wait_for(|| fixture.wire.posts.lock().unwrap().len() == 1)
        .await;
    let queued = fixture.command(true);
    let result = timeout(Duration::from_millis(1200), queued)
        .await
        .expect("expired queue entry was not answered")
        .unwrap();
    assert!(result.is_err());
    assert_eq!(fixture.wire.posts.lock().unwrap().len(), 1);
    fixture.wire.post_gate.add_permits(8);
    let _ = first.await.unwrap();
    fixture.stop().await;
}

#[tokio::test]
async fn saturation_is_refused_without_waiting_for_the_network() {
    let fixture = Fixture::start(false, true, Duration::from_secs(5)).await;
    let first = fixture.command(true);
    fixture
        .wait_for(|| fixture.wire.posts.lock().unwrap().len() == 1)
        .await;
    let mut requests = JoinSet::new();
    for _ in 0..8 {
        let command = fixture.command(true);
        requests.spawn(async move { command.await.unwrap() });
    }
    let refused = timeout(Duration::from_millis(500), requests.join_next())
        .await
        .expect("saturation was not refused immediately")
        .unwrap()
        .unwrap();
    assert!(refused.is_err());
    fixture.wire.post_gate.add_permits(16);
    assert!(first.await.unwrap().is_ok());
    while requests.join_next().await.is_some() {}
    assert!(fixture.wire.posts.lock().unwrap().len() <= 4);
    fixture.stop().await;
}

#[tokio::test]
async fn revoked_permission_while_waiting_prevents_emission() {
    let fixture = Fixture::start(false, true, Duration::from_secs(5)).await;
    let first = fixture.command(true);
    fixture
        .wait_for(|| fixture.wire.posts.lock().unwrap().len() == 1)
        .await;
    let live = Arc::new(AtomicBool::new(true));
    let check = Arc::clone(&live);
    let hub = fixture.hub.clone();
    let queued = tokio::spawn(async move {
        hub.command_with_permit(
            &PointId::from("printer:127.0.0.1/identify"),
            Value::Bool(true),
            Origin::Ui,
            None,
            None,
            CommandPermit::new(move |_| check.load(Ordering::SeqCst)),
        )
        .await
    });
    sleep(Duration::from_millis(30)).await;
    live.store(false, Ordering::SeqCst);
    fixture.wire.post_gate.add_permits(8);
    assert!(first.await.unwrap().is_ok());
    assert!(queued.await.unwrap().is_err());
    assert_eq!(fixture.wire.posts.lock().unwrap().len(), 1);
    fixture.stop().await;
}

#[tokio::test]
async fn a_failed_post_is_never_replayed() {
    let fixture = Fixture::start(false, false, Duration::from_secs(5)).await;
    fixture.wire.fail.store(true, Ordering::SeqCst);
    assert!(fixture.command(true).await.unwrap().is_err());
    sleep(Duration::from_millis(50)).await;
    assert_eq!(fixture.wire.posts.lock().unwrap().len(), 1);
    fixture.stop().await;
}

#[tokio::test]
async fn shutdown_drops_active_io_and_refuses_waiting_orders() {
    let fixture = Fixture::start(false, true, Duration::from_secs(5)).await;
    let first = fixture.command(true);
    fixture
        .wait_for(|| fixture.wire.posts.lock().unwrap().len() == 1)
        .await;
    let queued = fixture.command(true);
    sleep(Duration::from_millis(30)).await;
    let wire = Arc::clone(&fixture.wire);
    fixture.stop().await;
    assert!(first.await.unwrap().is_err());
    assert!(queued.await.unwrap().is_err());
    assert_eq!(wire.posts.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_lost_response_is_not_replayed_on_the_next_connection() {
    let fixture = Fixture::start(false, false, Duration::from_secs(5)).await;
    fixture.wire.disconnect.store(true, Ordering::SeqCst);
    assert!(fixture.command(true).await.unwrap().is_err());
    fixture.wire.disconnect.store(false, Ordering::SeqCst);
    assert!(fixture.command(true).await.unwrap().is_ok());
    {
        let posts = fixture.wire.posts.lock().unwrap();
        assert_eq!(posts.len(), 2);
        assert_eq!(posts[0], proto::IDENTIFY_PRINTER);
        assert_eq!(posts[1], proto::IDENTIFY_PRINTER);
    }
    fixture.stop().await;
}

#[tokio::test]
async fn cancelling_requires_the_unchanged_human_guard() {
    let fixture = Fixture::start(true, false, Duration::from_secs(5)).await;
    let answer = fixture
        .hub
        .command(
            &PointId::from("printer:127.0.0.1/cancel"),
            Value::Bool(true),
            Origin::Mcp,
            None,
        )
        .await;
    assert!(matches!(answer, Err(CommandError::NeedsApproval { .. })));
    assert!(fixture.wire.posts.lock().unwrap().is_empty());
    fixture.stop().await;
}

fn document() -> Document {
    Document {
        name: "fixture.jpg".into(),
        content_type: "image/jpeg".into(),
        bytes: vec![1; 16],
        copies: 1,
        color: false,
        two_sided: false,
    }
}

impl Fixture {
    async fn print(&self) {
        self.wait_for(|| {
            self.hub
                .state(&PointId::from("printer:127.0.0.1/state"))
                .is_some()
        })
        .await;
        self.hub
            .print(&DeviceId::from("printer:127.0.0.1"), document())
            .await
            .unwrap();
    }

    async fn cancel_job(&self) -> Result<(), CommandError> {
        self.hub
            .command(
                &PointId::from("printer:127.0.0.1/cancel"),
                Value::Bool(true),
                Origin::Ui,
                None,
            )
            .await
    }
}

#[tokio::test]
async fn cancel_job_refusal_is_reported_and_the_job_can_be_cancelled_again() {
    let fixture = Fixture::start(false, false, Duration::from_secs(5)).await;
    fixture.wire.print_gate.add_permits(1);
    fixture.print().await;
    fixture
        .wait_for(|| {
            fixture
                .hub
                .state(&PointId::from("printer:127.0.0.1/job"))
                .is_some_and(
                    |sample| matches!(&sample.value, Value::Text(text) if text.contains("attente")),
                )
        })
        .await;
    fixture.wire.fail.store(true, Ordering::SeqCst);
    assert!(fixture.cancel_job().await.is_err());
    fixture.wire.fail.store(false, Ordering::SeqCst);
    assert!(fixture.cancel_job().await.is_ok());
    assert_eq!(
        *fixture.wire.posts.lock().unwrap(),
        vec![proto::CANCEL_JOB, proto::CANCEL_JOB]
    );
    fixture.stop().await;
}

#[tokio::test]
async fn cancel_during_upload_drops_queued_documents_and_cancels_the_accepted_job() {
    let fixture = Fixture::start(false, false, Duration::from_secs(5)).await;
    fixture.print().await;
    fixture
        .wait_for(|| fixture.wire.prints.load(Ordering::SeqCst) == 1)
        .await;
    fixture.print().await;
    assert!(fixture.cancel_job().await.is_ok());
    fixture.wire.print_gate.add_permits(8);
    fixture
        .wait_for(|| {
            fixture
                .wire
                .posts
                .lock()
                .unwrap()
                .contains(&proto::CANCEL_JOB)
        })
        .await;
    assert_eq!(fixture.wire.prints.load(Ordering::SeqCst), 1);
    fixture.stop().await;
}

#[tokio::test]
async fn refusal_after_cancelled_upload_keeps_the_job_for_an_explicit_retry() {
    let fixture = Fixture::start(false, false, Duration::from_secs(5)).await;
    fixture.print().await;
    fixture
        .wait_for(|| fixture.wire.prints.load(Ordering::SeqCst) == 1)
        .await;
    assert!(fixture.cancel_job().await.is_ok());
    fixture.wire.fail.store(true, Ordering::SeqCst);
    fixture.wire.print_gate.add_permits(1);
    fixture
        .wait_for(|| {
            fixture
                .hub
                .state(&PointId::from("printer:127.0.0.1/job"))
                .is_some_and(
                    |sample| matches!(&sample.value, Value::Text(text) if text.contains("0x0400")),
                )
        })
        .await;
    assert_eq!(*fixture.wire.cancelled_jobs.lock().unwrap(), vec![7]);
    fixture.wire.fail.store(false, Ordering::SeqCst);
    assert!(fixture.cancel_job().await.is_ok());
    assert_eq!(*fixture.wire.cancelled_jobs.lock().unwrap(), vec![7, 7]);
    assert_eq!(fixture.wire.prints.load(Ordering::SeqCst), 1);
    fixture.stop().await;
}

#[tokio::test]
async fn shutdown_owns_the_document_worker_and_closes_the_business_queue() {
    let mut fixture = Fixture::start(false, false, Duration::from_secs(5)).await;
    fixture.print().await;
    fixture
        .wait_for(|| fixture.wire.prints.load(Ordering::SeqCst) == 1)
        .await;
    fixture.print().await;
    fixture.cancel.take().unwrap()();
    timeout(Duration::from_millis(500), &mut fixture.driver)
        .await
        .unwrap()
        .unwrap();
    // Release the old response only after the driver has stopped. A detached
    // document worker would now send the second document.
    fixture.wire.print_gate.add_permits(8);
    sleep(Duration::from_millis(80)).await;
    assert_eq!(fixture.wire.prints.load(Ordering::SeqCst), 1);
    assert!(
        fixture
            .hub
            .print(&DeviceId::from("printer:127.0.0.1"), document())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn cancel_while_waiting_for_paper_drops_the_consumed_document() {
    let fixture = Fixture::start(true, false, Duration::from_secs(5)).await;
    fixture.wire.paper_out.store(true, Ordering::SeqCst);
    fixture.wire.read_gate.add_permits(8);
    fixture.print().await;
    // The document has left the channel and is waiting for paper in worker.
    sleep(Duration::from_millis(30)).await;
    assert!(
        fixture.cancel_job().await.is_ok(),
        "the consumed document must remain cancellable"
    );
    assert_eq!(fixture.wire.prints.load(Ordering::SeqCst), 0);
    fixture.stop().await;
}
