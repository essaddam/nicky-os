use super::*;
use crate::HubOptions;
use moli_core::DeviceId;
use moli_courtier::{Link, MqttBus, Role};
use moli_modules::{ModuleContext, health::Cadence, wire::nonce};
use std::time::{Duration, Instant};

struct Fixture {
    hub: Hub,
    owner: Owner,
    publisher: LinkPublisher,
    link: ModuleLink,
    observer: Link,
    bus: MqttBus,
    module: ModuleContext,
    rank: AtomicU64,
}
impl Fixture {
    async fn new(cadence: Cadence) -> Self {
        let bus = MqttBus::start().unwrap();
        let link = ModuleLink::Local(bus.link(Role::Hub).unwrap());
        let publisher = link.publisher();
        let mut observer = bus
            .link(Role::Observer {
                session: "observer".into(),
                modules: vec!["one".into()],
            })
            .unwrap();
        observer
            .subscribe_ready(&topic("avail", "one"))
            .await
            .unwrap();
        observer
            .subscribe_ready(&topic("val", "one"))
            .await
            .unwrap();
        let spec = Module {
            id: "one".into(),
            kind: "synthetic".into(),
            enabled: true,
            source_ref: "test".into(),
        };
        let module = ModuleContext::new(spec.clone(), nonce().unwrap()).unwrap();
        let hub = Hub::new(HubOptions::default()).unwrap();
        let owner = Owner::new(spec.clone(), "test_epoch");
        let _ = hub
            .module_receiver(&InstanceId::from("one"), &spec.kind, owner.commands.clone())
            .unwrap();
        let mut fixture = Self {
            hub,
            owner,
            publisher,
            link,
            observer,
            bus,
            module,
            rank: AtomicU64::new(0),
        };
        let mut description = fixture.module.description().unwrap();
        let mut second = description.devices[0].clone();
        second.id = DeviceId::from("one:second");
        description.devices.push(second);
        description
            .health
            .devices
            .insert(description.devices[0].id.clone(), cadence);
        description.health.devices.insert(
            DeviceId::from("one:second"),
            Cadence {
                period_ms: Some(300_000),
                missed_reports: 0,
            },
        );
        let bytes = serde_json::to_vec(&description).unwrap();
        let total = u16::try_from(bytes.len().div_ceil(moli_modules::wire::CHUNK)).unwrap();
        for (index, part) in bytes.chunks(moli_modules::wire::CHUNK).enumerate() {
            fixture.apply(Frame::Describe {
                v: 1,
                module: "one".into(),
                generation: fixture.module.generation.clone(),
                catalogue: 1,
                index: u16::try_from(index).unwrap(),
                total,
                bytes: part.to_vec(),
            });
        }
        fixture
    }
    fn point(&self) -> PointId {
        PointId::new(&self.module.description().unwrap().devices[0].id, "on")
    }
    fn apply(&mut self, frame: Frame) {
        ingest::apply(
            &self.hub,
            &mut self.owner,
            frame,
            &self.publisher,
            &self.rank,
        )
        .unwrap();
    }
    fn tick(&mut self, now: Instant) {
        // Host contact is independent from the deliberately silent devices.
        self.owner.last_seen = now;
        health::tick(&self.hub, &mut self.owner, &self.publisher, &self.rank, now);
    }
    async fn readings(&mut self) {
        for frame in self.module.observations(0).await.unwrap() {
            self.apply(frame);
        }
    }
    async fn drain(&mut self) -> Vec<moli_courtier::Message> {
        let mut messages = Vec::new();
        while let Ok(message) =
            tokio::time::timeout(Duration::from_millis(20), self.observer.recv()).await
        {
            messages.push(message.unwrap());
        }
        messages
    }
    fn close(self) {
        drop(self.observer);
        drop(self.link);
        self.bus.stop().unwrap();
    }
}

#[tokio::test]
async fn slow_devices_use_their_cadence_and_expire_independently_at_the_exact_deadline() {
    let mut f = Fixture::new(Cadence {
        period_ms: Some(300_000),
        missed_reports: 2,
    })
    .await;
    let now = Instant::now();
    let point = f.point();
    health::report(&mut f.owner, &point, 1, now).unwrap();
    let second = PointId::from("one:second/on");
    health::report(&mut f.owner, &second, 1, now + Duration::from_secs(899)).unwrap();
    f.tick(now + Duration::from_secs(899));
    assert!(health::available(
        &f.owner,
        &point.split().unwrap().0,
        now + Duration::from_secs(899)
    ));
    f.tick(now + Duration::from_secs(900));
    assert!(!health::available(
        &f.owner,
        &point.split().unwrap().0,
        now + Duration::from_secs(900)
    ));
    assert!(health::available(
        &f.owner,
        &DeviceId::from("one:second"),
        now + Duration::from_secs(900)
    ));
    assert!(f.owner.active.load(Ordering::Acquire));
    let states = f
        .hub
        .snapshot()
        .devices
        .into_iter()
        .map(|device| (device.device.id.clone(), device.online))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(states[&point.split().unwrap().0], Some(false));
    assert_eq!(states[&DeviceId::from("one:second")], Some(true));
    let messages = f.drain().await;
    assert!(
        messages
            .iter()
            .any(|message| message.topic == topic("avail", "one")
                && serde_json::from_slice::<serde_json::Value>(&message.body).unwrap()["state"]
                    == "muet")
    );
    f.close();
}

#[tokio::test]
async fn cached_resync_and_host_seen_do_not_renew_device_contact_but_a_new_contact_restores_it() {
    let mut f = Fixture::new(Cadence {
        period_ms: Some(1000),
        missed_reports: 0,
    })
    .await;
    f.readings().await;
    let point = f.point();
    let original = f.hub.module_present(&point).unwrap();
    let start = Instant::now();
    f.tick(start);
    recovery::request(&f.hub, &mut f.owner, false, &f.publisher, &f.rank);
    let id = f.owner.resync.as_ref().unwrap().id.clone();
    for frame in f
        .module
        .resynchronize(id, false, moli_core::now_ms() + 2000)
        .await
        .unwrap()
    {
        f.apply(frame);
    }
    assert!(f.owner.resync.is_none());
    f.apply(f.module.seen());
    f.tick(start + Duration::from_millis(1001));
    assert!(!health::available(
        &f.owner,
        &point.split().unwrap().0,
        start + Duration::from_millis(1001)
    ));
    let unchanged = f.hub.module_present(&point).unwrap();
    assert_eq!(
        serde_json::to_value(&original.1).unwrap(),
        serde_json::to_value(&unchanged.1).unwrap()
    );
    let replay = Frame::Seen {
        v: 1,
        module: "one".into(),
        generation: f.module.generation.clone(),
        sequence: f.owner.sequence,
        points: vec![moli_modules::health::Contact {
            point: point.clone(),
            contact: 1,
        }],
    };
    f.apply(replay);
    assert!(!health::available(
        &f.owner,
        &point.split().unwrap().0,
        start + Duration::from_millis(1001)
    ));
    let stale = Frame::Seen {
        v: 1,
        module: "one".into(),
        generation: "old_generation".into(),
        sequence: f.owner.sequence,
        points: vec![moli_modules::health::Contact {
            point: point.clone(),
            contact: u64::MAX,
        }],
    };
    assert!(!ingest::current(&f.owner, &stale));
    let fresh = f
        .module
        .confirm_points(std::slice::from_ref(&point))
        .unwrap();
    f.apply(fresh);
    assert!(health::available(
        &f.owner,
        &point.split().unwrap().0,
        Instant::now()
    ));
    f.close();
}

#[tokio::test]
async fn loss_publishes_one_module_availability_and_preserves_values_and_stamps() {
    let mut f = Fixture::new(Cadence::default()).await;
    f.readings().await;
    f.tick(Instant::now());
    let point = f.point();
    let before = f.hub.module_present(&point).unwrap();
    f.drain().await;
    ingest::lost(&f.hub, &mut f.owner, &f.publisher, &f.rank);
    health::tick(&f.hub, &mut f.owner, &f.publisher, &f.rank, Instant::now());
    let messages = f.drain().await;
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].topic, topic("avail", "one"));
    let value: serde_json::Value = serde_json::from_slice(&messages[0].body).unwrap();
    assert_eq!(value["device"], serde_json::Value::Null);
    assert_eq!(value["state"], "hors_ligne");
    assert_eq!(value["hub_epoch"], "test_epoch");
    let after = f.hub.module_present(&point).unwrap();
    assert_eq!(before.0, after.0);
    assert_eq!(
        serde_json::to_value(before.1).unwrap(),
        serde_json::to_value(after.1).unwrap()
    );
    f.close();
}

#[tokio::test]
async fn host_deadline_uses_the_declared_period_separately_from_event_only_devices() {
    let mut f = Fixture::new(Cadence {
        period_ms: None,
        missed_reports: 0,
    })
    .await;
    f.readings().await;
    let start = Instant::now();
    f.owner.last_seen = start;
    health::tick(
        &f.hub,
        &mut f.owner,
        &f.publisher,
        &f.rank,
        start + Duration::from_secs(29),
    );
    assert!(!f.owner.terminal);
    health::tick(
        &f.hub,
        &mut f.owner,
        &f.publisher,
        &f.rank,
        start + Duration::from_secs(30),
    );
    assert!(f.owner.terminal);
    f.close();
}

#[tokio::test]
async fn real_contacts_during_resync_keep_their_reception_time_until_coherent_recovery() {
    for kind in ["seen", "occur", "observe", "observe_retry"] {
        let mut f = Fixture::new(Cadence {
            period_ms: Some(1000),
            missed_reports: 0,
        })
        .await;
        let point = f.point();
        let original = Instant::now()
            .checked_sub(Duration::from_millis(500))
            .unwrap();
        health::report(&mut f.owner, &point, 1, original).unwrap();
        recovery::request(&f.hub, &mut f.owner, false, &f.publisher, &f.rank);
        let mut id = f.owner.resync.as_ref().unwrap().id.clone();
        if kind == "occur" {
            f.apply(Frame::Occur {
                v: 1,
                module: "one".into(),
                generation: f.module.generation.clone(),
                catalogue: 1,
                sequence: 1,
                point: "one:device/press".into(),
                value: Value::Null,
                source_ms: 1,
            });
        } else if kind.starts_with("observe") {
            f.apply(Frame::Observe {
                v: 1,
                module: "one".into(),
                generation: f.module.generation.clone(),
                catalogue: 1,
                sequence: 1,
                point: point.clone(),
                value: Value::Bool(true),
                source_ms: 1,
                contact: 2,
                cached: false,
                pulse: false,
            });
        } else {
            f.apply(Frame::Seen {
                v: 1,
                module: "one".into(),
                generation: f.module.generation.clone(),
                sequence: 0,
                points: vec![moli_modules::health::Contact {
                    point: point.clone(),
                    contact: 2,
                }],
            });
        }
        let contact_received = Instant::now();
        assert!(!health::available(
            &f.owner,
            &point.split().unwrap().0,
            contact_received
        ));
        if kind == "observe_retry" {
            recovery::request(&f.hub, &mut f.owner, false, &f.publisher, &f.rank);
            id = f.owner.resync.as_ref().unwrap().id.clone();
        }
        // A newer cached contact can come from a lost Seen: it creates no
        // sequence hole and must not erase the live reading received earlier.
        let sequence = if kind == "seen" { 1 } else { 2 };
        f.apply(Frame::Observe {
            v: 1,
            module: "one".into(),
            generation: f.module.generation.clone(),
            catalogue: 1,
            sequence,
            point: point.clone(),
            value: Value::Bool(true),
            source_ms: 1,
            contact: if kind.starts_with("observe") { 3 } else { 1 },
            cached: true,
            pulse: false,
        });
        f.apply(Frame::Synced {
            v: 1,
            module: "one".into(),
            generation: f.module.generation.clone(),
            id,
            first: sequence,
            last: sequence,
        });
        f.tick(original + Duration::from_millis(1000));
        assert!(
            health::available(
                &f.owner,
                &point.split().unwrap().0,
                original + Duration::from_millis(1000)
            ),
            "a live contact during resync renews the device deadline"
        );
        f.tick(contact_received + Duration::from_millis(1001));
        assert!(!health::available(
            &f.owner,
            &point.split().unwrap().0,
            contact_received + Duration::from_millis(1001)
        ));
        f.close();
    }
}

#[path = "facade_contract_tests.rs"]
mod facade_contract;
