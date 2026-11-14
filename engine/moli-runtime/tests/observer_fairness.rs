//! #171 checks broadcast scheduling during the public metadata bootstrap.
//! Incomplete metadata is reported separately: journal delivery is tracked by #172.
//! This reader deliberately observes recv independently from the metadata helper.
use anyhow::{Result, ensure};
use futures::FutureExt as _;
use moli_core::{Device, Origin, PointId};
use moli_courtier::{Credentials, MqttBus, Peer, Role};
use moli_modules::{
    Adapter, BoxFuture, Command, Module, ModuleContext, ModuleLink, Observation,
    fixtures::synthetic::Synthetic,
    services::Services,
    wire::{CHUNK, Frame, Issue, nonce},
};
use moli_runtime::{
    CommandPermit, Hub, HubOptions,
    mqtt::{HubMqtt, ObserverContext, ObserverSession},
};
use std::future::Future;
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};
use tokio::{sync::oneshot, time::Instant};
use tokio_util::sync::CancellationToken;

type Expected = BTreeMap<String, (String, Vec<u8>)>;
struct Description(Vec<Device>);
impl Adapter for Description {
    fn take_description(&mut self) -> Vec<Device> {
        std::mem::take(&mut self.0)
    }
    fn observe(&self, _: u64) -> BoxFuture<'_, Result<Vec<Observation>>> {
        Box::pin(async { Ok(vec![]) })
    }
    fn execute<'a>(&'a self, _: Command, _: &'a Services) -> BoxFuture<'a, Result<Issue>> {
        Box::pin(async { Ok(Issue::NotSent) })
    }
}
struct Fixture {
    specs: Vec<Module>,
    contexts: Vec<ModuleContext>,
    expected: Expected,
}
fn fixture(owners: usize, devices: usize) -> Result<Fixture> {
    let specs = (0..owners)
        .map(|n| Module {
            id: format!("probe_{n}"),
            kind: "synthetic".into(),
            enabled: true,
            source_ref: format!("public_{n}"),
        })
        .collect::<Vec<_>>();
    let mut contexts = Vec::new();
    let mut expected = Expected::new();
    for spec in &specs {
        let adapter = Description(
            (0..devices)
                .map(|n| Synthetic::new(&spec.id).device(&format!("device_{n}")))
                .collect(),
        );
        let module = ModuleContext::with_adapter(
            spec.clone(),
            nonce()?,
            Box::new(adapter),
            Services::unavailable(&spec.id),
        )?;
        expected.insert(
            spec.id.clone(),
            (
                module.generation.clone(),
                serde_json::to_vec(&module.description()?)?,
            ),
        );
        contexts.push(module);
    }
    Ok(Fixture {
        specs,
        contexts,
        expected,
    })
}
fn broker(
    bus: MqttBus,
    peers: Vec<Peer>,
    stop: CancellationToken,
) -> Result<(u16, JoinHandle<Result<()>>)> {
    let (port_tx, port_rx) = std::sync::mpsc::channel();
    let task = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(async move {
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
                port_tx.send(listener.local_addr()?.port())?;
                moli_courtier::serve_tcp(listener, bus, peers, stop).await
            })
    });
    Ok((port_rx.recv()?, task))
}
#[derive(Default)]
struct Counts {
    metadata: AtomicUsize,
    packets: AtomicUsize,
}
#[derive(Debug)]
enum ReadOutcome {
    Complete,
    IncompleteAlive,
}
// A single readiness probe cannot hide a ready error behind the deadline.
// Disable Tokio's task budget for this one bounded poll in the test only.
fn boundary_receive<T>(receive: impl Future<Output = Result<T>>) -> Result<Option<T>> {
    tokio::task::unconstrained(receive)
        .now_or_never()
        .transpose()
}
enum Window {
    Packet(Result<moli_courtier::Message>),
    Start(Instant),
    Boundary,
}
async fn next_in_window(
    observer: &mut ObserverSession,
    deadline: &mut Option<Instant>,
    start: &mut oneshot::Receiver<Instant>,
) -> Result<(Option<moli_courtier::Message>, bool)> {
    loop {
        if deadline.is_some_and(|d| Instant::now() >= d) {
            return Ok((boundary_receive(observer.recv())?, true));
        }
        let selected = tokio::select! {biased;
            at=&mut *start,if deadline.is_none()=>Window::Start(at?),
            packet=observer.recv()=>Window::Packet(packet),
            ()=tokio::time::sleep_until(deadline.unwrap_or_else(Instant::now)),if deadline.is_some()=>Window::Boundary,
        };
        match selected {
            Window::Start(at) => *deadline = Some(at),
            Window::Packet(packet) => {
                return Ok((Some(packet?), deadline.is_some_and(|d| Instant::now() >= d)));
            }
            Window::Boundary => return Ok((boundary_receive(observer.recv())?, true)),
        }
    }
}
async fn read(
    mut observer: ObserverSession,
    expected: Expected,
    counts: Arc<Counts>,
    mut start: oneshot::Receiver<Instant>,
) -> Result<ReadOutcome> {
    let expected_total = expected
        .values()
        .map(|(_, bytes)| bytes.len().div_ceil(CHUNK))
        .sum::<usize>();
    let mut chunks = BTreeMap::<String, BTreeMap<u16, Vec<u8>>>::new();
    let mut metadata = 0;
    let mut deadline = None;
    while metadata < expected_total {
        let (packet, boundary) = next_in_window(&mut observer, &mut deadline, &mut start).await?;
        let Some(packet) = packet else {
            return Ok(ReadOutcome::IncompleteAlive);
        };
        counts.packets.fetch_add(1, Ordering::Release);
        if !packet.topic.starts_with("moli/v1/meta/") {
            if boundary {
                return Ok(ReadOutcome::IncompleteAlive);
            }
            continue;
        }
        let Frame::Describe {
            module,
            generation,
            catalogue,
            index,
            total,
            bytes,
            ..
        } = Frame::decode(&packet.body)?
        else {
            anyhow::bail!("metadata frame required");
        };
        let (wanted_generation, wanted_bytes) = expected
            .get(&module)
            .ok_or_else(|| anyhow::anyhow!("unexpected module"))?;
        ensure!(
            &generation == wanted_generation && catalogue == 1,
            "metadata identity"
        );
        ensure!(
            index < total && usize::from(total) == wanted_bytes.len().div_ceil(CHUNK),
            "metadata count"
        );
        let parts = chunks.entry(module).or_default();
        if let Some(previous) = parts.get(&index) {
            ensure!(previous == &bytes, "metadata bytes changed");
        } else {
            parts.insert(index, bytes);
            metadata += 1;
            counts.metadata.store(metadata, Ordering::Release);
        }
        if parts.len() == usize::from(total) {
            ensure!(
                parts.values().flatten().eq(wanted_bytes.iter()),
                "description differs from public module"
            );
        }
        if boundary && metadata < expected_total {
            return Ok(ReadOutcome::IncompleteAlive);
        }
    }
    Ok(ReadOutcome::Complete)
}

async fn exercise(owners: usize, devices: usize) -> Result<()> {
    let Fixture {
        specs,
        contexts,
        expected,
    } = fixture(owners, devices)?;
    let bus = MqttBus::start()?;
    let stop = CancellationToken::new();
    let broker_stop = CancellationToken::new();
    let hub_auth = Credentials {
        client_id: "probe_hub".into(),
        token: nonce()?,
    };
    let host_auth = Credentials {
        client_id: "probe_host".into(),
        token: nonce()?,
    };
    let source_role = Role::Module {
        ids: specs.iter().map(|spec| spec.id.clone()).collect(),
    };
    let peers = vec![
        Peer {
            credentials: hub_auth.clone(),
            role: Role::Hub,
            generation: nonce()?,
        },
        Peer {
            credentials: host_auth.clone(),
            role: source_role.clone(),
            generation: nonce()?,
        },
    ];
    let (port, server) = broker(bus.clone(), peers, broker_stop.clone())?;
    let input = ModuleLink::remote(port, &hub_auth, Role::Hub).await?;
    let (gateway, worker) =
        HubMqtt::start(Hub::new(HubOptions::default())?, input, specs, stop.clone()).await?;
    let observer = gateway.open(ObserverContext {
        origin: Origin::Ui,
        actor: "synthetic".into(),
        permit: CommandPermit::new(|_: &PointId| true),
    })?;
    let expected_parts = expected
        .values()
        .map(|(_, bytes)| bytes.len().div_ceil(CHUNK))
        .sum::<usize>();
    let counts = Arc::new(Counts::default());
    let (start_window, window) = oneshot::channel();
    let reader = tokio::spawn(read(observer, expected, counts.clone(), window));
    tokio::task::yield_now().await;
    let host_cancel = stop.clone();
    let host = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(async move {
                let source = ModuleLink::remote(port, &host_auth, source_role).await?;
                moli_modules::host::run(source, contexts, host_cancel).await
            })
    });
    // Same absolute three-second window, anchored after the host starts.
    // The reader returns its own final receive result before cleanup Stop.
    let start_sent = start_window.send(Instant::now() + Duration::from_secs(3));
    let result = reader.await;
    let metadata = counts.metadata.load(Ordering::Acquire);
    let packets = counts.packets.load(Ordering::Acquire);
    eprintln!(
        "OBSERVER_READER_OUTCOME owners={owners} devices={devices} metadata={metadata}/{expected_parts} packets={packets} result={result:?} phase=before_cleanup_stop"
    );
    stop.cancel();
    // Harvest every owner even when a receive or worker has failed.
    let host_result = host.join();
    let worker_result = worker.await;
    broker_stop.cancel();
    let broker_result = server.join();
    drop(gateway);
    let stopped = bus.stop();
    host_result.map_err(|_| anyhow::anyhow!("host thread panicked"))??;
    worker_result??;
    broker_result.map_err(|_| anyhow::anyhow!("broker thread panicked"))??;
    stopped?;
    let complete = match result?? {
        ReadOutcome::Complete => true,
        ReadOutcome::IncompleteAlive => false,
    };
    ensure!(
        start_sent.is_ok() || complete,
        "measurement window could not start"
    );
    eprintln!(
        "OBSERVER_RECEIVER_OK owners={owners} devices={devices} metadata={metadata}/{expected_parts} packets={packets} complete={complete} phase=before_cleanup_stop scope=receiver_only_171"
    );
    ensure!(metadata > 0 && packets > 0, "observer made no progress");
    Ok(())
}
async fn matrix() -> Result<()> {
    for (owners, devices) in [(4, 10), (8, 10), (20, 5)] {
        exercise(owners, devices).await?;
    }
    Ok(())
}
#[tokio::test]
async fn fast_observer_receives_without_rupture_on_current_thread() -> Result<()> {
    matrix().await
}
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn fast_observer_receives_without_rupture_on_one_worker() -> Result<()> {
    matrix().await
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fast_observer_receives_without_rupture_on_two_workers() -> Result<()> {
    matrix().await
}

#[tokio::test]
async fn a_ready_receive_error_at_the_deadline_is_not_incomplete_alive() {
    let (tx, mut rx) = tokio::sync::broadcast::channel(moli_courtier::CAPACITY);
    for rank in 0..=moli_courtier::CAPACITY {
        tx.send(rank).unwrap();
    }
    let ready_error =
        boundary_receive(async { rx.recv().await.map_err(anyhow::Error::from) }).unwrap_err();
    assert!(matches!(
        ready_error.downcast_ref::<tokio::sync::broadcast::error::RecvError>(),
        Some(tokio::sync::broadcast::error::RecvError::Lagged(1))
    ));
    let (tx, mut rx) = tokio::sync::broadcast::channel::<usize>(moli_courtier::CAPACITY);
    assert!(
        boundary_receive(async { rx.recv().await.map_err(anyhow::Error::from) })
            .unwrap()
            .is_none()
    );
    drop(tx);
    let closed =
        boundary_receive(async { rx.recv().await.map_err(anyhow::Error::from) }).unwrap_err();
    assert!(matches!(
        closed.downcast_ref::<tokio::sync::broadcast::error::RecvError>(),
        Some(tokio::sync::broadcast::error::RecvError::Closed)
    ));
}
