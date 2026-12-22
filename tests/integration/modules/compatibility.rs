//! Real compatibility consumers, synthetic source. No double val→in bridge.
#[path = "demo_facade.rs"]
mod demo_facade;
use moli_core::{Access, Device, Event, InstanceId, Kind, PointSpec, Semantic, Unit, Value};
use moli_runtime::{BoxFuture, Driver, DriverCtx, Hub, HubOptions, mqtt::HubMqtt, spawn_driver};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;
type Update = (f64, oneshot::Sender<()>);
struct Legacy(Mutex<Option<mpsc::Receiver<Update>>>);
impl Driver for Legacy {
    fn kind(&self) -> &'static str {
        "synthetic-legacy"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        let mut values = self.0.lock().unwrap().take().unwrap();
        Box::pin(async move {
            let id = ctx.device_id("meter");
            ctx.upsert_device(Device {
                id: id.clone(),
                instance: ctx.instance().clone(),
                native_name: "Synthetic meter".into(),
                manufacturer: None,
                model: None,
                description: None,
                native_room: None,
                members: vec![],
                points: vec![PointSpec {
                    key: "index".into(),
                    label: "Index".into(),
                    kind: Kind::Numeric {
                        min: Some(0.0),
                        max: None,
                        step: None,
                    },
                    unit: Some(Unit::KiloWattHour),
                    semantic: Semantic::Energy,
                    access: Access {
                        read: true,
                        write: false,
                    },
                }],
            });
            ctx.ready();
            ctx.set_availability(&id, true);
            while let Some((value, ack)) = values.recv().await {
                ctx.pulse_state(&id, "index", Value::Float(value));
                let _ = ack.send(());
            }
            Ok(())
        })
    }
}
type TransportTask = tokio::task::JoinHandle<anyhow::Result<()>>;
async fn compatibility_transport(
    hub: &Hub,
    bus: &moli_courtier::MqttBus,
    stop: &CancellationToken,
) -> (TransportTask, TransportTask) {
    let spec = moli_runtime::mqtt::legacy::Spec {
        devices: std::collections::BTreeMap::new(),
        module: moli_modules::Module {
            id: "legacy".into(),
            kind: "synthetic-legacy".into(),
            source_ref: "legacy".into(),
            enabled: true,
        },
        cadence: moli_modules::health::Cadence {
            period_ms: None,
            missed_reports: 2,
        },
    };
    let facade =
        moli_runtime::mqtt::legacy::Facade::prepare(hub, std::slice::from_ref(&spec), stop.clone())
            .unwrap();
    let (_, transport) = HubMqtt::start(
        hub.clone(),
        moli_modules::ModuleLink::Local(bus.link(moli_courtier::Role::Hub).unwrap()),
        vec![spec.module],
        stop.clone(),
    )
    .await
    .unwrap();
    let link = moli_modules::ModuleLink::Local(
        bus.link(moli_courtier::Role::Module {
            ids: vec!["legacy".into()],
        })
        .unwrap(),
    );
    let facade = tokio::spawn(facade.run(link));
    (facade, transport)
}

#[tokio::test]
async fn v7_t13_legacy_event_history_and_energy_have_one_official_ingestion() {
    let dir = std::env::temp_dir().join(format!(
        "moli-v7-compat-{}",
        moli_modules::wire::nonce().unwrap()
    ));
    std::fs::create_dir(&dir).unwrap();
    let hub = Hub::new(HubOptions::default()).unwrap();
    let mut events = hub.subscribe();
    let stop = CancellationToken::new();
    let (history, recording) =
        moli_history::History::start(&hub, &history_options(&dir), stop.clone()).unwrap();
    let config:moli_energy::Config=serde_json::from_value(serde_json::json!({"max_power_kw":1e9,"meter":[{"id":"index","name":"Index","point":"legacy:meter/index","role":"total","reset":"never"}],"periodic":[{"id":"day","name":"Day","cycle":"day","meter":"index"}]})).unwrap();
    let (energy, metering) =
        moli_energy::Energy::start(&hub, &dir.join("energy.db"), config, stop.clone()).unwrap();
    let bus = moli_courtier::MqttBus::start().unwrap();
    let (facade, transport) = compatibility_transport(&hub, &bus, &stop).await;
    let (tx, rx) = mpsc::channel(2);
    let driver = spawn_driver(
        &hub,
        InstanceId::from("legacy"),
        Arc::new(Legacy(Mutex::new(Some(rx)))),
        stop.clone(),
    );
    let mut last = moli_core::now_ms();
    for quantity in [100.0, 100.5, 101.0] {
        tokio::time::timeout(Duration::from_secs(2), async {
            while moli_core::now_ms() <= last {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let (ack, done) = oneshot::channel();
        tx.send((quantity, ack)).await.unwrap();
        done.await.unwrap();
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                let info = energy.summary().await.unwrap();
                if info.periodic[0].source_kwh == Some(quantity) {
                    last = info.periodic[0].consumed_at.unwrap();
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }
    let summary = energy.summary().await.unwrap();
    stop.cancel();
    driver.await.unwrap();
    facade.await.unwrap().unwrap();
    metering.await.unwrap();
    recording.await.unwrap().unwrap();
    transport.await.unwrap().unwrap();
    bus.stop().unwrap();
    let series = history
        .series("legacy:meter/index", 0, moli_core::now_ms() + 1, 10)
        .await
        .unwrap();
    let mut count = 0;
    loop {
        match events.try_recv() {
            Ok(Event::State { point, .. }) if point.as_str() == "legacy:meter/index" => count += 1,
            Ok(_) => {}
            Err(
                tokio::sync::broadcast::error::TryRecvError::Empty
                | tokio::sync::broadcast::error::TryRecvError::Closed,
            ) => break,
            Err(error) => panic!("invalid event witness: {error}"),
        }
    }
    drop(history);
    drop(energy);
    drop(hub);
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(count, 3);
    assert_eq!(series.total, 3);
    assert_eq!(series.raw.len(), 3);
    let quantity: f64 = [
        summary.periodic[0].current.as_ref(),
        summary.periodic[0].previous.as_ref(),
    ]
    .into_iter()
    .flatten()
    .filter_map(|window| window.kwh)
    .sum();
    assert!((quantity - 1.0).abs() < 1e-9);
}

#[tokio::test]
async fn v7_t13_ported_in_source_reaches_history_energy_once_without_val_feedback() {
    use moli_modules::{ModuleLink, plan::Module, wire::nonce};
    let dir = std::env::temp_dir().join(format!("moli-v7-ported-{}", nonce().unwrap()));
    std::fs::create_dir(&dir).unwrap();
    let hub = Hub::new(HubOptions::default()).unwrap();
    let mut events = hub.subscribe();
    let stop = CancellationToken::new();
    let (history, recording) =
        moli_history::History::start(&hub, &history_options(&dir), stop.clone()).unwrap();
    let config:moli_energy::Config=serde_json::from_value(serde_json::json!({"max_power_kw":1e9,"meter":[{"id":"index","name":"Index","point":"ported:meter/index","role":"total","reset":"never"}],"periodic":[{"id":"day","name":"Day","cycle":"day","meter":"index"}]})).unwrap();
    let (energy, metering) =
        moli_energy::Energy::start(&hub, &dir.join("energy.db"), config, stop.clone()).unwrap();
    let bus = moli_courtier::MqttBus::start().unwrap();
    let spec = Module {
        id: "ported".into(),
        kind: "ariston".into(),
        enabled: true,
        source_ref: "neutral_energy_contract_fixture".into(),
    };
    let (_, transport) = HubMqtt::start(
        hub.clone(),
        ModuleLink::Local(bus.link(moli_courtier::Role::Hub).unwrap()),
        vec![spec],
        stop.clone(),
    )
    .await
    .unwrap();
    let source = bus
        .link(moli_courtier::Role::Module {
            ids: vec!["ported".into()],
        })
        .unwrap();
    let writer = source.publisher();
    let generation = nonce().unwrap();
    publish_ported_description(&writer, &generation);
    publish_measurements(&writer, &generation, &energy).await;
    let summary = energy.summary().await.unwrap();
    stop.cancel();
    metering.await.unwrap();
    recording.await.unwrap().unwrap();
    transport.await.unwrap().unwrap();
    drop(source);
    bus.stop().unwrap();
    let series = history
        .series("ported:meter/index", 0, moli_core::now_ms() + 1, 10)
        .await
        .unwrap();
    let mut numeric = 0;
    loop {
        match events.try_recv() {
            Ok(Event::State { point, value, .. })
                if point.as_str() == "ported:meter/index" && value.as_f64().is_some() =>
            {
                numeric += 1;
            }
            Ok(_) => {}
            Err(
                tokio::sync::broadcast::error::TryRecvError::Empty
                | tokio::sync::broadcast::error::TryRecvError::Closed,
            ) => break,
            Err(error) => panic!("invalid event witness: {error}"),
        }
    }
    drop(energy);
    drop(history);
    drop(hub);
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(numeric, 3);
    assert_eq!(
        series
            .raw
            .iter()
            .filter(|(_, value)| value.as_f64().is_some())
            .count(),
        3
    );
    let quantity: f64 = [
        summary.periodic[0].current.as_ref(),
        summary.periodic[0].previous.as_ref(),
    ]
    .into_iter()
    .flatten()
    .filter_map(|window| window.kwh)
    .sum();
    assert!((quantity - 1.0).abs() < 1e-9);
}

fn history_options(directory: &std::path::Path) -> moli_history::Options {
    moli_history::Options {
        path: directory.join("history.db"),
        filter: moli_history::Filter::default(),
        retention: moli_history::Retention::uniform(30),
    }
}
fn publish_ported_description(writer: &moli_courtier::Publisher, generation: &str) {
    use moli_modules::wire::{Description, Frame, topic};
    // Neutral wire-boundary fixture, NOT an energy point invented in Ariston's
    // adapter/model. It supplies an explicit synthetic cumulative measurement.
    let description = Description {
        health: moli_modules::health::Health::default(),
        catalogues: vec![],
        devices: vec![Device {
            id: "ported:meter".into(),
            instance: "ported".into(),
            native_name: "Neutral energy fixture".into(),
            manufacturer: None,
            model: Some("Synthetic measured index".into()),
            description: None,
            native_room: None,
            members: vec![],
            points: vec![PointSpec {
                key: "index".into(),
                label: "Index".into(),
                kind: Kind::Numeric {
                    min: Some(0.0),
                    max: None,
                    step: None,
                },
                unit: Some(Unit::KiloWattHour),
                semantic: Semantic::Energy,
                access: Access {
                    read: true,
                    write: false,
                },
            }],
        }],
    };
    let cold = serde_json::to_vec(&description).unwrap();
    let total = u16::try_from(cold.len().div_ceil(768)).unwrap();
    for (index, bytes) in cold.chunks(768).enumerate() {
        writer
            .publish(
                &topic("in", "ported"),
                &Frame::Describe {
                    v: 1,
                    module: "ported".into(),
                    generation: generation.to_owned(),
                    catalogue: 1,
                    index: u16::try_from(index).unwrap(),
                    total,
                    bytes: bytes.to_vec(),
                }
                .encode()
                .unwrap(),
                false,
            )
            .unwrap();
    }
}

async fn publish_measurements(
    writer: &moli_courtier::Publisher,
    generation: &str,
    energy: &moli_energy::Energy,
) {
    use moli_modules::wire::{Frame, topic};
    let mut last = moli_core::now_ms();
    for (index, quantity) in [100.0, 100.5, 101.0].into_iter().enumerate() {
        tokio::time::timeout(Duration::from_secs(2), async {
            while moli_core::now_ms() <= last {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let frame = Frame::Observe {
            v: 1,
            module: "ported".into(),
            generation: generation.to_owned(),
            catalogue: 1,
            sequence: u64::try_from(index + 1).unwrap(),
            point: "ported:meter/index".into(),
            value: Value::Float(quantity),
            contact: u64::try_from(index + 1).unwrap(),
            cached: false,
            pulse: false,
            source_ms: moli_core::now_ms(),
        };
        writer
            .publish(&topic("in", "ported"), &frame.encode().unwrap(), false)
            .unwrap();
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                let info = energy.summary().await.unwrap();
                if info.periodic[0].source_kwh == Some(quantity) {
                    last = info.periodic[0].consumed_at.unwrap();
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }
}
