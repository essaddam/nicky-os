use super::*;
use crate::{CommandError, Hub, HubOptions};
use moli_core::{InstanceId, Origin, PointId, Value};
use moli_courtier::{Credentials, Link, MqttBus, Peer, Role};
use moli_modules::{
    ModuleContext, ModuleLink,
    plan::Module,
    wire::{nonce, topic},
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, atomic::AtomicU64},
    time::{Duration, Instant},
};
use tokio::{
    sync::{broadcast, mpsc},
    task::JoinSet,
};
use tokio_util::sync::CancellationToken;

struct Fixture {
    actor: Actor,
    bus: MqttBus,
    system: Link,
    receiver: mpsc::Receiver<crate::CommandRequest>,
    spec: Module,
}
impl Fixture {
    async fn new() -> Self {
        Self::with_kind("synthetic").await
    }
    async fn with_kind(kind: &str) -> Self {
        let bus = MqttBus::start().unwrap();
        let hub = Hub::new(HubOptions {
            guard: crate::guard::GuardPolicy {
                protect_unassigned: false,
                ..Default::default()
            },
            ..Default::default()
        })
        .unwrap();
        let link = ModuleLink::Local(bus.link(Role::Hub).unwrap());
        let publisher = link.publisher();
        let stop = CancellationToken::new();
        let (events, _) = broadcast::channel(64);
        let gateway =
            super::super::Gateway::new(publisher.clone(), events, vec!["one".into()], stop.clone());
        let spec = Module {
            id: "one".into(),
            kind: kind.into(),
            enabled: true,
            source_ref: "synthetic".into(),
        };
        let hub_epoch = nonce().unwrap();
        let owner = Owner::new(spec.clone(), &hub_epoch);
        let receiver = hub
            .module_receiver(&InstanceId::from("one"), &spec.kind, owner.commands.clone())
            .unwrap();
        let core_events = hub.hub_output(stop.clone()).unwrap();
        let actor = Actor {
            owned_waiting: std::collections::VecDeque::new(),
            owned: core_events,
            hub,
            link,
            owners: BTreeMap::from([("one".into(), owner)]),
            publisher,
            pending: Arc::new(Mutex::new(BTreeMap::new())),
            gateway,
            endpoints: JoinSet::new(),
            requests: JoinSet::new(),
            rank: AtomicU64::new(0),
            sys_rank: AtomicU64::new(0),
            hub_epoch,
            last_beat: Instant::now(),
            stop,
            link_live: true,
            closing: false,
            failed: false,
        };
        let mut system = bus
            .link(Role::Observer {
                session: "observer".into(),
                modules: vec!["one".into()],
            })
            .unwrap();
        system.subscribe_ready(&topic("sys", "$hub")).await.unwrap();
        Self {
            actor,
            bus,
            system,
            receiver,
            spec,
        }
    }
    fn apply(&mut self, frame: Frame) {
        super::super::ingest::apply(
            &self.actor.hub,
            self.actor.owners.get_mut("one").unwrap(),
            frame,
            &self.actor.publisher,
            &self.actor.rank,
        )
        .unwrap();
    }
}

#[tokio::test]
async fn output_refusal_preserves_ingress_and_does_not_spend_source_recovery_attempts() {
    for kind in ["synthetic", "ariston"] {
        let mut fixture = Fixture::with_kind(kind).await;
        let mut module = ModuleContext::new(fixture.spec.clone(), nonce().unwrap()).unwrap();
        for frame in module.declarations().unwrap() {
            fixture.apply(frame);
        }
        while fixture.actor.next_metadata().is_some() {
            fixture.actor.step_metadata().unwrap();
        }
        let pressure = Pressure::new(&fixture.bus).await;
        assert!(
            pressure
                .publisher
                .publish(&topic("sys", "$hub"), b"full")
                .is_err()
        );
        fixture.actor.publisher = pressure.publisher.clone();
        let frame = module
            .observations(0)
            .await
            .unwrap()
            .into_iter()
            .find(|frame| matches!(frame, Frame::Observe { .. }))
            .unwrap();
        let Frame::Observe {
            point, sequence, ..
        } = &frame
        else {
            unreachable!()
        };
        let point = point.clone();
        let sequence = *sequence;
        fixture.actor.packet(moli_courtier::Message {
            topic: topic("in", "one"),
            body: frame.encode().unwrap(),
        });
        let owner = &fixture.actor.owners["one"];
        let attempts = owner.resync_attempts;
        let active = owner.active.load(Ordering::Acquire);
        let admitted = fixture.actor.hub.module_present(&point).is_some();
        let admitted_sequence = owner.sequence;
        pressure.close().await;
        drop(fixture.system);
        drop(fixture.actor);
        drop(fixture.receiver);
        fixture.bus.stop().unwrap();
        assert!(admitted, "the source observation was already admitted");
        assert_eq!(admitted_sequence, sequence);
        assert_eq!(
            attempts, 0,
            "a refused official output is not a source repair"
        );
        assert!(active);
    }
}

#[path = "facade_repair_tests.rs"]
mod facade_repair_tests;
#[path = "output_pressure_tests.rs"]
mod output_pressure_tests;

struct Pressure {
    publisher: super::super::LinkPublisher,
    link: ModuleLink,
    stop: CancellationToken,
    server: tokio::task::JoinHandle<anyhow::Result<()>>,
}
impl Pressure {
    async fn new(bus: &MqttBus) -> Self {
        Self::filled(bus, moli_courtier::CAPACITY).await
    }
    async fn filled(bus: &MqttBus, occupied: usize) -> Self {
        assert!(occupied <= moli_courtier::CAPACITY);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let credentials = Credentials {
            client_id: "pressure".into(),
            token: nonce().unwrap(),
        };
        let peers = vec![Peer {
            credentials: credentials.clone(),
            role: Role::Hub,
            generation: "pressure".into(),
        }];
        let stop = CancellationToken::new();
        let server = tokio::spawn(moli_courtier::serve_tcp(
            listener,
            bus.clone(),
            peers,
            stop.clone(),
        ));
        let link = ModuleLink::remote(port, &credentials, Role::Hub)
            .await
            .unwrap();
        let publisher = link.publisher();
        for _ in 0..occupied {
            publisher.publish(&topic("sys", "$hub"), b"queued").unwrap();
        }
        Self {
            publisher,
            link,
            stop,
            server,
        }
    }
    async fn close(self) {
        drop(self.link);
        self.stop.cancel();
        self.server.await.unwrap().unwrap();
    }
}

#[tokio::test]
async fn a_new_description_cannot_reopen_orders_until_the_old_loss_witness_is_admitted() {
    let mut fixture = Fixture::new().await;
    let generation = nonce().unwrap();
    fixture.actor.packet(moli_courtier::Message {
        topic: topic("in", "one"),
        body: Frame::Occur {
            v: 1,
            module: "one".into(),
            generation: generation.clone(),
            catalogue: 1,
            sequence: 1,
            point: PointId::from("one:device/press"),
            value: Value::Null,
            source_ms: moli_core::now_ms(),
        }
        .encode()
        .unwrap(),
    });
    let healthy = fixture.actor.publisher.clone();
    let pressure = Pressure::new(&fixture.bus).await;
    fixture.actor.publisher = pressure.publisher.clone();
    fixture.actor.packet(moli_courtier::Message {
        topic: topic("in", "one"),
        body: Frame::Lost {
            v: 1,
            module: "one".into(),
            generation: generation.clone(),
        }
        .encode()
        .unwrap(),
    });
    assert!(!fixture.actor.owners["one"].discontinuities.is_empty());
    fixture.actor.publisher = healthy;
    let mut next = ModuleContext::new(fixture.spec.clone(), nonce().unwrap()).unwrap();
    for frame in next.declarations().unwrap() {
        fixture.apply(frame);
    }
    for frame in next.observations(0).await.unwrap() {
        fixture.apply(frame);
    }
    assert!(!fixture.actor.owners["one"].active.load(Ordering::Acquire));
    let point = PointId::from("one:device/on");
    let blocked = tokio::time::timeout(
        Duration::from_millis(100),
        fixture
            .actor
            .hub
            .command(&point, Value::Bool(true), Origin::Ui, None),
    )
    .await
    .unwrap();
    assert!(blocked.is_err());
    assert!(fixture.receiver.try_recv().is_err());
    flush(&mut fixture.actor);
    assert!(fixture.actor.owners["one"].active.load(Ordering::Acquire));
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let packet = fixture.system.recv().await.unwrap();
            let body: serde_json::Value = serde_json::from_slice(&packet.body).unwrap();
            if body["discontinuity"]["generation"] == generation {
                break;
            }
        }
    })
    .await
    .unwrap();
    let hub = fixture.actor.hub.clone();
    let accepted = tokio::spawn(async move {
        hub.command(&point, Value::Bool(true), Origin::Ui, None)
            .await
    });
    let command = tokio::time::timeout(Duration::from_secs(1), fixture.receiver.recv())
        .await
        .unwrap()
        .unwrap();
    command.reply_result(Err(CommandError::DriverUnavailable));
    accepted.await.unwrap().unwrap_err();
    pressure.close().await;
    drop(fixture.actor);
    drop(fixture.system);
    fixture.bus.stop().unwrap();
}

#[path = "meta_interleave_tests.rs"]
mod meta_interleave_tests;

#[path = "meta_delivery_tests.rs"]
mod meta_delivery_tests;
