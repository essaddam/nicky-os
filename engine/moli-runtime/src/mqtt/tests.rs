//! New vertical contracts using the production broker, fixture codec and Hub.
use super::*;
use crate::{CommandPermit, HubOptions};
use moli_core::{Origin, PointId, Value};
use moli_modules::{
    ModuleContext,
    plan::Module,
    wire::{Frame, nonce, topic},
};
use std::time::Duration;
struct Rig {
    hub: Hub,
    bus: moli_courtier::MqttBus,
    gateway: Gateway,
    source: ModuleLink,
    module: ModuleContext,
    stop: CancellationToken,
    task: JoinHandle<Result<()>>,
}

#[tokio::test]
async fn v7_health_wall_dates_do_not_reject_contacts() {
    let mut rig = Rig::new(false).await;
    let point = rig.point("temperature");
    let mut accepted = true;
    for source in [u64::MAX - 1, 1] {
        let frames = rig.module.observations(0).await.unwrap();
        let mut target = 0;
        for mut frame in frames {
            if let Frame::Observe {
                source_ms,
                sequence,
                point: id,
                ..
            } = &mut frame
            {
                *source_ms = source;
                if *id == point {
                    target = *sequence;
                }
            }
            rig.source
                .publish(&topic("in", "fixture_one"), &frame.encode().unwrap())
                .unwrap();
        }
        accepted &=
            tokio::time::timeout(Duration::from_millis(200), async {
                loop {
                    if rig.hub.module_present(&point).is_some_and(|(_, stamp)| {
                        stamp.sequence == target && stamp.source_ms == source
                    }) {
                        break;
                    }
                    tokio::task::yield_now().await;
                }
            })
            .await
            .is_ok();
    }
    let active = rig.gateway.owners().iter().all(|owner| owner.available);
    rig.close().await;
    assert!(
        accepted,
        "wall dates must never reject an authenticated new contact"
    );
    assert!(active);
}
impl Rig {
    async fn new(protected: bool) -> Self {
        let mut rig = Self::unseeded(protected).await;
        rig.declare().await;
        rig.observe(0).await;
        rig
    }
    async fn unseeded(protected: bool) -> Self {
        let bus = moli_courtier::MqttBus::start().unwrap();
        let stop = CancellationToken::new();
        let hub = Hub::new(HubOptions {
            guard: crate::guard::GuardPolicy {
                protect_unassigned: protected,
                ..Default::default()
            },
            ..Default::default()
        })
        .unwrap();
        let spec = Module {
            id: "fixture_one".into(),
            kind: "ariston".into(),
            enabled: true,
            source_ref: "source_one".into(),
        };
        let module = ModuleContext::new(spec.clone(), nonce().unwrap()).unwrap();
        let link = ModuleLink::Local(bus.link(moli_courtier::Role::Hub).unwrap());
        let (gateway, task) = HubMqtt::start(hub.clone(), link, vec![spec], stop.clone())
            .await
            .unwrap();
        let mut source = ModuleLink::Local(
            bus.link(moli_courtier::Role::Module {
                ids: vec!["fixture_one".into()],
            })
            .unwrap(),
        );
        source
            .subscribe(&topic("cmd", "fixture_one"))
            .await
            .unwrap();
        source
            .subscribe(&topic("control", "fixture_one"))
            .await
            .unwrap();
        Self {
            hub,
            bus,
            gateway,
            source,
            module,
            stop,
            task,
        }
    }
    fn point(&self, key: &str) -> PointId {
        PointId::new(&self.module.description().unwrap().devices[0].id, key)
    }
    async fn declare(&mut self) {
        for frame in self.module.declarations().unwrap() {
            self.source
                .publish(&topic("in", "fixture_one"), &frame.encode().unwrap())
                .unwrap();
            tokio::task::yield_now().await;
        }
    }
    async fn observe(&mut self, step: u64) {
        let mut expected = Vec::new();
        for frame in self.module.observations(step).await.unwrap() {
            if let Frame::Observe {
                point,
                value,
                sequence,
                ..
            } = &frame
            {
                expected.push((point.clone(), value.clone(), *sequence));
            }
            self.source
                .publish(&topic("in", "fixture_one"), &frame.encode().unwrap())
                .unwrap();
            tokio::task::yield_now().await;
        }
        tokio::time::timeout(Duration::from_secs(2), async {
            for (point, _, sequence) in expected {
                loop {
                    if self.hub.module_present(&point).is_some_and(|(_, stamp)| {
                        stamp.sequence == sequence && stamp.generation == self.module.generation
                    }) {
                        break;
                    }
                    tokio::task::yield_now().await;
                }
            }
        })
        .await
        .unwrap();
    }
    fn session(&self, origin: Origin, permit: CommandPermit) -> ObserverSession {
        self.gateway
            .open(ObserverContext {
                origin,
                actor: "synthetic".into(),
                permit,
            })
            .unwrap()
    }
    fn request(&self, session: &ObserverSession, id: &str) -> Frame {
        Frame::Request {
            v: 1,
            epoch: session.epoch.clone(),
            id: id.into(),
            point: self.point("on"),
            value: Value::Bool(false),
            generation: self.module.generation.clone(),
            catalogue: 1,
        }
    }
    async fn collect(mut self) -> bool {
        let lost = Frame::Lost {
            v: 1,
            module: self.module.spec.id.clone(),
            generation: self.module.generation.clone(),
        };
        let _ = self
            .source
            .publish(&topic("in", &self.module.spec.id), &lost.encode().unwrap());
        if matches!(self.source, ModuleLink::Tcp { .. }) {
            let _ = tokio::time::timeout(Duration::from_millis(10), self.source.recv()).await;
        }
        self.stop.cancel();
        let (late, collected) =
            match tokio::time::timeout(Duration::from_secs(7), &mut self.task).await {
                Ok(result) => (false, result),
                Err(_) => (true, self.task.await),
            };
        let stopped = self.bus.stop();
        !late && matches!(collected, Ok(Ok(()))) && stopped.is_ok()
    }
    async fn close(self) {
        let collected = self.collect().await;
        assert!(collected, "transport must be harvested successfully");
    }
}
async fn reply(session: &mut ObserverSession, id: &str) -> serde_json::Value {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let message = session.recv().await.unwrap();
            if message.topic.starts_with("moli/v1/res/") {
                let value: serde_json::Value = serde_json::from_slice(&message.body).unwrap();
                if value["request_id"] == id {
                    return value;
                }
            }
        }
    })
    .await
    .unwrap()
}
#[tokio::test]
async fn v7_t01_t02_official_hub_ram_and_mqtt_repeat_have_one_value_and_stamps() {
    let mut rig = Rig::new(false).await;
    let point = rig.point("temperature");
    let (value, before) = rig.hub.module_present(&point).unwrap();
    let mut session = rig.session(Origin::Ui, CommandPermit::new(|_| true));
    // RAM admission can precede schema export; start this live-repeat witness
    // after an actual completed bootstrap, without adding a timing assumption.
    let bootstrap = Frame::Snapshot {
        v: 1,
        epoch: session.epoch.clone(),
        id: "bootstrap".into(),
    };
    session
        .publish(
            &session.request_topic(),
            &bootstrap.encode().unwrap(),
            false,
        )
        .unwrap();
    assert_eq!(reply(&mut session, "bootstrap").await["status"], "snapshot");
    rig.observe(0).await;
    let (again, after) = rig.hub.module_present(&point).unwrap();
    let received = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let message = session.recv().await.unwrap();
            if message.topic.starts_with("moli/v1/val/") {
                let official: serde_json::Value = serde_json::from_slice(&message.body).unwrap();
                if official["point"] == point.as_str() {
                    return official;
                }
            }
        }
    })
    .await
    .unwrap();
    rig.close().await;
    assert_eq!(again, value);
    assert_eq!(after.changed_ms, before.changed_ms);
    assert!(after.received_ms >= before.received_ms);
    assert_eq!(received["value"], serde_json::to_value(value).unwrap());
    assert_eq!(after.quality, "simulated");
}
#[tokio::test]
async fn v7_t03_guarded_request_has_one_encoder_call_and_no_command_echo() {
    let mut rig = Rig::new(false).await;
    let before = rig.hub.state(&rig.point("on")).unwrap().value;
    let mut session = rig.session(Origin::Ui, CommandPermit::new(|_| true));
    let frame = rig.request(&session, "one");
    session
        .publish(&session.request_topic(), &frame.encode().unwrap(), false)
        .unwrap();
    let packet = tokio::time::timeout(Duration::from_secs(2), rig.source.recv())
        .await
        .unwrap()
        .unwrap();
    let command = Frame::decode(&packet.body).unwrap();
    let result = rig.module.accept(command.clone()).await.unwrap().unwrap();
    assert!(rig.module.accept(command).await.is_err());
    rig.source
        .publish(&topic("res", "fixture_one"), &result.encode().unwrap())
        .unwrap();
    let outcome = reply(&mut session, "one").await;
    let encoded = rig.module.encoded;
    let after = rig.hub.state(&rig.point("on")).unwrap().value;
    rig.close().await;
    assert_eq!(encoded, 1);
    assert_eq!(outcome["status"], "non_envoye");
    assert_eq!(outcome["reason"], "simulation");
    assert_eq!(outcome["state_confirmed"], false);
    assert!(outcome.get("native").is_none());
    assert_eq!(after, before);
}
#[tokio::test]
async fn v7_t05_protected_approval_retains_the_live_permit() {
    let mut rig = Rig::new(true).await;
    let allowed = Arc::new(AtomicBool::new(true));
    let permit = allowed.clone();
    let mut session = rig.session(
        Origin::Api,
        CommandPermit::new(move |_| permit.load(Ordering::Acquire)),
    );
    session
        .publish(
            &session.request_topic(),
            &rig.request(&session, "guarded").encode().unwrap(),
            false,
        )
        .unwrap();
    let held = reply(&mut session, "guarded").await;
    let before = tokio::time::timeout(Duration::from_millis(50), rig.source.recv()).await;
    allowed.store(false, Ordering::Release);
    let outcome = rig
        .hub
        .resolve_approval(
            held["approval"].as_u64().unwrap(),
            &rig.point("on"),
            true,
            Origin::Ui,
            Some("synthetic owner".into()),
        )
        .await;
    let after = tokio::time::timeout(Duration::from_millis(50), rig.source.recv()).await;
    let encoded = rig.module.encoded;
    rig.close().await;
    assert_eq!(held["status"], "retenue");
    assert!(before.is_err() && after.is_err());
    assert!(outcome.is_err());
    assert_eq!(encoded, 0);
}
#[tokio::test]
async fn v7_t07_t11_loss_marks_only_the_owned_points_unavailable_without_refresh() {
    let mut rig = Rig::new(false).await;
    let point = rig.point("temperature");
    let (value, stamp) = rig.hub.module_present(&point).unwrap();
    let frame = Frame::Lost {
        v: 1,
        module: "fixture_one".into(),
        generation: rig.module.generation.clone(),
    };
    rig.source
        .publish(&topic("in", "fixture_one"), &frame.encode().unwrap())
        .unwrap();
    let lost = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let present = rig.hub.module_present(&point).unwrap();
            if rig
                .gateway
                .owners()
                .iter()
                .any(|owner| owner.state == "perdu")
            {
                break present;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let old = rig.module.observations(1).await.unwrap();
    for frame in old {
        rig.source
            .publish(&topic("in", "fixture_one"), &frame.encode().unwrap())
            .unwrap();
    }
    rig.close().await;
    assert_eq!(lost.0, value);
    assert_eq!(lost.1.received_ms, stamp.received_ms);
    assert_eq!(lost.1.quality, stamp.quality);
}
#[tokio::test]
async fn v7_t08_catalogue_wait_is_bounded_and_old_incarnation_cannot_halt_current() {
    let mut rig = Rig::new(false).await;
    let point = rig.point("temperature");
    let before = rig.hub.module_present(&point).unwrap();
    let old = Frame::Observe {
        v: 1,
        module: "fixture_one".into(),
        generation: "old_generation".into(),
        catalogue: 1,
        sequence: 999,
        contact: 999,
        cached: false,
        pulse: false,
        point: point.clone(),
        value: Value::Float(999.0),
        source_ms: moli_core::now_ms(),
    };
    rig.source
        .publish(&topic("in", "fixture_one"), &old.encode().unwrap())
        .unwrap();
    rig.observe(1).await;
    let after = rig.hub.module_present(&point).unwrap();
    rig.close().await;
    assert_ne!(after.0, Value::Float(999.0));
    assert_ne!(after.1.quality, "unavailable");
    assert!(after.1.sequence > before.1.sequence);
}
#[tokio::test]
async fn v7_t12_observer_bound_refuses_admission_without_growth() {
    let rig = Rig::new(false).await;
    let mut sessions = Vec::new();
    for _ in 0..32 {
        sessions.push(rig.session(Origin::Ui, CommandPermit::new(|_| true)));
    }
    assert!(
        rig.gateway
            .open(ObserverContext {
                origin: Origin::Ui,
                actor: "synthetic".into(),
                permit: CommandPermit::new(|_| true)
            })
            .is_err()
    );
    drop(sessions);
    rig.close().await;
}
#[tokio::test]
async fn v7_t14_owned_business_file_is_not_cancelled_by_module_shutdown() {
    use crate::state_file::{StateFile, WritePhase};
    use tokio::sync::Notify;
    let rig = Rig::new(false).await;
    let dir = std::env::temp_dir().join(format!("moli-v7-write-{}", nonce().unwrap()));
    std::fs::create_dir(&dir).unwrap();
    let entered = Arc::new(Notify::new());
    let resume = Arc::new(Notify::new());
    let mut file = StateFile::new(Some(dir.join("business.json")), 1024);
    file.pause_at(WritePhase::BeforeRename, entered.clone(), resume.clone());
    let mut write =
        tokio::spawn(async move { file.write(&serde_json::json!({"committed":1})).await });
    let admission = tokio::time::timeout(Duration::from_secs(2), entered.notified()).await;
    rig.stop.cancel();
    let probe = tokio::time::timeout(Duration::from_millis(50), &mut write).await;
    // notify_one stores a permit even when admission was late. No assertion
    // or unwrap may bypass release and collection of this admitted writer.
    resume.notify_one();
    let (pending, written) = match probe {
        Ok(result) => (false, result),
        Err(_) => (true, write.await),
    };
    let transport_collected = rig.collect().await;
    let data = std::fs::read(dir.join("business.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
    let complete = admission.is_ok()
        && pending
        && matches!(&written, Ok(Ok(())))
        && transport_collected
        && data.as_ref().is_some_and(|value| value["committed"] == 1);
    let removed = if complete {
        std::fs::remove_dir_all(&dir)
    } else {
        eprintln!(
            "incomplete synthetic write artifacts retained: {}",
            dir.display()
        );
        Ok(())
    };
    assert!(
        admission.is_ok(),
        "writer did not reach admission before diagnostic deadline"
    );
    assert!(
        pending,
        "admitted work must remain owned while its barrier is closed"
    );
    assert!(
        matches!(written, Ok(Ok(()))),
        "writer must be collected before assertions"
    );
    assert!(
        transport_collected,
        "transport must be collected before assertions"
    );
    assert_eq!(data.unwrap()["committed"], 1);
    assert!(removed.is_ok());
}

#[tokio::test]
async fn v7_t02_null_is_unknown_and_source_age_does_not_suspend_the_module() {
    let mut rig = Rig::new(false).await;
    let point = rig.point("temperature");
    let mut frames = rig.module.observations(0).await.unwrap();
    for frame in &mut frames {
        if let Frame::Observe {
            point: id, value, ..
        } = frame
            && *id == point
        {
            *value = Value::Null;
        }
    }
    for frame in frames {
        rig.source
            .publish(&topic("in", "fixture_one"), &frame.encode().unwrap())
            .unwrap();
    }
    let unknown = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let present = rig.hub.module_present(&point).unwrap();
            if present.0 == Value::Null {
                break present;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    for mut frame in rig.module.observations(1).await.unwrap() {
        if let Frame::Observe { source_ms, .. } = &mut frame {
            *source_ms = moli_core::now_ms().saturating_sub(4000);
        }
        rig.source
            .publish(&topic("in", "fixture_one"), &frame.encode().unwrap())
            .unwrap();
    }
    let received = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let present = rig.hub.module_present(&point).unwrap();
            if present.1.sequence > unknown.1.sequence {
                break present;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let active = rig.gateway.owners().iter().all(|owner| owner.available);
    rig.close().await;
    assert_eq!(unknown.0, Value::Null);
    assert_eq!(unknown.1.quality, "unknown");
    assert_ne!(received.0, Value::Null);
    assert!(active);
}
#[tokio::test]
async fn v7_t07_new_incarnation_rejects_a_pre_restart_request() {
    let mut rig = Rig::new(false).await;
    let mut session = rig.session(Origin::Ui, CommandPermit::new(|_| true));
    let retained = rig.request(&session, "old_request");
    let lost = Frame::Lost {
        v: 1,
        module: "fixture_one".into(),
        generation: rig.module.generation.clone(),
    };
    rig.source
        .publish(&topic("in", "fixture_one"), &lost.encode().unwrap())
        .unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while !rig
            .gateway
            .owners()
            .iter()
            .any(|owner| owner.state == "perdu")
        {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    rig.module = ModuleContext::new(rig.module.spec.clone(), nonce().unwrap()).unwrap();
    rig.declare().await;
    rig.observe(0).await;
    session
        .publish(&session.request_topic(), &retained.encode().unwrap(), false)
        .unwrap();
    let result = reply(&mut session, "old_request").await;
    let no_command = tokio::time::timeout(Duration::from_millis(50), rig.source.recv())
        .await
        .is_err();
    let encoded = rig.module.encoded;
    rig.close().await;
    assert_eq!(result["status"], "refuse");
    assert!(no_command);
    assert_eq!(encoded, 0);
}
#[tokio::test]
async fn v7_t08_observations_wait_for_the_matching_catalogue_with_a_fixed_bound() {
    let mut rig = Rig::unseeded(false).await;
    let frames = rig.module.observations(0).await.unwrap();
    let point = rig.point("on");
    for frame in frames.iter().take(2) {
        rig.source
            .publish(&topic("in", "fixture_one"), &frame.encode().unwrap())
            .unwrap();
    }
    assert!(
        rig.hub.state(&point).is_none(),
        "unassociated enum/value is not official"
    );
    rig.declare().await;
    for frame in frames.iter().skip(2) {
        rig.source
            .publish(&topic("in", "fixture_one"), &frame.encode().unwrap())
            .unwrap();
    }
    let generation = rig.module.generation.clone();
    let settled = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Some((value, stamp)) = rig.hub.module_present(&point)
                && stamp.generation == generation
            {
                return (value, stamp);
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    rig.close().await;
    assert_eq!(settled.1.catalogue, 1);
    assert_ne!(settled.1.quality, "unavailable");
    let mut bounded = Rig::unseeded(false).await;
    for frame in bounded
        .module
        .observations(0)
        .await
        .unwrap()
        .into_iter()
        .take(9)
    {
        bounded
            .source
            .publish(&topic("in", "fixture_one"), &frame.encode().unwrap())
            .unwrap();
    }
    bounded.declare().await;
    let point = bounded.point("on");
    let current = tokio::time::timeout(Duration::from_millis(50), async {
        loop {
            if bounded.hub.module_present(&point).is_some() {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await;
    bounded.close().await;
    assert!(
        current.is_err(),
        "overflow is not silently promoted after description"
    );
}

#[path = "module_api_tests.rs"]
mod module_api;

#[path = "transition_tests.rs"]
mod transitions;

#[path = "service_command_tests.rs"]
mod service_commands;
