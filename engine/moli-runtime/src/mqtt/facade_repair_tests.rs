//! Functional facade recovery through the existing Snapshot API, under real refusal.
use super::*;
use crate::mqtt::{
    legacy::{Facade, Spec},
    probe::{Capture, Event as ProbeEvent},
};
use anyhow::{Context as _, Result};
use moli_core::{DeviceId, Value};
use moli_modules::{Mode, fixtures::synthetic::Synthetic, health::Cadence};
#[path = "../../../../tests/integration/modules/facade/transport.rs"]
mod transport;

struct Rig {
    fixture: Fixture,
    facade: Facade,
    context: crate::DriverCtx,
    publisher: super::super::super::LinkPublisher,
    controls: mpsc::Receiver<moli_courtier::Message>,
    reader_stop: CancellationToken,
    reader: tokio::task::JoinHandle<Result<()>>,
    broker: transport::Broker,
}

impl Rig {
    async fn start(mode: Mode, source: &str) -> Result<Self> {
        let bus = MqttBus::start()?;
        let hub = Hub::new(HubOptions::default())?;
        let stop = CancellationToken::new();
        let spec = Module {
            id: "one".into(),
            kind: "native_proof".into(),
            source_ref: source.into(),
            enabled: true,
        };
        let facade = Facade::prepare(
            &hub,
            &[Spec {
                module: spec.clone(),
                cadence: Cadence::default(),
                devices: BTreeMap::new(),
            }],
            stop.clone(),
        )?;
        let (mut link, mut native, broker) =
            transport::links(&bus, vec!["one".into()], mode).await?;
        for family in ["in", "res", "req", "val", "meta", "evt", "avail"] {
            link.subscribe(&format!("moli/v1/{family}/+")).await?;
        }
        link.subscribe("moli/v1/sys/$hub").await?;
        native.subscribe(&topic("cmd", "one")).await?;
        native.subscribe(&topic("control", "one")).await?;
        let publisher = native.publisher();
        let reader_stop = CancellationToken::new();
        let reader_cancel = reader_stop.clone();
        let (send, controls) = mpsc::channel(64);
        let reader = tokio::spawn(async move {
            loop {
                tokio::select! { biased;
                    ()=reader_cancel.cancelled()=>break,
                    packet=native.recv()=>{send.try_send(packet?).map_err(|_|anyhow::anyhow!("native control evidence overflow"))?;}
                }
            }
            native.flush_disconnect().await
        });
        let epoch = nonce()?;
        hub.driver_facade(&"one".into())
            .unwrap()
            .bind_schema(&epoch, "one", source)?;
        let owner = Owner::new(spec.clone(), &epoch);
        let receiver = hub.module_receiver(&"one".into(), &spec.kind, owner.commands.clone())?;
        let core_events = hub.hub_output(stop.clone())?;
        let hub_publisher = link.publisher();
        let (events, _) = broadcast::channel(64);
        let gateway = super::super::super::Gateway::new(
            hub_publisher.clone(),
            events,
            vec!["one".into()],
            stop.clone(),
        );
        let actor = Actor {
            owned_waiting: std::collections::VecDeque::new(),
            owned: core_events,
            hub: hub.clone(),
            link,
            owners: BTreeMap::from([("one".into(), owner)]),
            publisher: hub_publisher,
            pending: Arc::new(Mutex::new(BTreeMap::new())),
            gateway,
            endpoints: JoinSet::new(),
            requests: JoinSet::new(),
            rank: AtomicU64::new(0),
            sys_rank: AtomicU64::new(0),
            hub_epoch: epoch,
            last_beat: Instant::now(),
            stop: stop.clone(),
            link_live: true,
            closing: false,
            failed: false,
        };
        let mut system = bus.link(Role::Observer {
            session: "proof_system".into(),
            modules: vec!["one".into()],
        })?;
        system.subscribe_ready(&topic("sys", "$hub")).await?;
        let (_send, commands) = mpsc::channel(1);
        let context = crate::DriverCtx::new(hub, "one".into(), commands, stop);
        Ok(Self {
            fixture: Fixture {
                actor,
                bus,
                system,
                receiver,
                spec,
            },
            facade,
            context,
            publisher,
            controls,
            reader_stop,
            reader,
            broker,
        })
    }

    async fn transfer(&mut self) -> Result<()> {
        for frame in self.facade.frames_for_contract_test("one")? {
            let bytes = frame.encode()?;
            self.publisher.publish(&topic("in", "one"), &bytes)?;
            tokio::time::timeout(Duration::from_secs(2), async {
                loop {
                    let packet = self.fixture.actor.link.recv().await?;
                    let arrived = packet.topic == topic("in", "one") && packet.body == bytes;
                    self.fixture.actor.packet(packet);
                    if arrived {
                        return Ok::<_, anyhow::Error>(());
                    }
                }
            })
            .await??;
        }
        Ok(())
    }

    async fn receive_until(
        &mut self,
        observer: &mut crate::mqtt::ObserverSession,
        rows: &mut Vec<moli_courtier::Message>,
        ready: impl Fn(&[moli_courtier::Message]) -> bool,
    ) -> Result<()> {
        tokio::time::timeout(Duration::from_secs(2), async {
            while !ready(rows) {
                tokio::select! {
                    packet=self.fixture.actor.link.recv()=>self.fixture.actor.packet(packet?),
                    packet=observer.recv()=>rows.push(packet?),
                }
            }
            Ok::<_, anyhow::Error>(())
        })
        .await
        .with_context(|| {
            let received = rows
                .iter()
                .map(|row| (&row.topic, String::from_utf8_lossy(&row.body)))
                .collect::<Vec<_>>();
            format!("observer deadline; received={received:?}")
        })?
    }

    async fn close(self) -> Result<()> {
        self.reader_stop.cancel();
        self.reader.await??;
        let mut fixture = self.fixture;
        fixture.actor.link.flush_disconnect().await?;
        drop(fixture.actor);
        drop(fixture.system);
        drop(fixture.receiver);
        self.broker.collect()?;
        fixture.bus.stop()
    }
}

fn json_rows(rows: &[moli_courtier::Message], family: &str) -> Vec<serde_json::Value> {
    rows.iter()
        .filter(|row| row.topic.starts_with(&format!("moli/v1/{family}/")))
        .map(|row| serde_json::from_slice(&row.body).unwrap())
        .collect()
}

#[tokio::test]
async fn facade_snapshot_after_refused_value_repairs_present_without_readmission_or_new_contact() {
    for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
        let source = format!("proof_{}", nonce().unwrap());
        let (mut capture, mut traces) = Capture::start(
            std::slice::from_ref(&source),
            moli_modules::wire::MAX_POINTS,
        )
        .unwrap();
        let mut rig = Rig::start(mode, &source).await.unwrap();
        let result = exercise(&mut rig, &mut capture, &mut traces).await;
        if let Err(error) = &result {
            eprintln!("repair mode={mode:?} error={error:#}");
            assert!(capture.try_freeze());
            while let Some(event) = traces.recv().await {
                eprintln!("repair evidence={event:?}");
            }
        }
        rig.close().await.unwrap();
        result.unwrap();
    }
}

async fn exercise(
    rig: &mut Rig,
    capture: &mut Capture,
    traces: &mut mpsc::Receiver<ProbeEvent>,
) -> Result<()> {
    let device = Synthetic::new("one").device("device");
    let id = DeviceId::from("one:device");
    let point = PointId::new(&id, "on");
    let mut observer = rig
        .fixture
        .actor
        .gateway
        .open(crate::mqtt::ObserverContext {
            origin: Origin::Ui,
            actor: "Synthetic repair proof".into(),
            permit: crate::CommandPermit::new(|_| true),
        })?;
    rig.context.upsert_device(device);
    rig.context.set_state(&id, "on", Value::Bool(false));
    rig.context.set_state(&id, "color.x", Value::Float(0.5));
    rig.context.set_availability(&id, true);
    rig.context.pulse_state(&id, "press", Value::Null);
    rig.context.ready();
    rig.transfer().await?;
    while rig.fixture.actor.next_metadata().is_some() {
        rig.fixture.actor.step_metadata()?;
    }
    rig.transfer().await?;
    let mut rows = Vec::new();
    rig.receive_until(&mut observer, &mut rows, |rows| {
        json_rows(rows, "val")
            .iter()
            .any(|v| v["point"] == point.as_str() && v["value"] == false)
            && json_rows(rows, "evt").len() == 1
    })
    .await?;
    let before = rig.fixture.actor.rank.load(Ordering::Acquire);
    let healthy = rig.fixture.actor.publisher.clone();
    let pressure = Pressure::new(&rig.fixture.bus).await;
    rig.fixture.actor.publisher = pressure.publisher.clone();
    rig.context.set_state(&id, "on", Value::Bool(true));
    rig.transfer().await?;
    let refused_rank = rig.fixture.actor.rank.load(Ordering::Acquire);
    let present = rig.fixture.actor.hub.module_present(&point).unwrap();
    assert_eq!(
        present.0,
        Value::Bool(true),
        "independent producer reference"
    );
    assert_eq!(refused_rank, before + 1);
    assert_eq!(rig.fixture.actor.owners["one"].resync_attempts, 0);
    assert!(
        rig.fixture.actor.owners["one"]
            .active
            .load(Ordering::Acquire)
    );
    rig.fixture.actor.publisher = healthy;
    pressure.close().await;
    rig.fixture.actor.system("beat")?;
    rig.receive_until(&mut observer, &mut rows, |rows| {
        json_rows(rows, "sys")
            .iter()
            .any(|v| v["kind"] == "beat" && v["ranks"]["one"] == refused_rank)
    })
    .await?;
    assert!(
        !json_rows(&rows, "val")
            .iter()
            .any(|v| v["point"] == point.as_str() && v["value"] == true)
    );
    let request = nonce()?;
    let snapshot = Frame::Snapshot {
        v: 1,
        id: request.clone(),
        epoch: observer.epoch.clone(),
    };
    observer.publish(&observer.request_topic(), &snapshot.encode()?, false)?;
    rig.receive_until(&mut observer, &mut rows, |rows| {
        json_rows(rows, "res")
            .iter()
            .any(|v| v["request_id"] == request && v["status"] == "snapshot")
            && json_rows(rows, "val")
                .iter()
                .any(|v| v["point"] == point.as_str() && v["value"] == true)
    })
    .await?;
    assert!(capture.try_freeze());
    let mut recorded = Vec::new();
    while let Some(event) = traces.recv().await {
        recorded.push(event);
    }
    verify_repair(&recorded, &rows, &request, &present.1, &point, refused_rank);
    while let Ok(packet) = rig.controls.try_recv() {
        assert!(
            !packet.topic.starts_with("moli/v1/cmd/"),
            "snapshot replayed an order"
        );
    }
    assert_eq!(capture.losses(), 0);
    Ok(())
}

fn verify_repair(
    events: &[ProbeEvent],
    rows: &[moli_courtier::Message],
    request: &str,
    stamp: &super::super::super::Stamp,
    point: &PointId,
    refused_rank: u64,
) {
    assert!(events.iter().any(|event|matches!(event,ProbeEvent::Export{family,bytes,decision:moli_courtier::Publication::Refused,..} if family=="val"&&serde_json::from_slice::<serde_json::Value>(bytes).is_ok_and(|v|v["point"]==point.as_str()&&v["rank"]==refused_rank))));
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event,ProbeEvent::Business(b) if b.point==*point))
            .count(),
        2,
        "snapshot readmitted a value"
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event,ProbeEvent::Export{family,..} if family=="evt"))
            .count(),
        1,
        "snapshot replayed an occurrence"
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event,ProbeEvent::Export{family,..} if family=="cmd"))
            .count(),
        0,
        "snapshot replayed a command"
    );
    let before = events
        .iter()
        .find_map(|event| match event {
            ProbeEvent::Health(h) if h.request == request && h.phase == "before" => Some(h),
            _ => None,
        })
        .unwrap();
    let after = events
        .iter()
        .find_map(|event| match event {
            ProbeEvent::Health(h) if h.request == request && h.phase == "after" => Some(h),
            _ => None,
        })
        .unwrap();
    assert_eq!(before.contacts, after.contacts);
    assert_eq!(
        before.devices, after.devices,
        "snapshot rejuvenated monotone contact"
    );
    let repaired = json_rows(rows, "val")
        .into_iter()
        .find(|v| v["point"] == point.as_str() && v["value"] == true)
        .unwrap();
    assert_eq!(repaired["stamp"]["source_ms"], stamp.source_ms);
    assert_eq!(repaired["stamp"]["sequence"], stamp.sequence);
    assert_eq!(repaired["stamp"]["generation"], stamp.generation);
    assert!(repaired["rank"].as_u64().unwrap() > refused_rank);
}

#[path = "cache_read_tests.rs"]
mod cache_read_tests;
