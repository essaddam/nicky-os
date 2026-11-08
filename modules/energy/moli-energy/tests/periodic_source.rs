//! Public product regressions: real driver -> Hub -> recorder -> durable summary.
use std::sync::{Arc, Mutex};
use std::time::Duration;

use moli_core::{Access, Device, InstanceId, Kind, PointSpec, Semantic, Unit, Value};
use moli_energy::{Config, Energy};
use moli_runtime::{BoxFuture, Driver, DriverCtx, Hub, HubOptions, spawn_driver};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

type Message = (Option<f64>, oneshot::Sender<()>);
struct Meter(Mutex<Option<mpsc::Receiver<Message>>>);
impl Driver for Meter {
    fn kind(&self) -> &'static str {
        "synthetic"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        let mut updates = self.0.lock().unwrap().take().unwrap();
        Box::pin(async move {
            let id = ctx.device_id("meter");
            ctx.upsert_device(Device {
                id: id.clone(),
                instance: ctx.instance().clone(),
                native_name: "Meter".into(),
                manufacturer: None,
                model: Some("Synthetic index".into()),
                description: None,
                native_room: None,
                members: vec![],
                points: vec![PointSpec {
                    key: "index".into(),
                    label: "Index".into(),
                    semantic: Semantic::Energy,
                    kind: Kind::Numeric {
                        min: Some(0.0),
                        max: None,
                        step: None,
                    },
                    unit: Some(Unit::KiloWattHour),
                    access: Access {
                        read: true,
                        write: false,
                    },
                }],
            });
            ctx.ready();
            while let Some((value, ack)) = updates.recv().await {
                ctx.set_availability(&id, value.is_some());
                if let Some(value) = value {
                    ctx.pulse_state(&id, "index", Value::Float(value));
                }
                let _ = ack.send(());
            }
            Ok(())
        })
    }
}
fn config() -> Config {
    serde_json::from_value(serde_json::json!({
        "tariff": { "period":"synthetic:meter/tariff", "prices":{"peak":0.2} },
        "meter":[{"id":"index","name":"Index","point":"synthetic:meter/index","role":"total","reset":"never"}],
        "periodic":[{"id":"day","name":"Daily","meter":"index","cycle":"day"},
                    {"id":"month","name":"Monthly","meter":"index","cycle":"month"}]
    })).unwrap()
}
async fn send(tx: &mpsc::Sender<Message>, value: Option<f64>) {
    // Driver timestamps must be strictly later than activation/last observation.
    tokio::time::sleep(Duration::from_millis(3)).await;
    let (ack, wait) = oneshot::channel();
    tx.send((value, ack)).await.unwrap();
    tokio::time::timeout(Duration::from_secs(2), wait)
        .await
        .unwrap()
        .unwrap();
}
async fn wait_sequence(energy: &Energy, sequence: u64) -> serde_json::Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let s = serde_json::to_value(energy.summary().await.unwrap()).unwrap();
            if s["periodic"]
                .as_array()
                .is_some_and(|rows| rows.iter().all(|r| r["sequence"] == sequence))
            {
                return s;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
}
fn known(row: &serde_json::Value) -> f64 {
    ["current", "previous"]
        .iter()
        .filter_map(|key| row[key]["kwh"].as_f64())
        .sum()
}
#[tokio::test]
async fn two_cycles_count_without_a_tariff_and_restart_without_reconsuming_cache() {
    let dir = std::env::temp_dir().join(format!(
        "moli-periodic-product-{}-{}",
        std::process::id(),
        moli_core::now_ms()
    ));
    let path = dir.join("energy.db");
    let hub = Hub::new(HubOptions::default()).unwrap();
    let cancel = CancellationToken::new();
    let (energy, recorder) = Energy::start(&hub, &path, config(), cancel.clone()).unwrap();
    let (tx, rx) = mpsc::channel(4);
    let driver = spawn_driver(
        &hub,
        InstanceId::from("synthetic"),
        Arc::new(Meter(Mutex::new(Some(rx)))),
        cancel.clone(),
    );
    send(&tx, Some(100.0)).await;
    let anchor = wait_sequence(&energy, 1).await;
    assert!(anchor["periodic"][0]["current"]["kwh"].is_null());
    send(&tx, Some(100.0)).await;
    let zero = wait_sequence(&energy, 2).await;
    assert_eq!(known(&zero["periodic"][0]), 0.0);
    send(&tx, Some(100.5)).await;
    let summary = wait_sequence(&energy, 3).await;
    for row in summary["periodic"].as_array().unwrap() {
        assert_eq!(known(row), 0.5);
        assert!(row["current"]["partial"] == true || row["previous"]["partial"] == true);
    }
    // Unknown tariff still prevents the legacy hourly recorder: derived totals
    // are independent and cannot become another measured total.
    assert_eq!(summary["today"]["total"]["kwh"], 0.0);
    cancel.cancel();
    recorder.await.unwrap();
    driver.await.unwrap();
    drop(energy);
    let stop = CancellationToken::new();
    let (energy, recorder) = Energy::start(&hub, &path, config(), stop.clone()).unwrap();
    let resumed = wait_sequence(&energy, 3).await;
    assert_eq!(known(&resumed["periodic"][0]), 0.5);
    stop.cancel();
    recorder.await.unwrap();
    drop(energy);
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn config_refuses_unsupported_sources_and_duplicate_ids() {
    for change in [
        serde_json::json!({"integrate":true}),
        serde_json::json!({"estimate":true,"role":"appliance"}),
        serde_json::json!({"reset":"auto"}),
        serde_json::json!({"period":"peak"}),
    ] {
        let mut raw = serde_json::to_value(serde_json::json!({
            "meter":[{"id":"index","name":"Index","point":"synthetic:meter/index","role":"total","reset":"never"}],
            "periodic":[{"id":"day","name":"Daily","meter":"index","cycle":"day"}]
        })).unwrap();
        for (k, v) in change.as_object().unwrap() {
            raw["meter"][0][k] = v.clone();
        }
        assert!(
            serde_json::from_value::<Config>(raw)
                .unwrap()
                .check()
                .is_err()
        );
    }
    let mut c = config();
    c.periodic.push(c.periodic[0].clone());
    assert!(c.check().is_err());
}

#[tokio::test]
async fn product_glitch_restart_and_offline_return() {
    let dir = std::env::temp_dir().join(format!(
        "moli-periodic-glitch-{}-{}",
        std::process::id(),
        moli_core::now_ms()
    ));
    let path = dir.join("energy.db");
    let hub = Hub::new(HubOptions::default()).unwrap();
    let driver_stop = CancellationToken::new();
    let (tx, rx) = mpsc::channel(4);
    let cancel = CancellationToken::new();
    let (energy, recorder) = Energy::start(&hub, &path, config(), cancel.clone()).unwrap();
    let driver = spawn_driver(
        &hub,
        InstanceId::from("synthetic"),
        Arc::new(Meter(Mutex::new(Some(rx)))),
        driver_stop.clone(),
    );
    send(&tx, Some(100.0)).await;
    wait_sequence(&energy, 1).await;
    send(&tx, Some(99.0)).await;
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let s = serde_json::to_value(energy.summary().await.unwrap()).unwrap();
            if s["periodic"][0]["status"] == "suspect" {
                assert_eq!(s["periodic"][0]["sequence"], 1);
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    cancel.cancel();
    recorder.await.unwrap();
    drop(energy);
    let cancel = CancellationToken::new();
    let (energy, recorder) = Energy::start(&hub, &path, config(), cancel.clone()).unwrap();
    wait_sequence(&energy, 1).await;
    send(&tx, Some(101.0)).await;
    let recovered = wait_sequence(&energy, 2).await;
    assert_eq!(known(&recovered["periodic"][0]), 1.0);
    send(&tx, None).await;
    let offline = serde_json::to_value(energy.summary().await.unwrap()).unwrap();
    assert_eq!(offline["periodic"][0]["source_available"], false);
    assert_eq!(known(&offline["periodic"][0]), 1.0);
    send(&tx, Some(101.5)).await;
    wait_sequence(&energy, 3).await;
    // Publication ACK does not acknowledge recorder ingestion. The deterministic
    // Rebase case awaits each coherent observation in periodic_source_r1 tests.
    cancel.cancel();
    driver_stop.cancel();
    recorder.await.unwrap();
    driver.await.unwrap();
    drop(energy);
    std::fs::remove_dir_all(dir).unwrap();
}
#[tokio::test]
async fn old_toml_configuration_serializes_without_a_periodic_field() {
    let config: Config = toml::from_str("timezone = 'UTC'").unwrap();
    let dir = std::env::temp_dir().join(format!(
        "moli-periodic-empty-{}-{}",
        std::process::id(),
        moli_core::now_ms()
    ));
    let hub = Hub::new(HubOptions::default()).unwrap();
    let cancel = CancellationToken::new();
    let (energy, recorder) =
        Energy::start(&hub, &dir.join("energy.db"), config, cancel.clone()).unwrap();
    assert!(
        serde_json::to_value(energy.summary().await.unwrap())
            .unwrap()
            .get("periodic")
            .is_none()
    );
    cancel.cancel();
    recorder.await.unwrap();
    drop(energy);
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn toml_declares_day_and_month_without_an_implicit_delta_mode() {
    let c: Config = toml::from_str(
        r#"
        [[meter]]
        id = "index"
        name = "Measured index"
        point = "synthetic:meter/index"
        role = "total"
        reset = "never"
        [[periodic]]
        id = "day"
        name = "Daily"
        meter = "index"
        cycle = "day"
        [[periodic]]
        id = "month"
        name = "Monthly"
        meter = "index"
        cycle = "month"
    "#,
    )
    .unwrap();
    c.check().unwrap();
    assert_eq!(c.periodic.len(), 2);
}
