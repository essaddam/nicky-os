//! Owned product regressions. Prepared only; execution needs a separate allocation.
use std::time::Duration;

use moli_core::{Access, Device, InstanceId, Kind, PointSpec, Semantic, Unit};
use moli_energy::periodic_operations::OperationRequest;
use moli_energy::{Config, Energy};
use moli_runtime::{BoxFuture, Driver, DriverCtx, spawn_driver};
use moli_runtime::{Hub, HubOptions};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

fn config() -> Config {
    serde_json::from_value(json!({"periodic":[{
        "id":"delta_day","name":"Daily deltas","cycle":"day",
        "delta":{"producer":"synthetic_source","price":0.2}
    }]}))
    .unwrap()
}

fn operation(value: Value) -> OperationRequest {
    serde_json::from_value(value).unwrap()
}

fn path(label: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "moli-owned-{label}-{}-{}",
        std::process::id(),
        moli_core::now_ms()
    ))
}

#[test]
fn owned_periodic_config_is_explicit_and_does_not_create_an_hourly_meter() {
    let c = config();
    assert!(
        c.check().is_ok(),
        "a delta source needs no fictitious cumulative meter"
    );
    assert!(c.meters.is_empty());
    let mut raw = json!({"periodic":[{
        "id":"d","name":"D","cycle":"day","meter":"index",
        "delta":{"producer":"synthetic_source"}
    }]});
    let invalid: Config = serde_json::from_value(raw.clone()).unwrap();
    assert!(
        invalid.check().is_err(),
        "meter and delta are mutually exclusive"
    );
    raw["periodic"][0].as_object_mut().unwrap().remove("meter");
    raw["periodic"][0]["delta"]["producer"] = json!("bad producer");
    assert!(
        serde_json::from_value::<Config>(raw)
            .unwrap()
            .check()
            .is_err()
    );
}

#[tokio::test]
async fn owned_periodic_delta_receipt_survives_reopen_and_duplicate_delivery() {
    let directory = path("delivery");
    let db = directory.join("energy.db");
    let hub = Hub::new(HubOptions::default()).unwrap();
    let stop = CancellationToken::new();
    let (energy, recorder) = Energy::start(&hub, &db, config(), stop.clone()).unwrap();
    let view = energy
        .periodic_control("delta_day".into(), None)
        .await
        .unwrap();
    let ts = view.activated_at + 1;
    tokio::time::timeout(Duration::from_secs(2), async {
        while moli_core::now_ms() < ts {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let first = operation(json!({"kind":"delta_sample","producer":"synthetic_source",
        "delivery_sequence":1,"ts":ts,"kwh":0.3}));
    let second = operation(json!({"kind":"delta_sample","producer":"synthetic_source",
        "delivery_sequence":2,"ts":ts,"kwh":0.2}));
    let accepted = energy
        .periodic_operation("delta_day".into(), first.clone())
        .await;
    let next = energy
        .periodic_operation("delta_day".into(), second.clone())
        .await;
    let duplicate = energy
        .periodic_operation("delta_day".into(), second.clone())
        .await;
    let summary = energy.summary().await;
    stop.cancel();
    recorder.await.unwrap();
    drop(energy);
    let stop = CancellationToken::new();
    let (energy, recorder) = Energy::start(&hub, &db, config(), stop.clone()).unwrap();
    let recovered = energy.periodic_operation("delta_day".into(), second).await;
    let old = energy.periodic_operation("delta_day".into(), first).await;
    stop.cancel();
    recorder.await.unwrap();
    drop(energy);
    std::fs::remove_dir_all(directory).unwrap();
    assert!(!accepted.unwrap().duplicate);
    assert!(!next.unwrap().duplicate);
    assert!(duplicate.unwrap().duplicate);
    assert!(recovered.unwrap().duplicate);
    assert!(old.is_err(), "older receipts are not silently recreated");
    let row = &summary.unwrap().periodic[0];
    let quantity: f64 = [row.current.as_ref(), row.previous.as_ref()]
        .into_iter()
        .flatten()
        .filter_map(|w| w.kwh)
        .sum();
    assert_eq!(quantity, 0.5);
    assert_eq!(row.source, moli_energy::periodic::Source::Delta);
    assert!(row.point.is_none());
    assert!(row.source_kwh.is_none());
}

#[tokio::test]
async fn owned_periodic_gap_is_absence_and_reading_a_cursor_never_writes() {
    let directory = path("gap");
    let hub = Hub::new(HubOptions::default()).unwrap();
    let stop = CancellationToken::new();
    let (energy, recorder) =
        Energy::start(&hub, &directory.join("energy.db"), config(), stop.clone()).unwrap();
    let before = energy
        .periodic_control("delta_day".into(), None)
        .await
        .unwrap();
    let ts = before.activated_at + 1;
    tokio::time::timeout(Duration::from_secs(2), async {
        while moli_core::now_ms() < ts {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let gap = energy
        .periodic_operation(
            "delta_day".into(),
            operation(json!({
                "kind":"delta_gap","producer":"synthetic_source","delivery_sequence":1,"ts":ts
            })),
        )
        .await;
    let first = energy.periodic_control("delta_day".into(), None).await;
    let again = energy.periodic_control("delta_day".into(), None).await;
    let summary = energy.summary().await;
    stop.cancel();
    recorder.await.unwrap();
    drop(energy);
    std::fs::remove_dir_all(directory).unwrap();
    assert!(!gap.unwrap().state.available);
    assert_eq!(
        serde_json::to_value(first.unwrap()).unwrap(),
        serde_json::to_value(again.unwrap()).unwrap()
    );
    let row = &summary.unwrap().periodic[0];
    assert!(row.current.as_ref().unwrap().kwh.is_none());
    assert!(!row.source_available);
    assert_eq!(
        row.pricing.status, "pending",
        "Gap never promotes the configured price"
    );
}

type Update = (f64, bool, oneshot::Sender<()>);
struct Meter(Mutex<Option<mpsc::Receiver<Update>>>);
impl Driver for Meter {
    fn kind(&self) -> &'static str {
        "synthetic"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        let mut updates = self.0.lock().unwrap().take().unwrap();
        Box::pin(async move {
            while let Some((raw, wh, ack)) = updates.recv().await {
                let id = ctx.device_id("meter");
                ctx.upsert_device(Device {
                    id: id.clone(),
                    instance: ctx.instance().clone(),
                    native_name: "Synthetic meter".into(),
                    manufacturer: None,
                    model: Some(if wh { "M2" } else { "M1" }.into()),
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
                        unit: Some(if wh {
                            Unit::WattHour
                        } else {
                            Unit::KiloWattHour
                        }),
                        access: Access {
                            read: true,
                            write: false,
                        },
                    }],
                });
                ctx.ready();
                ctx.set_availability(&id, true);
                ctx.pulse_state(&id, "index", moli_core::Value::Float(raw));
                let _ = ack.send(());
            }
            Ok(())
        })
    }
}
async fn publish(tx: &mpsc::Sender<Update>, after: u64, raw: f64, wh: bool) {
    tokio::time::timeout(Duration::from_secs(2), async {
        while moli_core::now_ms() <= after {
            tokio::task::yield_now().await;
        }
        let (ack, done) = oneshot::channel();
        tx.send((raw, wh, ack)).await.unwrap();
        done.await.unwrap();
    })
    .await
    .unwrap();
}
async fn consumed(energy: &Energy, value: f64) -> moli_energy::periodic_operations::ControlView {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(view) = energy.periodic_control("day".into(), None).await
                && view
                    .state
                    .as_ref()
                    .and_then(|s| s.source_kwh)
                    .is_some_and(|v| (v - value).abs() < 1e-9)
            {
                return view;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn owned_periodic_real_capture_reset_and_unit_replacement_preserve_acquired_energy() {
    let directory = path("reset-r1");
    let hub = Hub::new(HubOptions::default()).unwrap();
    let cancel = CancellationToken::new();
    // Synthetic capacity permits deterministic short intervals; no physical budget is claimed.
    let config:Config=serde_json::from_value(json!({"max_power_kw":1e9,
        "meter":[{"id":"index","name":"Index","point":"synthetic:meter/index","role":"total","reset":"never","price":0.2}],
        "periodic":[{"id":"day","name":"Daily","cycle":"day","meter":"index"}]})).unwrap();
    let (energy, recorder) =
        Energy::start(&hub, &directory.join("energy.db"), config, cancel.clone()).unwrap();
    let (tx, rx) = mpsc::channel(2);
    let driver = spawn_driver(
        &hub,
        InstanceId::from("synthetic"),
        Arc::new(Meter(Mutex::new(Some(rx)))),
        cancel.clone(),
    );
    let work_energy = energy.clone();
    let work_tx = tx.clone();
    let mut work = tokio::spawn(async move {
        let energy = work_energy;
        let tx = work_tx;
        let activated = energy
            .periodic_control("day".into(), None)
            .await
            .unwrap()
            .activated_at;
        publish(&tx, activated, 100.0, false).await;
        let anchor = consumed(&energy, 100.0).await;
        publish(&tx, anchor.state.unwrap().ts, 100.5, false).await;
        let measured = consumed(&energy, 100.5).await;
        publish(&tx, measured.state.unwrap().ts, 50_000.0, true).await;
        let mut view = energy.periodic_control("day".into(), None).await.unwrap();
        let candidate = view.reset_candidate.take().unwrap();
        assert_eq!(candidate.descriptor.unit, "Wh");
        assert!((candidate.kwh - 50.0).abs() < 1e-9);
        let denied = energy
            .periodic_operation(
                "day".into(),
                OperationRequest::Reset {
                    request_id: "replacement".into(),
                    expected_revision: 0,
                    candidate: candidate.clone(),
                    accept_replacement: false,
                },
            )
            .await;
        let reset = OperationRequest::Reset {
            request_id: "replacement".into(),
            expected_revision: 0,
            candidate: candidate.clone(),
            accept_replacement: true,
        };
        let receipt = energy.periodic_operation("day".into(), reset.clone()).await;
        publish(&tx, candidate.ts, 50_200.0, true).await;
        let last = consumed(&energy, 50.2).await;
        let retry = energy.periodic_operation("day".into(), reset).await;
        let summary = energy.summary().await;
        (denied, receipt, last, retry, summary)
    });
    let result = tokio::time::timeout(Duration::from_secs(20), &mut work).await;
    if result.is_err() {
        work.abort();
        let _ = work.await;
    }
    cancel.cancel();
    let mut collected = true;
    for mut task in [recorder, driver] {
        match tokio::time::timeout(Duration::from_secs(5), &mut task).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => collected = false,
            Err(_) => {
                task.abort();
                let _ = task.await;
                collected = false;
            }
        }
    }
    drop(energy);
    std::fs::remove_dir_all(directory).unwrap();
    assert!(collected);
    let (denied, receipt, last, retry, summary) = result.unwrap().unwrap();
    assert!(denied.is_err());
    assert_eq!(receipt.unwrap().state.resets, 1);
    assert!(retry.unwrap().duplicate);
    assert_eq!(last.control_revision, 1);
    let row = &summary.unwrap().periodic[0];
    let quantity: f64 = [row.current.as_ref(), row.previous.as_ref()]
        .into_iter()
        .flatten()
        .filter_map(|w| w.kwh)
        .sum();
    assert!((quantity - 0.7).abs() < 1e-9);
    assert!(row.current.as_ref().unwrap().partial);
}

#[tokio::test]
async fn owned_periodic_abandoned_caller_keeps_admission_until_durable_completion() {
    let directory = path("admission");
    let db = directory.join("energy.db");
    let hub = Hub::new(HubOptions::default()).unwrap();
    let cancel = CancellationToken::new();
    let (energy, mut recorder) = Energy::start(&hub, &db, config(), cancel.clone()).unwrap();
    let view = energy
        .periodic_control("delta_day".into(), None)
        .await
        .unwrap();
    let ts = view.activated_at + 1;
    while moli_core::now_ms() < ts {
        tokio::task::yield_now().await;
    }
    let lock = rusqlite::Connection::open(&db).unwrap();
    lock.execute_batch("BEGIN IMMEDIATE").unwrap();
    let request = operation(
        json!({"kind":"delta_sample","producer":"synthetic_source","delivery_sequence":1,"ts":ts,"kwh":0.3}),
    );
    let worker = energy.clone();
    let (entered, admission) = oneshot::channel();
    let mut write = tokio::spawn(async move {
        let operation = worker.periodic_operation("delta_day".into(), request);
        tokio::pin!(operation);
        // Poll the writer before any GET can take its admission credit. The
        // external SQL lock keeps admitted work pending at its first await.
        tokio::select! {
            biased;
            result = &mut operation => return result,
            () = tokio::task::yield_now() => {}
        }
        let _ = entered.send(());
        operation.await
    });
    let admitted = tokio::time::timeout(Duration::from_secs(3), admission)
        .await
        .is_ok_and(|result| result.is_ok());
    let before_abandon_busy = matches!(
        energy.periodic_control("delta_day".into(), None).await,
        Err(moli_energy::EnergyError::Periodic(
            moli_energy::periodic::Rejected::Busy
        ))
    );
    write.abort();
    let cancelled = (&mut write).await;
    let still_busy = matches!(
        energy.periodic_control("delta_day".into(), None).await,
        Err(moli_energy::EnergyError::Periodic(
            moli_energy::periodic::Rejected::Busy
        ))
    );
    lock.execute_batch("ROLLBACK").unwrap();
    drop(lock);
    let finished = tokio::time::timeout(Duration::from_secs(12), async {
        loop {
            if let Ok(view) = energy.periodic_control("delta_day".into(), None).await
                && view.delivery_sequence == Some(1)
            {
                return view;
            }
            tokio::task::yield_now().await;
        }
    })
    .await;
    cancel.cancel();
    let collected =
        if let Ok(result) = tokio::time::timeout(Duration::from_secs(5), &mut recorder).await {
            result.is_ok()
        } else {
            recorder.abort();
            let _ = recorder.await;
            false
        };
    drop(energy);
    // A timed-out write can outlive its abandoned async caller. Keep its
    // artifacts unless durable completion and clean recorder exit are known.
    if finished.is_ok() && collected {
        std::fs::remove_dir_all(directory).unwrap();
    }
    assert!(admitted);
    assert!(before_abandon_busy);
    assert!(cancelled.unwrap_err().is_cancelled());
    assert!(still_busy);
    assert!(collected);
    assert_eq!(finished.unwrap().delivery_sequence, Some(1));
}
