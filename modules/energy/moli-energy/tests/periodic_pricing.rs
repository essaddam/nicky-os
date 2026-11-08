//! Fixed-price product regressions through the real Hub/recorder and reopen.
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use moli_core::{Access, Device, Kind, PointSpec, Semantic, Unit, Value, now_ms};
use moli_energy::{Config, Energy};
use moli_runtime::{BoxFuture, Driver, DriverCtx, Hub, HubOptions, spawn_driver};
use serde_json::{Value as Json, json};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

type Update = (f64, oneshot::Sender<()>);
struct Meter {
    ready: Mutex<Option<oneshot::Sender<()>>>,
    updates: Mutex<Option<mpsc::Receiver<Update>>>,
}
impl Driver for Meter {
    fn kind(&self) -> &'static str {
        "synthetic"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        let mut updates = self.updates.lock().unwrap().take().unwrap();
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
            ctx.set_availability(&id, true);
            ctx.ready();
            let _ = self.ready.lock().unwrap().take().unwrap().send(());
            while let Some((value, ack)) = updates.recv().await {
                ctx.pulse_state(&id, "index", Value::Float(value));
                let _ = ack.send(());
            }
            Ok(())
        })
    }
}

struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("moli-pricing-product-{}-{n}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn config(price: Option<f64>) -> Config {
    serde_json::from_value(json!({
        "currency":"EUR",
        "tariff":{"period":"synthetic:meter/unobserved_tariff","prices":{"peak":0.9}},
        "meter":[{"id":"index","name":"Index","point":"synthetic:meter/index","role":"total","reset":"never","price":price}],
        "periodic":[{"id":"day","name":"Daily","meter":"index","cycle":"day"},
                    {"id":"month","name":"Monthly","meter":"index","cycle":"month"}]
    })).unwrap()
}

async fn clock_after(ts: u64) {
    tokio::time::timeout(Duration::from_secs(2), async {
        while now_ms() <= ts {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the source clock must move beyond the last real timestamp");
}

async fn consumed(energy: &Energy, ts: u64, kwh: f64) -> Json {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let summary = serde_json::to_value(energy.summary().await.unwrap()).unwrap();
            if summary["periodic"].as_array().is_some_and(|rows| {
                rows.len() == 2
                    && rows.iter().all(|row| {
                        row["consumed_at"].as_u64() == Some(ts)
                            && row["source_kwh"].as_f64() == Some(kwh)
                    })
            }) {
                return summary;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("each publication must actually be consumed before the next update")
}

async fn harvest(tasks: impl IntoIterator<Item = tokio::task::JoinHandle<()>>) {
    let mut errors = Vec::new();
    for mut task in tasks {
        match tokio::time::timeout(Duration::from_secs(5), &mut task).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => errors.push(error.to_string()),
            Err(_) => {
                task.abort();
                let _ = task.await;
                errors.push("owned task did not stop within its deadline".into());
            }
        }
    }
    assert!(errors.is_empty(), "task collection failed: {errors:?}");
}

async fn record_and_reopen(price: Option<f64>) -> (Json, Json) {
    let dir = Directory::new();
    let path = dir.0.join("energy.db");
    let hub = Hub::new(HubOptions::default()).unwrap();
    let recorder_stop = CancellationToken::new();
    let (energy, recorder) =
        Energy::start(&hub, &path, config(price), recorder_stop.clone()).unwrap();
    let driver_stop = CancellationToken::new();
    let (tx, rx) = mpsc::channel(2);
    let (ready, ready_rx) = oneshot::channel();
    let driver = spawn_driver(
        &hub,
        "synthetic".into(),
        Arc::new(Meter {
            ready: Mutex::new(Some(ready)),
            updates: Mutex::new(Some(rx)),
        }),
        driver_stop.clone(),
    );
    let work_energy = energy.clone();
    let work_hub = hub.clone();
    let mut work = tokio::spawn(async move {
        ready_rx.await.unwrap();
        let mut previous = now_ms();
        let mut summary = Json::Null;
        for value in [100.0, 100.5] {
            clock_after(previous).await;
            let (ack, wait) = oneshot::channel();
            tx.send((value, ack)).await.unwrap();
            wait.await.unwrap();
            let sample = work_hub.state(&"synthetic:meter/index".into()).unwrap();
            previous = sample.ts;
            summary = consumed(&work_energy, sample.ts, value).await;
        }
        summary
    });
    let outcome = tokio::time::timeout(Duration::from_secs(12), &mut work).await;
    if outcome.is_err() {
        work.abort();
        let _ = work.await;
    }
    recorder_stop.cancel();
    driver_stop.cancel();
    harvest([recorder, driver]).await;
    drop(energy);
    let summary = outcome
        .expect("bounded product scenario")
        .expect("product scenario task");
    let stop = CancellationToken::new();
    let (energy, recorder) = Energy::start(&hub, &path, config(price), stop.clone()).unwrap();
    let resumed = serde_json::to_value(energy.summary().await.unwrap()).unwrap();
    stop.cancel();
    harvest([recorder]).await;
    drop(energy);
    // Assertions on the feature happen only after all owned tasks are harvested.
    (summary, resumed)
}

fn windows(row: &Json) -> impl Iterator<Item = &Json> {
    [&row["current"], &row["previous"]]
        .into_iter()
        .filter(|w| w["kwh"].is_number())
}

#[tokio::test]
async fn fixed_price_reaches_both_cycles_and_survives_reopen() {
    let (summary, resumed) = record_and_reopen(Some(0.2)).await;
    for (row, after) in summary["periodic"]
        .as_array()
        .unwrap()
        .iter()
        .zip(resumed["periodic"].as_array().unwrap())
    {
        assert_eq!(
            windows(row)
                .map(|w| w["kwh"].as_f64().unwrap())
                .sum::<f64>(),
            0.5
        );
        let costs: Vec<_> = windows(row)
            .map(|w| {
                w["cost"]
                    .as_f64()
                    .expect("configured fixed price must produce a durable numeric cost")
            })
            .collect();
        assert!((costs.iter().sum::<f64>() - 0.1).abs() < 1e-10);
        assert_eq!(row["pricing"]["currency"], "EUR");
        assert_eq!(row["pricing"]["applied_price"], 0.2);
        assert_eq!(after["pricing"], row["pricing"]);
        assert_eq!(after["sequence"], row["sequence"]);
        assert_eq!(after["consumed_at"], row["consumed_at"]);
        assert_eq!(after["current"], row["current"]);
        assert_eq!(after["previous"], row["previous"]);
    }
}

#[tokio::test]
async fn absent_price_is_nullable_and_does_not_use_the_hourly_tariff_table() {
    let (summary, resumed) = record_and_reopen(None).await;
    for row in summary["periodic"].as_array().unwrap() {
        assert_eq!(
            windows(row)
                .map(|w| w["kwh"].as_f64().unwrap())
                .sum::<f64>(),
            0.5
        );
        for w in windows(row) {
            assert_eq!(w.get("cost"), Some(&Json::Null));
        }
        assert_eq!(row["pricing"]["status"], "unconfigured");
    }
    assert_eq!(summary["today"]["total"]["kwh"], 0.0);
    assert_eq!(
        resumed["periodic"][0]["pricing"],
        summary["periodic"][0]["pricing"]
    );
}

#[tokio::test]
async fn explicit_zero_price_keeps_a_known_zero_cost() {
    let (summary, _) = record_and_reopen(Some(0.0)).await;
    for row in summary["periodic"].as_array().unwrap() {
        for w in windows(row) {
            assert_eq!(w.get("cost"), Some(&json!(0.0)));
        }
        assert_eq!(row["pricing"]["status"], "ready");
    }
}
