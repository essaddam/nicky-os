//! Driver contracts against a synthetic CLIP HTTP endpoint, never a real bridge.
//! The TLS/pin boundary stays in moli-net; this adapter preserves the shared
//! request slot and the dedicated event connection used by Bridge.
use super::*;
use http::StatusCode;
use moli_core::{InstanceId, Origin, PointId, Value};
use moli_runtime::{CommandError, CommandPermit, Hub, HubOptions, spawn_driver};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{sleep, timeout};

const RESOURCES: &str = r#"{"data":[{"id":"device-1","type":"device","metadata":{"name":"Fixture lamp"},"services":[{"rid":"light-1","rtype":"light"}]},{"id":"light-1","type":"light","owner":{"rid":"device-1","rtype":"device"},"on":{"on":false},"dimming":{"brightness":50}}]}"#;

pub(super) struct Wire {
    pub port: u16,
    slot: tokio::sync::Mutex<()>,
    puts: Mutex<Vec<Json>>,
    loads: AtomicUsize,
    streams: AtomicUsize,
    stream_gate: Semaphore,
    load_gate: Semaphore,
    put_gate: Semaphore,
    topology: AtomicBool,
    remove_light: AtomicBool,
    disconnect_put: AtomicBool,
    hold_order: AtomicBool,
    order_captured: Semaphore,
    order_release: Semaphore,
    event_gate: Semaphore,
    pub topology_applied: Semaphore,
}

impl Wire {
    pub async fn order(
        &self,
        path: &str,
        body: Vec<u8>,
        permit: &moli_runtime::SendPermit,
        mapping: &orders::TopologyPermit,
    ) -> Result<(StatusCode, moli_net::Body), String> {
        if self.hold_order.load(Ordering::SeqCst) {
            self.order_captured.add_permits(1);
            self.order_release.acquire().await.unwrap().forget();
        }
        let _slot = tokio::time::timeout_at(permit.deadline().into(), self.slot.lock())
            .await
            .map_err(|_| moli_i18n::tr!("pilotes.ordres.non_envoye"))?;
        let request = http::Request::builder()
            .method(Method::PUT)
            .uri(path)
            .header("content-type", "application/json")
            .body(http_body_util::Full::new(moli_net::Body::from(body)))
            .map_err(|error| error.to_string())?;
        let wanted = || mapping.valid() && permit.wanted();
        let begin_send = || mapping.valid() && permit.begin_send();
        moli_net::web_if(
            "127.0.0.1",
            self.port,
            false,
            request,
            permit
                .deadline()
                .saturating_duration_since(std::time::Instant::now()),
            moli_net::MAX_BODY,
            moli_net::WebGuard {
                wanted: &wanted,
                begin_send: &begin_send,
            },
        )
        .await
        .map_err(|error| format!("{error:#}"))
    }

    pub async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<Vec<u8>>,
    ) -> anyhow::Result<(StatusCode, moli_net::Body)> {
        let _slot = self.slot.lock().await;
        let request = http::Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json")
            .body(http_body_util::Full::new(moli_net::Body::from(
                body.unwrap_or_default(),
            )))?;
        moli_net::plain("127.0.0.1", self.port, request).await
    }

    pub async fn events(&self) -> anyhow::Result<moli_net::Incoming> {
        let request = moli_net::empty(http::Request::builder().uri("/eventstream/clip/v2"))?;
        let (_, incoming) = moli_net::web_stream(
            "127.0.0.1",
            self.port,
            false,
            request,
            Duration::from_secs(4),
        )
        .await?;
        Ok(incoming)
    }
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
    let mut words = header.lines().next().unwrap().split_whitespace();
    let method = words.next().unwrap();
    let path = words.next().unwrap();
    let size: usize = header
        .lines()
        .find_map(|line| {
            line.split_once(':')
                .filter(|(key, _)| key.eq_ignore_ascii_case("content-length"))
                .map(|(_, size)| size.trim().parse().unwrap())
        })
        .unwrap_or(0);
    assert!(size < 64 * 1024);
    let mut body = vec![0; size];
    if stream.read_exact(&mut body).await.is_err() {
        return;
    }
    if path == "/eventstream/clip/v2" {
        wire.streams.fetch_add(1, Ordering::SeqCst);
        wire.stream_gate.acquire().await.unwrap().forget();
        if stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n").await.is_err() { return; }
        if wire.topology.load(Ordering::SeqCst) {
            let event = "data: [{\"type\":\"update\",\"data\":[{\"type\":\"device\",\"id\":\"device-1\"}]}]\n\n";
            let chunk = format!("{:x}\r\n{event}\r\n", event.len());
            if stream.write_all(chunk.as_bytes()).await.is_err() {
                return;
            }
        }
        // Inject later topology changes through the same real SSE stream.
        let mut byte = [0];
        loop {
            tokio::select! {
                _ = stream.read(&mut byte) => return,
                permit = wire.event_gate.acquire() => {
                    permit.unwrap().forget();
                    let event = "data: [{\"type\":\"update\",\"data\":[{\"type\":\"device\",\"id\":\"device-1\"}]}]\n\n";
                    let chunk = format!("{:x}\r\n{event}\r\n", event.len());
                    if stream.write_all(chunk.as_bytes()).await.is_err() { return; }
                }
            }
        }
    }
    let answer = if method == "GET" && path == "/clip/v2/resource" {
        let previous = wire.loads.fetch_add(1, Ordering::SeqCst);
        if previous > 0 {
            wire.load_gate.acquire().await.unwrap().forget();
        }
        if wire.remove_light.load(Ordering::SeqCst) {
            "{\"data\":[]}"
        } else {
            RESOURCES
        }
    } else if method == "PUT" && path == "/clip/v2/resource/light/light-1" {
        wire.puts
            .lock()
            .unwrap()
            .push(serde_json::from_slice(&body).unwrap());
        wire.put_gate.acquire().await.unwrap().forget();
        if wire.disconnect_put.load(Ordering::SeqCst) {
            return;
        }
        "{\"data\":[],\"errors\":[]}"
    } else {
        panic!("unexpected synthetic Hue request: {method} {path}");
    };
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        answer.len()
    );
    if stream.write_all(head.as_bytes()).await.is_ok() {
        let _ = stream.write_all(answer.as_bytes()).await;
    }
}

struct SyntheticHue(Arc<Wire>);

impl Driver for SyntheticHue {
    fn kind(&self) -> &'static str {
        "hue"
    }

    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let bridge = bridge::tests::synthetic(Arc::clone(&self.0));
            let index = full_load(&bridge, ctx).await?;
            orders::run(bridge, ctx, index).await
        })
    }
}

struct Fixture {
    hub: Hub,
    wire: Arc<Wire>,
    driver: JoinHandle<()>,
    server: JoinHandle<()>,
    cancel: Option<Box<dyn FnOnce() + Send>>,
}

enum InitialTopology {
    Quiet,
    Changed,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.driver.abort();
        self.server.abort();
    }
}

impl Fixture {
    async fn start(
        block_stream: bool,
        block_load: bool,
        block_put: bool,
        budget: Duration,
    ) -> Self {
        let initial = if block_load {
            InitialTopology::Changed
        } else {
            InitialTopology::Quiet
        };
        Self::start_with_topology(block_stream, block_load, block_put, budget, initial).await
    }

    async fn start_with_topology(
        block_stream: bool,
        block_load: bool,
        block_put: bool,
        budget: Duration,
        initial_topology: InitialTopology,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let wire = Arc::new(Wire {
            port: listener.local_addr().unwrap().port(),
            slot: tokio::sync::Mutex::new(()),
            puts: Mutex::new(Vec::new()),
            loads: AtomicUsize::new(0),
            streams: AtomicUsize::new(0),
            stream_gate: Semaphore::new(if block_stream { 0 } else { 64 }),
            load_gate: Semaphore::new(if block_load { 0 } else { 64 }),
            put_gate: Semaphore::new(if block_put { 0 } else { 64 }),
            topology: AtomicBool::new(matches!(initial_topology, InitialTopology::Changed)),
            remove_light: AtomicBool::new(false),
            disconnect_put: AtomicBool::new(false),
            hold_order: AtomicBool::new(false),
            order_captured: Semaphore::new(0),
            order_release: Semaphore::new(0),
            event_gate: Semaphore::new(0),
            topology_applied: Semaphore::new(0),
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
            command_timeout: budget,
            ..HubOptions::default()
        })
        .unwrap();
        let cancellation = <_>::default();
        let driver = spawn_driver(
            &hub,
            InstanceId::from("hue"),
            Arc::new(SyntheticHue(Arc::clone(&wire))),
            Clone::clone(&cancellation),
        );
        let fixture = Self {
            hub,
            wire,
            driver,
            server,
            cancel: Some(Box::new(move || cancellation.cancel())),
        };
        fixture
            .wait_for(|| fixture.wire.streams.load(Ordering::SeqCst) > 0)
            .await;
        fixture
    }

    async fn wait_for(&self, predicate: impl Fn() -> bool) {
        timeout(Duration::from_secs(2), async {
            while !predicate() {
                sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("synthetic Hue boundary not reached");
    }

    fn command(&self, on: bool) -> JoinHandle<Result<(), CommandError>> {
        let hub = self.hub.clone();
        tokio::spawn(async move {
            hub.command(
                &PointId::from("hue:device-1/on"),
                Value::Bool(on),
                Origin::Ui,
                None,
            )
            .await
        })
    }

    fn guarded_command(&self, live: &Arc<AtomicBool>) -> JoinHandle<Result<(), CommandError>> {
        let hub = self.hub.clone();
        let live = Arc::clone(live);
        tokio::spawn(async move {
            hub.command_with_permit(
                &PointId::from("hue:device-1/on"),
                Value::Bool(false),
                Origin::Ui,
                None,
                None,
                CommandPermit::new(move |_| live.load(Ordering::SeqCst)),
            )
            .await
        })
    }

    async fn stop_driver(&mut self) {
        self.cancel.take().unwrap()();
        timeout(Duration::from_millis(500), &mut self.driver)
            .await
            .expect("Hue shutdown waited for IO")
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

#[tokio::test]
async fn a_slow_event_connection_does_not_block_a_command() {
    let fixture = Fixture::start(true, false, false, Duration::from_secs(5)).await;
    let result = timeout(Duration::from_millis(500), fixture.command(true))
        .await
        .expect("SSE connect blocked command reception")
        .unwrap();
    assert!(result.is_ok());
    assert_eq!(
        *fixture.wire.puts.lock().unwrap(),
        vec![json!({"on":{"on":true}})]
    );
    fixture.stop().await;
}

#[tokio::test]
async fn a_slow_topology_reload_refuses_before_the_hub_deadline() {
    let fixture = Fixture::start(false, true, false, Duration::from_secs(2)).await;
    fixture
        .wait_for(|| fixture.wire.loads.load(Ordering::SeqCst) >= 2)
        .await;
    let result = timeout(Duration::from_millis(1800), fixture.command(true))
        .await
        .expect("reload prevented driver-owned deadline response")
        .unwrap();
    assert!(result.is_err());
    assert!(fixture.wire.puts.lock().unwrap().is_empty());
    fixture.stop().await;
}

#[tokio::test]
async fn saturation_is_refused_while_the_first_put_waits() {
    let fixture = Fixture::start(false, false, true, Duration::from_secs(5)).await;
    let first = fixture.command(true);
    fixture
        .wait_for(|| fixture.wire.puts.lock().unwrap().len() == 1)
        .await;
    let mut callers = JoinSet::new();
    for _ in 0..8 {
        let call = fixture.command(false);
        callers.spawn(async move { call.await.unwrap() });
    }
    let result = timeout(Duration::from_millis(500), callers.join_next())
        .await
        .expect("unbounded detached callers were not refused")
        .unwrap()
        .unwrap();
    assert!(result.is_err());
    fixture.wire.put_gate.add_permits(16);
    assert!(first.await.unwrap().is_ok());
    while callers.join_next().await.is_some() {}
    assert!(fixture.wire.puts.lock().unwrap().len() <= 4);
    fixture.stop().await;
}

#[tokio::test]
async fn an_abandoned_queued_put_is_never_emitted() {
    let fixture = Fixture::start(false, false, true, Duration::from_secs(5)).await;
    let first = fixture.command(true);
    fixture
        .wait_for(|| fixture.wire.puts.lock().unwrap().len() == 1)
        .await;
    let abandoned = fixture.command(true);
    sleep(Duration::from_millis(40)).await;
    abandoned.abort();
    assert!(abandoned.await.unwrap_err().is_cancelled());
    fixture.wire.put_gate.add_permits(16);
    assert!(first.await.unwrap().is_ok());
    assert!(fixture.command(false).await.unwrap().is_ok());
    assert_eq!(
        *fixture.wire.puts.lock().unwrap(),
        vec![json!({"on":{"on":true}}), json!({"on":{"on":false}})]
    );
    fixture.stop().await;
}

#[tokio::test]
async fn an_expired_queued_put_never_leaves_after_the_slot_is_released() {
    let fixture = Fixture::start(false, false, true, Duration::from_secs(3)).await;
    let first = fixture.command(true);
    fixture
        .wait_for(|| fixture.wire.puts.lock().unwrap().len() == 1)
        .await;
    let queued = fixture.command(true);
    assert!(queued.await.unwrap().is_err());
    fixture.wire.put_gate.add_permits(16);
    let _ = first.await.unwrap();
    assert!(fixture.command(false).await.unwrap().is_ok());
    assert_eq!(
        *fixture.wire.puts.lock().unwrap(),
        vec![json!({"on":{"on":true}}), json!({"on":{"on":false}})]
    );
    fixture.stop().await;
}

#[tokio::test]
async fn permission_revoked_while_waiting_prevents_emission() {
    let fixture = Fixture::start(false, false, true, Duration::from_secs(5)).await;
    let first = fixture.command(true);
    fixture
        .wait_for(|| fixture.wire.puts.lock().unwrap().len() == 1)
        .await;
    let live = Arc::new(AtomicBool::new(true));
    let queued = fixture.guarded_command(&live);
    sleep(Duration::from_millis(40)).await;
    live.store(false, Ordering::SeqCst);
    fixture.wire.put_gate.add_permits(16);
    assert!(first.await.unwrap().is_ok());
    assert!(queued.await.unwrap().is_err());
    assert_eq!(
        *fixture.wire.puts.lock().unwrap(),
        vec![json!({"on":{"on":true}})]
    );
    fixture.stop().await;
}

#[tokio::test]
async fn revocation_after_emission_keeps_the_bounded_successful_answer() {
    let fixture = Fixture::start(false, false, true, Duration::from_secs(5)).await;
    let live = Arc::new(AtomicBool::new(true));
    let call = fixture.guarded_command(&live);
    fixture
        .wait_for(|| fixture.wire.puts.lock().unwrap().len() == 1)
        .await;
    live.store(false, Ordering::SeqCst);
    fixture.wire.put_gate.add_permits(1);
    assert!(
        call.await.unwrap().is_ok(),
        "an emitted order must retain its observed outcome"
    );
    assert_eq!(
        *fixture.wire.puts.lock().unwrap(),
        vec![json!({"on":{"on":false}})]
    );
    fixture.stop().await;
}

#[tokio::test]
async fn shutdown_prevents_a_detached_queued_put_from_leaving() {
    let mut fixture = Fixture::start(false, false, true, Duration::from_secs(5)).await;
    let first = fixture.command(true);
    fixture
        .wait_for(|| fixture.wire.puts.lock().unwrap().len() == 1)
        .await;
    let queued = fixture.command(false);
    sleep(Duration::from_millis(40)).await;
    fixture.stop_driver().await;
    fixture.wire.put_gate.add_permits(16);
    let _ = first.await.unwrap();
    assert!(queued.await.unwrap().is_err());
    assert_eq!(fixture.wire.puts.lock().unwrap().len(), 1);
    fixture.stop().await;
}

#[tokio::test]
async fn a_normal_light_put_still_uses_the_clip_resource() {
    let fixture = Fixture::start(false, false, false, Duration::from_secs(5)).await;
    assert!(fixture.command(true).await.unwrap().is_ok());
    assert_eq!(
        *fixture.wire.puts.lock().unwrap(),
        vec![json!({"on":{"on":true}})]
    );
    fixture.stop().await;
}

#[tokio::test]
async fn a_lost_put_response_is_not_replayed_by_the_driver_on_the_next_connection() {
    let fixture = Fixture::start(false, false, false, Duration::from_secs(5)).await;
    fixture.wire.disconnect_put.store(true, Ordering::SeqCst);
    assert!(fixture.command(true).await.unwrap().is_err());
    fixture.wire.disconnect_put.store(false, Ordering::SeqCst);
    assert!(fixture.command(false).await.unwrap().is_ok());
    assert_eq!(
        *fixture.wire.puts.lock().unwrap(),
        vec![json!({"on":{"on":true}}), json!({"on":{"on":false}})]
    );
    fixture.stop().await;
}

#[tokio::test]
async fn a_target_removed_during_reload_is_not_dispatched_from_a_stale_path() {
    let fixture = Fixture::start(false, true, false, Duration::from_secs(5)).await;
    fixture
        .wait_for(|| fixture.wire.loads.load(Ordering::SeqCst) >= 2)
        .await;
    let queued = fixture.command(true);
    sleep(Duration::from_millis(40)).await;
    fixture.wire.remove_light.store(true, Ordering::SeqCst);
    fixture.wire.load_gate.add_permits(1);
    assert!(queued.await.unwrap().is_err());
    assert!(fixture.wire.puts.lock().unwrap().is_empty());
    fixture.stop().await;
}

async fn barrier(semaphore: &Semaphore) {
    timeout(Duration::from_secs(2), semaphore.acquire())
        .await
        .expect("deterministic Hue boundary was not reached")
        .unwrap()
        .forget();
}

#[tokio::test]
async fn admitted_put_is_invalidated_when_topology_changes_before_emission() {
    let fixture = Fixture::start_with_topology(
        false,
        true,
        false,
        Duration::from_secs(5),
        InitialTopology::Quiet,
    )
    .await;
    fixture.wire.hold_order.store(true, Ordering::SeqCst);
    let call = fixture.command(true);
    // The actual sending future already captured its old path/body.
    barrier(&fixture.wire.order_captured).await;
    fixture.wire.remove_light.store(true, Ordering::SeqCst);
    fixture.wire.event_gate.add_permits(1);
    barrier(&fixture.wire.topology_applied).await;
    fixture
        .wait_for(|| fixture.wire.loads.load(Ordering::SeqCst) >= 2)
        .await;
    fixture.wire.load_gate.add_permits(1);
    // Authoritative read-back: the actual reload removed this device.
    fixture
        .wait_for(|| {
            fixture
                .hub
                .device(&DeviceId::from("hue:device-1"))
                .is_none()
        })
        .await;
    assert!(fixture.wire.puts.lock().unwrap().is_empty());
    fixture.wire.order_release.add_permits(1);
    let result = call.await.unwrap();
    assert!(
        fixture.wire.puts.lock().unwrap().is_empty(),
        "the old captured path was emitted after topology replacement"
    );
    assert!(
        result.is_err(),
        "an invalidated unsent order must be refused"
    );
    fixture.stop().await;
}

#[tokio::test]
async fn admitted_put_keeps_its_answer_when_topology_changes_after_emission() {
    let fixture = Fixture::start_with_topology(
        false,
        true,
        true,
        Duration::from_secs(5),
        InitialTopology::Quiet,
    )
    .await;
    let call = fixture.command(true);
    fixture
        .wait_for(|| fixture.wire.puts.lock().unwrap().len() == 1)
        .await;
    fixture.wire.remove_light.store(true, Ordering::SeqCst);
    fixture.wire.event_gate.add_permits(1);
    barrier(&fixture.wire.topology_applied).await;
    fixture.wire.put_gate.add_permits(1);
    assert!(
        call.await.unwrap().is_ok(),
        "a topology change must not discard an emitted success"
    );
    assert_eq!(fixture.wire.puts.lock().unwrap().len(), 1);
    fixture.stop().await;
}
