use super::*;
use crate::{
    BoxFuture, Driver, DriverCtx, HubOptions,
    mqtt::{Gateway, HubMqtt, ObserverContext},
    spawn_driver,
};
use moli_core::{Access, Event as OfficialEvent, Kind, Origin, PointSpec, Semantic};
use std::time::Duration;
use tokio::sync::mpsc;

#[tokio::test]
async fn legacy_counter_initialization_keeps_one_business_admission_and_export() {
    let hub = Hub::new(HubOptions::default()).unwrap();
    let stop = CancellationToken::new();
    let spec = Spec {
        module: Module {
            id: "native".into(),
            kind: "helpers".into(),
            source_ref: "native".into(),
            enabled: true,
        },
        cadence: Cadence::default(),
        devices: BTreeMap::new(),
    };
    let facade = Facade::prepare(&hub, &[spec], stop.clone()).unwrap();
    let mut output = hub.hub_output(stop.clone()).unwrap();
    let mut equipment = device(&"native".into());
    let counter = moli_core::CounterSpec {
        initial: 7,
        step: 1,
        min: 0,
        max: 99,
    };
    equipment.points = vec![PointSpec {
        key: "value".into(),
        label: "Counter".into(),
        kind: Kind::Counter { spec: counter },
        unit: None,
        semantic: Semantic::Other,
        access: Access {
            read: true,
            write: false,
        },
    }];
    hub.upsert_device(equipment.clone());
    hub.module_install(&"native".into(), &[equipment.clone()])
        .unwrap();
    let mut events = hub.subscribe();
    hub.initialize_counter(&equipment.id, counter)
        .await
        .unwrap();
    assert_eq!(
        hub.state(&PointId::new(&equipment.id, "value"))
            .map(|s| s.value),
        Some(Value::Int(7)),
        "the business owner must admit its own counter projection"
    );
    let exported = output.try_recv().expect("one Hub-owned export");
    assert!(matches!(
        exported.event,
        OfficialEvent::State {
            value: Value::Int(7),
            ..
        }
    ));
    assert_eq!(exported.spec.unwrap().kind, Kind::Counter { spec: counter });
    assert!(output.try_recv().is_err());
    assert_eq!(
        std::iter::from_fn(|| events.try_recv().ok())
            .filter(|e| matches!(e, OfficialEvent::State { .. }))
            .count(),
        1
    );
    assert_eq!(hub.device(&equipment.id).unwrap().online, Some(false));
    hub.module_install(&"native".into(), std::slice::from_ref(&equipment))
        .unwrap();
    assert_eq!(
        hub.state(&PointId::new(&equipment.id, "value"))
            .map(|s| s.value),
        Some(Value::Int(7)),
        "an unchanged catalogue must retain the live business projection"
    );
    assert!(
        !std::iter::from_fn(|| events.try_recv().ok())
            .any(|e| matches!(e, OfficialEvent::State { .. }))
    );
    equipment.points[0].kind = Kind::Counter {
        spec: moli_core::CounterSpec { max: 88, ..counter },
    };
    hub.module_install(&"native".into(), std::slice::from_ref(&equipment))
        .unwrap();
    assert!(hub.state(&PointId::new(&equipment.id, "value")).is_none());
    stop.cancel();
    drop(facade);
}

fn device(instance: &InstanceId) -> Device {
    let points = [
        ("on", Kind::Binary),
        ("native/key", Kind::Binary),
        ("press", Kind::Button),
    ]
    .into_iter()
    .map(|(key, kind)| PointSpec {
        key: key.into(),
        label: key.into(),
        kind,
        unit: None,
        semantic: Semantic::OnOff,
        access: Access {
            read: true,
            write: true,
        },
    })
    .collect();
    Device {
        id: DeviceId::new(instance, "device"),
        instance: instance.clone(),
        native_name: "Synthetic device".into(),
        manufacturer: None,
        model: None,
        description: None,
        native_room: None,
        members: vec![],
        points,
    }
}

#[derive(Clone)]
struct Hold {
    after_send: bool,
    early_reply: bool,
    release: Arc<tokio::sync::Semaphore>,
}

struct Native {
    hold: Option<Hold>,
    restore: bool,
    emissions: Arc<std::sync::atomic::AtomicUsize>,
    issued: mpsc::Sender<(String, crate::CommandMetadata)>,
    outcome: Issue,
}
impl Driver for Native {
    fn kind(&self) -> &'static str {
        "native_fixture"
    }
    fn shutdown_grace(&self) -> Option<Duration> {
        self.hold.as_ref().map(|_| Duration::from_secs(1))
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let device = device(ctx.instance());
            ctx.upsert_device(device.clone());
            for key in ["on", "native/key"] {
                if !self.restore || ctx.current(&device.id, key).is_none() {
                    ctx.set_state(&device.id, key, Value::Bool(false));
                }
            }
            ctx.pulse_state(&device.id, "press", Value::Null);
            ctx.pulse_state(&device.id, "press", Value::Null);
            ctx.set_availability(&device.id, true);
            ctx.ready();
            while let Some(command) = ctx.next_command().await {
                let permit = command.send_permit(command.deadline);
                let already_sent = self.hold.as_ref().is_some_and(|h| h.after_send);
                if already_sent {
                    assert!(permit.begin_send());
                    self.emissions.fetch_add(1, Ordering::AcqRel);
                }

                self.issued
                    .send((command.key.to_string(), command.metadata.clone()))
                    .await
                    .unwrap();
                if let Some(hold) = &self.hold
                    && hold.early_reply
                {
                    command.reply_issue(Issue::Uncertain);
                    hold.release.acquire().await.unwrap().forget();
                    drop(permit);
                    continue;
                }
                if let Some(hold) = &self.hold {
                    hold.release.acquire().await.unwrap().forget();
                }
                if self.outcome == Issue::Failed && command.value == Value::Bool(false) {
                    // A driver error far longer than the reserve (§ 7.3).
                    command.reply(Err(format!("{}\u{1b}[31m", "e".repeat(20_000))));
                } else if self.outcome == Issue::Failed {
                    command.reply_result(Err(CommandError::Busy));
                } else {
                    if !already_sent {
                        if !permit.begin_send() {
                            command.reply_issue(Issue::NotSent);
                            continue;
                        }
                        self.emissions.fetch_add(1, Ordering::AcqRel);
                    }
                    command.reply_issue(self.outcome);
                }
            }
            ctx.shutdown_collected();
            Ok(())
        })
    }
}
struct Rig {
    emissions: Arc<std::sync::atomic::AtomicUsize>,
    hub: Hub,
    gateway: Gateway,
    bus: moli_courtier::MqttBus,
    stop: CancellationToken,
    facade: tokio::task::JoinHandle<Result<()>>,
    transport: tokio::task::JoinHandle<Result<()>>,
    driver: tokio::task::JoinHandle<()>,
    issued: mpsc::Receiver<(String, crate::CommandMetadata)>,
    events: tokio::sync::broadcast::Receiver<OfficialEvent>,
}
impl Rig {
    async fn new(protected: bool, outcome: Issue, period: Option<u64>) -> Self {
        Self::build(
            protected,
            outcome,
            period,
            None,
            Duration::from_secs(5),
            None,
            false,
        )
        .await
    }
    async fn build(
        protected: bool,
        outcome: Issue,
        period: Option<u64>,
        hold: Option<Hold>,
        timeout: Duration,
        state_path: Option<std::path::PathBuf>,
        restore: bool,
    ) -> Self {
        let hub = Hub::new(HubOptions {
            command_timeout: timeout,
            state_path,
            guard: crate::guard::GuardPolicy {
                protect_unassigned: protected,
                ..Default::default()
            },
            ..Default::default()
        })
        .unwrap();
        let events = hub.subscribe();
        let stop = CancellationToken::new();
        let bus = moli_courtier::MqttBus::start().unwrap();
        let spec = Spec {
            devices: std::collections::BTreeMap::new(),
            module: Module {
                id: "native".into(),
                kind: "native_fixture".into(),
                source_ref: "native".into(),
                enabled: true,
            },
            cadence: Cadence {
                period_ms: period,
                missed_reports: 0,
            },
        };
        let facade = Facade::prepare(&hub, std::slice::from_ref(&spec), stop.clone()).unwrap();
        let (gateway, transport) = HubMqtt::start(
            hub.clone(),
            ModuleLink::Local(bus.link(moli_courtier::Role::Hub).unwrap()),
            vec![spec.module],
            stop.clone(),
        )
        .await
        .unwrap();
        let link = ModuleLink::Local(
            bus.link(moli_courtier::Role::Module {
                ids: vec!["native".into()],
            })
            .unwrap(),
        );
        let facade = tokio::spawn(facade.run(link));
        let (issued, commands) = mpsc::channel(8);
        let emissions = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let driver = spawn_driver(
            &hub,
            "native".into(),
            Arc::new(Native {
                issued,
                outcome,
                hold,
                emissions: emissions.clone(),
                restore,
            }),
            stop.clone(),
        );
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if gateway
                    .owners()
                    .iter()
                    .any(|owner| owner.module == "native" && owner.sequence >= 7)
                    && hub.module_present(&"native:device/on".into()).is_some()
                    && hub
                        .device(&"native:device".into())
                        .is_some_and(|d| d.online == Some(true))
                {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        Self {
            emissions,
            hub,
            gateway,
            bus,
            stop,
            facade,
            transport,
            driver,
            issued: commands,
            events,
        }
    }
    async fn close(self) {
        self.stop.cancel();
        self.driver.await.unwrap();
        self.facade.await.unwrap().unwrap();
        self.transport.await.unwrap().unwrap();
        self.bus.stop().unwrap();
    }
}
#[tokio::test]
async fn legacy_observations_have_one_admission_and_repeated_occurrences_do_not_loop() {
    let mut rig = Rig::new(false, Issue::Accepted, None).await;
    let mut states = 0;
    let mut occurrences = 0;
    while let Ok(event) = rig.events.try_recv() {
        match event {
            OfficialEvent::State { point, .. } if point.as_str() == "native:device/on" => {
                states += 1;
            }
            OfficialEvent::Occurrence { .. } => occurrences += 1,
            _ => {}
        }
    }
    tokio::time::sleep(Duration::from_millis(50)).await;
    let loops = std::iter::from_fn(|| rig.events.try_recv().ok())
        .filter(|event| {
            matches!(
                event,
                OfficialEvent::State { .. } | OfficialEvent::Occurrence { .. }
            )
        })
        .count();
    let stamp = rig
        .hub
        .module_present(&"native:device/on".into())
        .unwrap()
        .1;
    rig.close().await;
    assert_eq!(stamp.module, "native");
    assert_eq!(states, 1);
    assert_eq!(occurrences, 2);
    assert_eq!(loops, 0);
}
#[tokio::test]
async fn legacy_req_cmd_res_keeps_generic_issue_native_key_and_metadata() {
    let mut rig = Rig::new(false, Issue::Accepted, None).await;
    let ingress = rig.hub.driver_facade(&"native".into()).unwrap();
    let point = ingress
        .point(&"native:device".into(), "native/key")
        .unwrap();
    let mut observer = rig
        .gateway
        .open(ObserverContext {
            origin: Origin::Mcp,
            actor: "Synthetic actor".into(),
            permit: crate::CommandPermit::new(|_| true),
        })
        .unwrap();
    let owner = rig
        .gateway
        .owners()
        .into_iter()
        .find(|o| o.module == "native")
        .unwrap();
    let catalogue = rig.hub.module_present(&point).unwrap().1.catalogue;
    let frame = Frame::Request {
        v: 1,
        epoch: observer.epoch.clone(),
        id: "native_order".into(),
        point: point.clone(),
        value: Value::Bool(true),
        generation: owner.generation.unwrap(),
        catalogue,
    };
    observer
        .publish(&observer.request_topic(), &frame.encode().unwrap(), false)
        .unwrap();
    let result = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let packet = observer.recv().await.unwrap();
            if packet.topic == moli_modules::wire::topic("res", &observer.id) {
                break serde_json::from_slice::<serde_json::Value>(&packet.body).unwrap();
            }
        }
    })
    .await
    .unwrap();
    let (key, metadata) = rig.issued.recv().await.unwrap();
    let unchanged = rig.hub.state(&point).unwrap().value;
    drop(observer);
    rig.close().await;
    assert_eq!(result["status"], "accepte");
    assert_eq!(result["state_confirmed"], false);
    assert_eq!(key, "native/key");
    assert_eq!(metadata.origin, Origin::Mcp);
    assert_eq!(metadata.actor.as_deref(), Some("Synthetic actor"));
    assert_eq!(
        unchanged,
        Value::Bool(false),
        "an issue is not an observation"
    );
}
#[tokio::test]
async fn legacy_guard_holds_before_native_delivery_and_structured_errors_survive() {
    let mut protected = Rig::new(true, Issue::Accepted, None).await;
    let result = protected
        .hub
        .command(
            &"native:device/on".into(),
            Value::Bool(true),
            Origin::Mcp,
            None,
        )
        .await;
    let delivered = protected.issued.try_recv().is_ok();
    protected.close().await;
    assert!(matches!(result, Err(CommandError::NeedsApproval { .. })));
    assert!(!delivered);
    let rig = Rig::new(false, Issue::Failed, None).await;
    let result = rig
        .hub
        .command(
            &"native:device/on".into(),
            Value::Bool(true),
            Origin::Ui,
            None,
        )
        .await;
    rig.close().await;
    assert_eq!(result, Err(CommandError::Busy));
}
#[tokio::test]
async fn legacy_declared_cadence_expires_without_fabricating_a_contact() {
    let rig = Rig::new(false, Issue::Accepted, Some(40)).await;
    tokio::time::sleep(Duration::from_millis(180)).await;
    let online = rig.hub.device(&"native:device".into()).unwrap().online;
    rig.close().await;
    assert_eq!(online, Some(false));
}
#[tokio::test]
async fn legacy_configuration_without_facade_keeps_the_direct_path() {
    let hub = Hub::new(HubOptions::default()).unwrap();
    let stop = CancellationToken::new();
    let (issued, _) = mpsc::channel(8);
    let driver = spawn_driver(
        &hub,
        "native".into(),
        Arc::new(Native {
            hold: None,
            emissions: Arc::default(),
            restore: false,
            issued,
            outcome: Issue::Accepted,
        }),
        stop.clone(),
    );
    tokio::time::timeout(Duration::from_secs(1), async {
        while hub.state(&"native:device/on".into()).is_none() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let stamped = hub.module_present(&"native:device/on".into()).is_some();
    stop.cancel();
    driver.await.unwrap();
    assert!(!stamped);
}

#[tokio::test]
async fn legacy_revocation_crosses_the_native_wait_before_emission() {
    let release = Arc::new(tokio::sync::Semaphore::new(0));
    let mut rig = Rig::build(
        false,
        Issue::Sent,
        None,
        Some(Hold {
            after_send: false,
            early_reply: false,
            release: release.clone(),
        }),
        Duration::from_secs(5),
        None,
        false,
    )
    .await;
    let allowed = Arc::new(AtomicBool::new(true));
    let live = allowed.clone();
    let hub = rig.hub.clone();
    let order = tokio::spawn(async move {
        hub.command_with_permit(
            &"native:device/on".into(),
            Value::Bool(true),
            Origin::Ui,
            None,
            None,
            crate::CommandPermit::new(move |_| live.load(Ordering::Acquire)),
        )
        .await
    });
    rig.issued.recv().await.unwrap();
    allowed.store(false, Ordering::Release);
    release.add_permits(1);
    let result = order.await.unwrap();
    let emissions = rig.emissions.load(Ordering::Acquire);
    let status = rig.hub.module_completions().last().unwrap().status;
    rig.close().await;
    assert!(result.is_err());
    assert_eq!(emissions, 0);
    assert_eq!(status, Issue::NotSent);
}

#[tokio::test]
async fn legacy_stop_collects_acquired_native_work_before_releasing_its_credit() {
    let release = Arc::new(tokio::sync::Semaphore::new(0));
    let mut rig = Rig::build(
        false,
        Issue::Confirmed,
        None,
        Some(Hold {
            after_send: true,
            early_reply: false,
            release: release.clone(),
        }),
        Duration::from_secs(5),
        None,
        false,
    )
    .await;
    let hub = rig.hub.clone();
    let order = tokio::spawn(async move {
        hub.command(
            &"native:device/on".into(),
            Value::Bool(true),
            Origin::Ui,
            None,
        )
        .await
    });
    rig.issued.recv().await.unwrap();
    rig.stop.cancel();
    // Let all three Stop consumers run while the acquired native work is held.
    tokio::time::sleep(Duration::from_millis(20)).await;
    let collected_early = rig.driver.is_finished() || rig.facade.is_finished();
    let retained_credit = rig.hub.module_in_flight();
    release.add_permits(1);
    let _ = order.await.unwrap();
    let hub = rig.hub.clone();
    let emissions = rig.emissions.load(Ordering::Acquire);
    rig.close().await;
    assert!(!collected_early, "Stop detached acquired native work");
    assert_eq!(retained_credit, 1);
    assert_eq!(hub.module_in_flight(), 0);
    assert_eq!(emissions, 1);
}

#[tokio::test]
async fn legacy_late_acquired_result_keeps_its_credit_and_is_not_replayed() {
    let release = Arc::new(tokio::sync::Semaphore::new(0));
    let mut rig = Rig::build(
        false,
        Issue::Confirmed,
        None,
        Some(Hold {
            after_send: true,
            early_reply: false,
            release: release.clone(),
        }),
        Duration::from_millis(100),
        None,
        false,
    )
    .await;
    let hub = rig.hub.clone();
    let order = tokio::spawn(async move {
        hub.command(
            &"native:device/on".into(),
            Value::Bool(true),
            Origin::Ui,
            None,
        )
        .await
    });
    rig.issued.recv().await.unwrap();
    assert!(order.await.unwrap().is_err());
    assert_eq!(rig.hub.module_in_flight(), 1);
    release.add_permits(1);
    tokio::time::timeout(Duration::from_secs(2), async {
        while rig.hub.module_completions().is_empty() || rig.hub.module_in_flight() != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let completion = rig.hub.module_completions().pop().unwrap();
    let emissions = rig.emissions.load(Ordering::Acquire);
    let credit = rig.hub.module_in_flight();
    rig.close().await;
    assert!(completion.late);
    assert_eq!(completion.status, Issue::Confirmed);
    assert_eq!(emissions, 1);
    assert_eq!(credit, 0);
}

#[tokio::test]
async fn legacy_inventory_handover_keeps_contact_age_and_never_replays_occurrences() {
    let mut rig = Rig::new(false, Issue::Accepted, None).await;
    while rig.events.try_recv().is_ok() {}
    let before = rig.gateway.owners()[0].generation.clone();
    let source = rig.hub.driver_facade(&"native".into()).unwrap();
    let mut extra = device(&"native".into());
    extra.id = DeviceId::from("native:second");
    source.upsert(extra.clone());
    source.state(&extra.id, "on", Value::Bool(true), false);
    source.availability(&extra.id, true);
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if rig.gateway.owners()[0].generation != before
                && rig.hub.module_present(&"native:second/on".into()).is_some()
            {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let online = rig.hub.device(&"native:device".into()).unwrap().online;
    let repeated = std::iter::from_fn(|| rig.events.try_recv().ok())
        .filter(|e| matches!(e, OfficialEvent::Occurrence { .. }))
        .count();
    rig.close().await;
    assert_eq!(online, Some(true));
    assert_eq!(repeated, 0);
}

#[tokio::test]
async fn legacy_cache_keeps_native_keys_and_dates_for_a_configuration_rollback() {
    let dir = std::env::temp_dir().join(format!(
        "moli-facade-cache-{}",
        moli_modules::wire::nonce().unwrap()
    ));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("state.json");
    std::fs::write(
        &path,
        r#"{"native:device":{"native/key":{"value":true,"ts":123}}}"#,
    )
    .unwrap();
    let rig = Rig::build(
        false,
        Issue::Accepted,
        None,
        None,
        Duration::from_secs(5),
        Some(path.clone()),
        true,
    )
    .await;
    let point = rig
        .hub
        .driver_facade(&"native".into())
        .unwrap()
        .point(&"native:device".into(), "native/key")
        .unwrap();
    let restored = rig.hub.module_present(&point).unwrap();
    rig.hub.persist_state().await.unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    rig.close().await;
    assert_eq!(restored.0, Value::Bool(true));
    assert_eq!(restored.1.source_ms, 123);
    assert_eq!(saved["native:device"]["native/key"]["ts"], 123);
    assert!(
        saved["native:device"]
            .get(point.split().unwrap().1)
            .is_none()
    );
    let hub = Hub::new(HubOptions {
        state_path: Some(path),
        ..Default::default()
    })
    .unwrap();
    let stop = CancellationToken::new();
    let (issued, _commands) = mpsc::channel(8);
    let driver = spawn_driver(
        &hub,
        "native".into(),
        Arc::new(Native {
            issued,
            outcome: Issue::Accepted,
            hold: None,
            emissions: Arc::default(),
            restore: true,
        }),
        stop.clone(),
    );
    tokio::time::timeout(Duration::from_secs(1), async {
        while hub.state(&"native:device/native/key".into()).is_none() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let value = hub.state(&"native:device/native/key".into()).unwrap().value;
    stop.cancel();
    driver.await.unwrap();
    drop(hub);
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(value, Value::Bool(true));
}

#[tokio::test]
async fn legacy_an_early_uncertain_reply_does_not_release_uncollected_transport_credit() {
    let release = Arc::new(tokio::sync::Semaphore::new(0));
    let mut rig = Rig::build(
        false,
        Issue::Uncertain,
        None,
        Some(Hold {
            after_send: true,
            early_reply: true,
            release: release.clone(),
        }),
        Duration::from_secs(5),
        None,
        false,
    )
    .await;
    let hub = rig.hub.clone();
    let order = tokio::spawn(async move {
        hub.command(
            &"native:device/on".into(),
            Value::Bool(true),
            Origin::Ui,
            None,
        )
        .await
    });
    rig.issued.recv().await.unwrap();
    assert!(order.await.unwrap().is_err());
    assert_eq!(rig.hub.module_in_flight(), 1);
    release.add_permits(1);
    tokio::time::timeout(Duration::from_secs(2), async {
        while rig.hub.module_in_flight() != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let completions = rig.hub.module_completions();
    let emissions = rig.emissions.load(Ordering::Acquire);
    rig.close().await;
    assert_eq!(completions.len(), 1);
    assert_eq!(completions[0].status, Issue::Uncertain);
    assert_eq!(emissions, 1);
}

#[test]
fn legacy_readings_keep_actual_numbers_without_extending_command_ranges() {
    let kind = Kind::Numeric {
        min: Some(0.2),
        max: Some(100.0),
        step: None,
    };
    assert_eq!(
        super::reading(&kind, &Value::Int(0)).unwrap(),
        Value::Int(0)
    );
    assert!(moli_core::validate(&kind, &Value::Int(0)).is_err());
    assert!(super::reading(&kind, &Value::Float(f64::NAN)).is_err());
}

#[tokio::test]
async fn legacy_untyped_pulse_exports_the_same_occurrence_once() {
    let mut rig = Rig::new(false, Issue::Accepted, None).await;
    while rig.events.try_recv().is_ok() {}
    let mut observer = rig
        .gateway
        .open(ObserverContext {
            origin: Origin::Ui,
            actor: "Synthetic observer".into(),
            permit: crate::CommandPermit::new(|_| true),
        })
        .unwrap();
    rig.hub.driver_facade(&"native".into()).unwrap().state(
        &"native:device".into(),
        "on",
        Value::Bool(false),
        true,
    );
    let packet = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let packet = observer.recv().await.unwrap();
            let value: serde_json::Value = serde_json::from_slice(&packet.body).unwrap();
            if packet.topic == "moli/v1/evt/native" && value["point"] == "native:device/on" {
                break value;
            }
        }
    })
    .await
    .unwrap();
    let occurrences = std::iter::from_fn(|| rig.events.try_recv().ok())
        .filter_map(|e| match e {
            OfficialEvent::Occurrence { occurrence }
                if occurrence.point.as_str() == "native:device/on" =>
            {
                Some(occurrence)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    drop(observer);
    rig.close().await;
    assert_eq!(occurrences.len(), 1);
    assert!(serde_json::to_vec(&packet).unwrap().len() <= moli_courtier::MAX_PACKET);
    let identity = packet["occurrence"].as_object().unwrap();
    assert!(
        identity.keys().all(|key| matches!(
            key.as_str(),
            "id" | "stream" | "position" | "point" | "value" | "ts" | "durable" | "correlation"
        )),
        "private metadata crossed the occurrence facade"
    );
    assert_eq!(
        packet["occurrence"]["stream"],
        occurrences[0].stream.as_ref()
    );
    assert_eq!(packet["occurrence"]["position"], occurrences[0].position);
    assert_eq!(
        packet["occurrence"]["id"],
        serde_json::to_value(&occurrences[0].id).unwrap()
    );
}

/// § 7.3 (B3): the frontier applies the privacy predicate to the native
/// point of the internal request; the Hub applies it to the wire point. Both
/// must decide alike for every key, escaped or not.
#[test]
fn legacy_native_and_wire_points_share_the_private_command_predicate() {
    let device = moli_core::DeviceId::from("fixture:device");
    let mut keys = super::keys::Keys::default();
    let mut charge = super::budget::BudgetBook::unbounded()
        .reserve(super::budget::Payer::Source(0), 0)
        .unwrap();
    for native in [
        "sign_in",
        "on",
        "Sign_In",
        "sign in",
        "sign_in ",
        "_v7_sign_in",
        "a/sign_in",
        "sign_in/x",
        "code",
        "",
    ] {
        let Ok(wire) = keys.encode(native, &mut charge) else {
            continue;
        };
        let private = |key: &str| {
            moli_core::privacy::private_command_point(
                moli_core::PointId::new(&device, key).as_str(),
            )
        };
        assert_eq!(private(native), private(&wire), "{native:?} -> {wire:?}");
    }
    assert!(
        keys.encode("sign_in", &mut charge)
            .is_ok_and(|wire| wire == "sign_in")
    );
}

/// § 7.3 end to end: the Hub receives a bounded text with its marker, the
/// command is never refused, and the source counts the cut.
#[tokio::test]
async fn legacy_a_long_driver_error_reaches_the_hub_bounded_and_counted() {
    let rig = Rig::new(false, Issue::Failed, None).await;
    let result = rig
        .hub
        .command(
            &"native:device/on".into(),
            Value::Bool(false),
            Origin::Ui,
            None,
        )
        .await;
    let ingress = rig.hub.driver_facade(&"native".into()).unwrap();
    let counted = ingress.detail_truncated();
    rig.close().await;
    let Err(CommandError::Driver(text)) = result else {
        panic!("{result:?}")
    };
    assert!(text.len() <= DETAIL_RESERVE && text.capacity() <= DETAIL_RESERVE);
    assert!(text.starts_with("eee") && text.contains("20005"), "{text}");
    assert_eq!(counted, 1);
}

/// H6 and R3: the Inbox backing is charged at its exact capacity, the whole
/// new capacity is reserved before growth while the old one still exists
/// (B1), a refused growth changes nothing, a kept capacity stays charged and
/// the drop releases it (§ 4).
#[test]
fn legacy_inbox_backing_is_reserved_before_growth_and_released_at_drop() {
    let size = u64::try_from(std::mem::size_of::<Event>()).unwrap();
    let book = super::budget::BudgetBook::new(u64::MAX, &[4 * size]);
    let inbox = super::gate::Inbox::charged(&book, super::budget::Payer::Source(0)).unwrap();
    let free = || book.reserve(super::budget::Payer::Source(0), 0).unwrap();
    assert_eq!(inbox.charge(), Some(0));
    for _ in 0..4 {
        assert!(inbox.push(Event::Taken, free()));
    }
    assert_eq!(inbox.charge(), Some(4 * size));
    assert!(
        !inbox.push(Event::Taken, free()),
        "growth to 8 exceeds the local maximum"
    );
    assert_eq!(inbox.charge(), Some(4 * size));
    assert_eq!(book.used(0), (4 * size, 4 * size));
    inbox.close();
    assert_eq!(
        inbox.charge(),
        Some(4 * size),
        "a kept capacity stays charged"
    );
    drop(inbox);
    assert_eq!(book.used(0), (0, 0));

    // B1: during the reallocation from 4 to 8, both backings exist; the
    // growth needs 4 + 8 elements of room, not the difference.
    for (room, grows) in [(4 + 8 - 1, false), (4 + 8, true)] {
        let book = super::budget::BudgetBook::new(u64::MAX, &[room * size]);
        let inbox = super::gate::Inbox::charged(&book, super::budget::Payer::Source(0)).unwrap();
        let free = || book.reserve(super::budget::Payer::Source(0), 0).unwrap();
        for _ in 0..4 {
            assert!(inbox.push(Event::Taken, free()));
        }
        assert_eq!(inbox.push(Event::Taken, free()), grows, "room {room}");
        let held = if grows { 8 } else { 4 };
        assert_eq!(
            inbox.charge(),
            Some(held * size),
            "after the growth only the new backing stays charged"
        );
        assert_eq!(book.used(0), (held * size, held * size));
    }

    let open = super::budget::BudgetBook::unbounded();
    let inbox = super::gate::Inbox::charged(&open, super::budget::Payer::Source(1)).unwrap();
    for _ in 0..5 {
        assert!(inbox.push(
            Event::Taken,
            open.reserve(super::budget::Payer::Source(1), 0).unwrap()
        ));
    }
    assert_eq!(inbox.charge(), Some(8 * size), "same growth as push_back");
}

/// R14 and R13: the plan reserves the facade's base (installation only) and
/// each source's fixed costs (source and installation) before allocating;
/// a plan that does not fit is refused with the established costs, and the
/// refusal leaves nothing reserved.
#[tokio::test]
async fn legacy_plan_reserves_base_and_fixed_costs_and_refuses_on_established_costs() {
    let spec = Spec {
        devices: std::collections::BTreeMap::new(),
        module: Module {
            id: "native".into(),
            kind: "native_fixture".into(),
            source_ref: "native".into(),
            enabled: true,
        },
        cadence: Cadence {
            period_ms: None,
            missed_reports: 0,
        },
    };
    let specs = std::slice::from_ref(&spec);
    let book = super::budget::BudgetBook::unbounded();
    let hub = Hub::new(HubOptions::default()).unwrap();
    let facade = Facade::prepare_in(&hub, specs, CancellationToken::new(), &book).unwrap();
    let (global, local) = book.used(0);
    assert_eq!(local, super::cost::source_fixed(&spec, 1));
    assert_eq!(global - local, super::cost::facade_base(specs));
    drop(facade);
    let (global, local) = book.used(0);
    assert_eq!(
        (global, local),
        (local, super::cost::source_fixed(&spec, 1))
    );

    let small = super::budget::BudgetBook::new(u64::MAX, &[100]);
    let hub = Hub::new(HubOptions::default()).unwrap();
    let error = Facade::prepare_in(&hub, specs, CancellationToken::new(), &small).unwrap_err();
    let text = error.to_string();
    assert!(
        text.contains("R13") && text.contains("LocalCeiling"),
        "{text}"
    );
    assert_eq!(small.used(0), (0, 0), "a refused plan keeps nothing");
}

/// R1, R2, H1–H3, T1 and N5: each inventory version is paid before its copy
/// (copy and node in the Ingress table, version in transit with the node it
/// takes in the source's table); the move to the source transfers the charge
/// without a check; replaced and removed versions are released after their
/// drop; the containers' sum is the account, and everything returns to zero.
#[test]
fn legacy_inventory_charges_follow_the_versions_and_return_to_zero() {
    use moli_modules::fixtures::synthetic::Synthetic;
    let spec = Spec {
        module: Module {
            id: "one".into(),
            kind: "synthetic".into(),
            source_ref: "source".into(),
            enabled: true,
        },
        cadence: Cadence::default(),
        devices: std::collections::BTreeMap::new(),
    };
    let book = super::budget::BudgetBook::unbounded();
    let hub = Hub::new(HubOptions::default()).unwrap();
    let mut facade = Facade::prepare_in(
        &hub,
        std::slice::from_ref(&spec),
        CancellationToken::new(),
        &book,
    )
    .unwrap();
    let ingress = hub.driver_facade(&"one".into()).unwrap();
    let fixed = super::cost::source_fixed(&spec, 1);
    let table = super::cost::held::<DeviceId, Arc<Version>>;
    let block = Version::cost;
    let id = DeviceId::from("one:device");
    let ingress_table = || ingress.devices.lock().unwrap().charge.amount();
    // The containers plus the live versions' blocks (shared, paid once).
    let account = |source: &source::Source, blocks: u64| {
        fixed
            + ingress.events.charge().unwrap()
            + ingress.events.contents().unwrap()
            + ingress_table()
            + ingress.keys.lock().unwrap().charge.amount()
            + source.charges()
            + blocks
    };

    let device = Synthetic::new("one").device("device");
    ingress.upsert(device.clone());
    assert_eq!(
        ingress_table(),
        table(1),
        "the version is shared, not copied"
    );
    assert_eq!(ingress.events.contents(), Some(super::cost::upsert()));
    assert_eq!(
        book.used(0).1,
        account(&facade.sources["one"], block(&device))
    );

    facade.sources.get_mut("one").unwrap().flush().unwrap();
    let source = &facade.sources["one"];
    assert_eq!(ingress.events.contents(), Some(0), "H2 moved to H3");
    assert_eq!(source.devices.charge.amount(), table(1));
    assert!(Arc::ptr_eq(
        &source.devices[&id],
        &ingress.devices.lock().unwrap()[&id]
    ));
    assert_eq!(
        book.used(0).1,
        account(source, block(&device)),
        "T1 released after the move"
    );

    let mut changed = device.clone();
    changed.native_name = "x".repeat(300).into();
    ingress.upsert(changed.clone());
    assert_eq!(ingress_table(), table(1));
    assert_eq!(
        book.used(0).1,
        account(&facade.sources["one"], block(&device) + block(&changed)),
        "the old version lives on in the source until the move"
    );
    facade.sources.get_mut("one").unwrap().flush().unwrap();
    let source = &facade.sources["one"];
    assert_eq!(
        source.devices.charge.amount(),
        table(1),
        "the replaced slot is released, the root paid once"
    );
    assert_eq!(
        book.used(0).1,
        account(source, block(&changed)),
        "the replaced version's block is released at its last drop"
    );

    ingress.remove(&id);
    let root = super::cost::root::<DeviceId, Arc<Version>>();
    assert_eq!(ingress_table(), root, "an emptied map keeps its root");
    facade.sources.get_mut("one").unwrap().flush().unwrap();
    let source = &facade.sources["one"];
    assert_eq!(source.devices.charge.amount(), root);
    assert_eq!(ingress.events.contents(), Some(0));
    assert_eq!(book.used(0).1, account(source, 0));

    drop((facade, ingress, hub));
    assert_eq!(book.used(0), (0, 0), "every charge released at the drop");
}

/// T1 (C1): a refused move moves nothing and fails closed; a pure release
/// path (`stop_observations`) never reserves (P4).
#[test]
fn legacy_a_refused_move_keeps_the_queue_and_release_paths_never_reserve() {
    use moli_modules::fixtures::synthetic::Synthetic;
    let spec = Spec {
        module: Module {
            id: "one".into(),
            kind: "synthetic".into(),
            source_ref: "source".into(),
            enabled: true,
        },
        cadence: Cadence::default(),
        devices: std::collections::BTreeMap::new(),
    };
    let device = Synthetic::new("one").device("device");
    let size = u64::try_from(std::mem::size_of::<Event>()).unwrap();
    // Room for the plan, the version and its queue, not for the move's Vec.
    let needed = super::cost::source_fixed(&spec, 1)
        + super::cost::held::<DeviceId, Arc<Version>>(1)
        + Version::cost(&device)
        + super::cost::upsert()
        + 4 * size;
    let book = super::budget::BudgetBook::new(u64::MAX, &[needed + size - 1]);
    let hub = Hub::new(HubOptions::default()).unwrap();
    let mut facade = Facade::prepare_in(
        &hub,
        std::slice::from_ref(&spec),
        CancellationToken::new(),
        &book,
    )
    .unwrap();
    let ingress = hub.driver_facade(&"one".into()).unwrap();
    ingress.upsert(device.clone());
    let before = book.used(0);
    assert_eq!(before.1, needed);
    facade.sources.get_mut("one").unwrap().flush().unwrap();
    assert!(facade.failed.load(Ordering::Acquire), "fails closed");
    assert_eq!(book.used(0), before, "nothing moved, nothing kept");
    assert_eq!(ingress.events.contents(), Some(super::cost::upsert()));

    ingress.stop_observations();
    assert_eq!(book.used(0), before, "a release path reserves nothing");
}

/// A described source whose schema is ready, its first frames collected.
fn observed_source() -> (
    Arc<super::budget::BudgetBook>,
    Hub,
    Facade,
    Arc<Ingress>,
    moli_core::Device,
) {
    use moli_modules::fixtures::synthetic::Synthetic;
    let spec = Spec {
        module: Module {
            id: "one".into(),
            kind: "synthetic".into(),
            source_ref: "source".into(),
            enabled: true,
        },
        cadence: Cadence::default(),
        devices: std::collections::BTreeMap::new(),
    };
    let book = super::budget::BudgetBook::unbounded();
    let hub = Hub::new(HubOptions::default()).unwrap();
    let mut facade = Facade::prepare_in(
        &hub,
        std::slice::from_ref(&spec),
        CancellationToken::new(),
        &book,
    )
    .unwrap();
    let ingress = hub.driver_facade(&"one".into()).unwrap();
    ingress.bind_schema("epoch", "one", "source").unwrap();
    let device = Synthetic::new("one").device("device");
    ingress.upsert(device.clone());
    let source = facade.sources.get_mut("one").unwrap();
    source.flush().unwrap();
    ingress.schema_level(
        SchemaIdentity {
            epoch: "epoch".into(),
            module: "one".into(),
            source: "source".into(),
            generation: source.generation.clone(),
            catalogue: source.catalogue,
        },
        SchemaState::Ready,
    );
    drop(source.outgoing.take_all());
    (book, hub, facade, ingress, device)
}

/// R7: an observation pays its frame (H9) and its cache entry (H7) before
/// the copies; a newer value replaces the entry and releases the old one
/// after its drop; a frame leaving the queue releases its own charge.
#[test]
fn legacy_an_observation_pays_its_frame_and_cache_entry_before_the_copies() {
    let (book, hub, mut facade, ingress, device) = observed_source();
    let id = device.id.clone();
    let source = facade.sources.get_mut("one").unwrap();
    let frame = u64::try_from(std::mem::size_of::<Frame>()).unwrap();
    let backing =
        |source: &source::Source| u64::try_from(source.outgoing.capacity()).unwrap() * frame;
    assert_eq!(source.outgoing.charge(), backing(source), "frames released");
    assert_eq!(source.cache_charge(), 0);
    let point = PointId::new(&id, "on");
    let (root, slot) = source::Source::cache_nodes();
    let entry = root + slot + super::cost::arc_str(point.as_str().len());
    for value in [true, false, true] {
        ingress.state(&id, "on", Value::Bool(value), false);
        assert_eq!(
            ingress.events.contents(),
            Some(super::cost::arc_str(id.as_str().len()) + 2),
            "R3: the queued state pays exactly its content"
        );
        let source = facade.sources.get_mut("one").unwrap();
        source.flush().unwrap();
        assert!(
            source
                .outgoing
                .iter()
                .any(|f| matches!(f, Frame::Observe { .. }))
        );
        assert!(source.outgoing.charge() > backing(source), "frame paid");
        assert_eq!(
            source.cache_charge(),
            entry,
            "one entry; a replaced one is released"
        );
        drop(source.outgoing.take_all());
        assert_eq!(source.outgoing.charge(), backing(source));
    }
    // R8: a resync queues the replay and its `Synced`, each frame paid.
    let source = facade.sources.get_mut("one").unwrap();
    source.resync("repair".into(), false).unwrap();
    assert!(matches!(source.outgoing.back(), Some(Frame::Synced { .. })));
    let frames = source.outgoing.iter().map(super::cost::frame).sum::<u64>();
    assert_eq!(source.outgoing.charge(), backing(source) + frames);
    drop(source.outgoing.take_all());
    // R9: a beat is paid like any frame.
    source.beat().unwrap();
    assert_eq!(
        source.outgoing.charge(),
        backing(source) + super::cost::frame(&source.seen())
    );
    drop(source.outgoing.take_all());

    drop((facade, ingress, hub));
    assert_eq!(book.used(0), (0, 0));
}

/// N1: a renewal re-attaches the kept cache entries to the current version;
/// N2a: a description refused by its bound changes neither the generation
/// nor the queue.
#[test]
fn legacy_a_renewal_follows_the_current_version_and_a_refused_description_changes_nothing() {
    let (book, hub, mut facade, ingress, device) = observed_source();
    ingress.state(&device.id, "on", Value::Bool(true), false);
    let source = facade.sources.get_mut("one").unwrap();
    source.flush().unwrap();
    let entry = source.cache_charge();
    assert!(entry > 0);
    drop(source.outgoing.take_all());

    // N1: a renewal re-attaches the kept cache entries to the new version.
    let mut renamed = device.clone();
    renamed.native_name = "renamed".into();
    ingress.upsert(renamed.clone());
    let source = facade.sources.get_mut("one").unwrap();
    source.flush().unwrap();
    assert_eq!(source.cache_charge(), entry, "the entry is kept");
    assert!(source.cache_follows_versions());
    drop(source.outgoing.take_all());

    // N2a: a description refused by its bound changes neither the
    // generation nor the queue.
    let generation = source.generation.clone();
    let mut huge = renamed;
    huge.native_name = "x".repeat(70_000).into();
    ingress.upsert(huge);
    let source = facade.sources.get_mut("one").unwrap();
    assert!(source.flush().is_err(), "facade description bound");
    assert_eq!(source.generation, generation);
    assert!(
        !source
            .outgoing
            .iter()
            .any(|f| matches!(f, Frame::Replace { .. } | Frame::Describe { .. }))
    );
    drop((facade, ingress, hub));
    assert_eq!(book.used(0), (0, 0));
}

/// R10: `stage` reserves the whole prepared command at its entry (H12, H14,
/// H16, T4, T5, r), releases it with the issue's last holder, and a refusal
/// prepares nothing and keeps nothing.
#[test]
fn legacy_a_prepared_command_is_paid_at_entry_and_released_with_its_last_holder() {
    use moli_modules::fixtures::synthetic::Synthetic;
    use std::sync::atomic::AtomicU8;
    use std::time::{Duration, Instant};
    let device = Synthetic::new("one").device("device");
    let rig = |max: u64| {
        let spec = Spec {
            module: Module {
                id: "one".into(),
                kind: "synthetic".into(),
                source_ref: "source".into(),
                enabled: true,
            },
            cadence: Cadence::default(),
            devices: std::collections::BTreeMap::new(),
        };
        let book = super::budget::BudgetBook::new(u64::MAX, &[max]);
        let hub = Hub::new(HubOptions::default()).unwrap();
        let mut facade = Facade::prepare_in(
            &hub,
            std::slice::from_ref(&spec),
            CancellationToken::new(),
            &book,
        )
        .unwrap();
        let ingress = hub.driver_facade(&"one".into()).unwrap();
        ingress.upsert(device.clone());
        facade.sources.get_mut("one").unwrap().flush().unwrap();
        ingress.set_running(true);
        (book, hub, facade, ingress)
    };
    let (reply, _answer) = tokio::sync::oneshot::channel();
    let original = crate::CommandRequest {
        point: "one:device/on".into(),
        device: Arc::new(device.clone()),
        key: "on".into(),
        value: Value::Bool(true),
        deadline: Instant::now() + Duration::from_secs(1),
        metadata: crate::CommandMetadata {
            origin: Origin::Mcp,
            actor: Some("api".into()),
            request_id: None,
            correlation: None,
        },
        permit: None,
        reply: crate::driver::CommandResponse::plain(reply),
        claim: Arc::new(AtomicU8::new(crate::driver::Claim::TAKEN)),
    };

    let (book, _hub, _facade, ingress) = rig(u64::MAX);
    let before = book.used(0).1;
    let expected = ingress.stage_cost("order", &original, super::cost::device(&device), 2);
    let result = ingress.stage("order", &original).unwrap();
    assert_eq!(book.used(0).1 - before, expected);
    ingress.unstage("order");
    drop(result);
    assert_eq!(
        book.used(0).1,
        before,
        "released with its last holder (lever 4: no table, no root)"
    );

    // A wide maximum for the setup's transient peaks (R6), then a ballast
    // so that exactly `expected - 1` bytes remain for the command.
    let limit = 16 << 20;
    let (book, _hub, _facade, ingress) = rig(limit);
    assert_eq!(book.used(0).1, before);
    let _ballast = book
        .reserve(
            super::budget::Payer::Source(0),
            limit - before - expected + 1,
        )
        .unwrap();
    let before = book.used(0).1;
    let error = ingress.stage("order", &original).unwrap_err().to_string();
    assert!(
        error.contains("R10") && error.contains("LocalCeiling"),
        "{error}"
    );
    assert!(ingress.staged.lock().unwrap().is_empty());
    assert_eq!(book.used(0).1, before, "a refused command keeps nothing");
}
