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
    posts: Mutex<Vec<String>>,
    reads: AtomicUsize,
    read_gate: Semaphore,
    post_gate: Semaphore,
    fail: AtomicBool,
    disconnect: AtomicBool,
}

async fn connection(mut stream: TcpStream, wire: Arc<Wire>) {
    let mut bytes = Vec::new();
    while !bytes.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        if stream.read_exact(&mut byte).await.is_err() || bytes.len() >= 16_384 {
            return;
        }
        bytes.push(byte[0]);
    }
    let line = String::from_utf8(bytes).unwrap();
    let mut words = line.split_whitespace();
    let method = words.next().unwrap();
    let path = words.next().unwrap();
    let post = method == "POST";
    let result = if post {
        wire.posts.lock().unwrap().push(path.to_owned());
        wire.post_gate.acquire().await.unwrap().forget();
        serde_json::json!({})
    } else if path.starts_with("/printer/objects/query") {
        wire.reads.fetch_add(1, Ordering::SeqCst);
        wire.read_gate.acquire().await.unwrap().forget();
        serde_json::json!({"status":{"print_stats":{"state":"standby","filename":""}}})
    } else if path == "/printer/info" {
        serde_json::json!({"hostname":"fixture"})
    } else if path == "/printer/objects/list" {
        serde_json::json!({"objects":["led cavity_led"]})
    } else {
        serde_json::json!({})
    };
    let body = serde_json::json!({"result":result}).to_string();
    if post && wire.disconnect.load(Ordering::SeqCst) {
        return;
    }
    let status = if post && wire.fail.load(Ordering::SeqCst) {
        "500 Internal Server Error"
    } else {
        "200 OK"
    };
    let reply = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(reply.as_bytes()).await;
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
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let wire = Arc::new(Wire {
            posts: Mutex::new(Vec::new()),
            reads: AtomicUsize::new(0),
            read_gate: Semaphore::new(if block_read { 0 } else { 64 }),
            post_gate: Semaphore::new(if block_post { 0 } else { 64 }),
            fail: AtomicBool::new(false),
            disconnect: AtomicBool::new(false),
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
        let driver = spawn_driver(
            &hub,
            InstanceId::from("printer"),
            Arc::new(Moonraker::new(Config {
                host: "127.0.0.1".into(),
                port,
                name: Some("Fixture".into()),
            })),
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
                &PointId::from("printer:fixture/light"),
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
    let abandoned = fixture.command(false);
    sleep(Duration::from_millis(30)).await;
    abandoned.abort();
    assert!(abandoned.await.unwrap_err().is_cancelled());
    fixture.wire.post_gate.add_permits(8);
    assert!(first.await.unwrap().is_ok());
    assert!(fixture.command(true).await.unwrap().is_ok());
    {
        let posts = fixture.wire.posts.lock().unwrap();
        assert_eq!(posts.len(), 2);
        assert!(posts.iter().all(|path| path.contains("RED%3D1")));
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
    let queued = fixture.command(false);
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
        let command = fixture.command(false);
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
            &PointId::from("printer:fixture/light"),
            Value::Bool(false),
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
    let queued = fixture.command(false);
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
    assert!(fixture.command(false).await.unwrap().is_ok());
    {
        let posts = fixture.wire.posts.lock().unwrap();
        assert_eq!(posts.len(), 2);
        assert!(posts[0].contains("RED%3D1"));
        assert!(posts[1].contains("RED%3D0"));
    }
    fixture.stop().await;
}
