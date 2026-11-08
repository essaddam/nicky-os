use super::*;
use moli_runtime::{BoxFuture, Driver, DriverCtx, HubOptions, spawn_driver};
use std::sync::Mutex;
use tokio::sync::{mpsc, oneshot};

use crate::powercalc_test_support as support;

enum Update {
    Available(bool),
    Refresh(bool),
}
type FixtureMessage = (Update, oneshot::Sender<()>);
struct Light(Mutex<Option<mpsc::Receiver<FixtureMessage>>>);

impl Driver for Light {
    fn kind(&self) -> &'static str {
        "synthetic"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        let mut updates = self.0.lock().unwrap().take().expect("one synthetic run");
        Box::pin(async move {
            let view = support::view("LED1649C5", "IKEA", now_ms());
            let id = view.device.id.clone();
            ctx.upsert_device((*view.device).clone());
            ctx.ready();
            while let Some((update, reply)) = updates.recv().await {
                match update {
                    Update::Available(online) => ctx.set_availability(&id, online),
                    Update::Refresh(on) => {
                        ctx.set_availability(&id, true);
                        for (key, sample) in &view.state {
                            ctx.set_state(
                                &id,
                                key,
                                if key.as_ref() == "on" {
                                    Value::Bool(on)
                                } else {
                                    sample.value.clone()
                                },
                            );
                        }
                    }
                }
                let _ = reply.send(());
            }
            Ok(())
        })
    }
}

struct Fixture {
    energy: Energy,
    recorder: Recorder,
    updates: mpsc::Sender<FixtureMessage>,
    cancel: CancellationToken,
    driver: tokio::task::JoinHandle<()>,
    start: u64,
}

impl Fixture {
    async fn new(path: Option<&Path>) -> Self {
        let hub = Hub::new(HubOptions::default()).unwrap();
        let (updates, receiver) = mpsc::channel(4);
        let cancel = CancellationToken::new();
        let driver = spawn_driver(
            &hub,
            moli_core::InstanceId::from("synthetic"),
            Arc::new(Light(Mutex::new(Some(receiver)))),
            cancel.clone(),
        );
        let config: Config = serde_json::from_value(serde_json::json!({"meter":[
            {"id":"lamp","name":"Synthetic light","point":"synthetic:bulb/on","role":"appliance","estimate":true,"price":0.2},
            {"id":"grid","name":"Grid","point":"synthetic:grid/value","role":"grid"},
            {"id":"whole","name":"Whole","point":"synthetic:whole/value","role":"total"},
            {"id":"circuit","name":"Circuit","point":"synthetic:circuit/value","role":"circuit"}
        ]})).unwrap();
        config.check().unwrap();
        let store = Arc::new(path.map_or_else(Store::memory, |p| Store::open(p).unwrap()));
        let energy = Energy {
            inner: Arc::new(Inner {
                store: Arc::clone(&store),
                config: config.clone(),
                tz: TimeZone::get("UTC").unwrap(),
                hub: hub.clone(),
                periodic_slot: Arc::new(tokio::sync::Semaphore::new(1)),
            }),
        };
        let recorder = Recorder::new(hub, config, HashMap::new(), store);
        let mut fixture = Self {
            energy,
            recorder,
            updates,
            cancel,
            driver,
            start: 0,
        };
        fixture.update(Update::Refresh(true)).await;
        fixture.start = now_ms();
        fixture.recorder.started = fixture.start;
        fixture
    }

    async fn update(&self, update: Update) {
        let (send, receive) = oneshot::channel();
        self.updates.send((update, send)).await.unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(2), receive)
            .await
            .unwrap()
            .unwrap();
    }

    async fn tick(&mut self, now: u64) {
        self.recorder.hold_powers_at(None, now).await;
    }
    fn info(&self, now: u64) -> MeterInfo {
        self.energy
            .meters_at(now)
            .into_iter()
            .find(|m| m.id == "lamp")
            .unwrap()
    }
    fn kwh(&self) -> f64 {
        self.energy
            .inner
            .store
            .hours(0, i64::MAX as u64)
            .unwrap()
            .into_iter()
            .filter(|row| row.meter == "lamp")
            .map(|row| row.kwh)
            .sum()
    }
    fn power(&self, now: u64) -> Option<estimate::Power> {
        estimate::watts_at(
            &self.recorder.hub,
            &moli_core::DeviceId::from("synthetic:bulb"),
            now,
        )
    }
    async fn close(self) {
        self.cancel.cancel();
        tokio::time::timeout(std::time::Duration::from_secs(2), self.driver)
            .await
            .unwrap()
            .unwrap();
    }
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-9, "{actual} != {expected}");
}
#[allow(clippy::cast_precision_loss)]
fn energy(watts: f64, ms: u64) -> f64 {
    watts / 1000.0 * ms as f64 / meter::HOUR_MS as f64
}

#[tokio::test]
async fn powercalc_offline_keeps_cached_values_but_no_power_or_gap_consumption() {
    let mut f = Fixture::new(None).await;
    let start = f.start;
    let initial = f.power(start).unwrap();
    let cached = f
        .recorder
        .hub
        .state(&PointId::from("synthetic:bulb/on"))
        .unwrap();
    f.tick(start).await;
    f.update(Update::Available(false)).await;
    let loss = start + 60_000;
    f.tick(loss).await;
    let before_gap = f.kwh();
    close(before_gap, energy(initial.watts, 60_000));
    for index in 1..=4 {
        let now = loss + index * 300_000;
        f.tick(now).await;
        let info = f.info(now);
        assert!(info.estimated);
        assert!(info.power_w.is_none() && info.power_ts.is_none());
        close(f.kwh(), before_gap);
    }
    assert_eq!(
        f.recorder
            .hub
            .state(&PointId::from("synthetic:bulb/on"))
            .unwrap(),
        cached
    );
    // Force a genuinely new observation timestamp, without a long timer.
    tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    f.update(Update::Refresh(true)).await;
    let resume = loss + 4 * 300_000;
    // A long missing interval cannot be recovered from these still-old clock
    // readings: only observations that are valid at the chosen instant count.
    assert!(f.power(resume).is_none());
    f.tick(resume).await;
    close(f.kwh(), before_gap);
    f.close().await;
}

#[tokio::test]
async fn powercalc_silence_expires_at_source_deadline_and_valid_return_does_not_backfill() {
    let mut f = Fixture::new(None).await;
    let start = f.start;
    let first = f.power(start).unwrap();
    f.tick(start).await;
    f.tick(first.valid_until).await;
    let known = energy(first.watts, first.valid_until - start);
    close(f.kwh(), known);
    assert!(f.info(first.valid_until).power_w.is_none());
    f.tick(first.valid_until + 1).await;
    close(f.kwh(), known);
    tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    f.update(Update::Refresh(true)).await;
    let resumed_at = first.valid_until + 1;
    let resumed = f.power(resumed_at).unwrap();
    assert!(resumed.ts > first.ts);
    assert!(resumed.valid_until > resumed_at);
    f.tick(resumed_at).await;
    close(f.kwh(), known);
    assert_eq!(f.info(resumed_at).power_ts, Some(resumed.ts));
    f.tick(resumed.valid_until + 1).await;
    close(
        f.kwh(),
        known + energy(resumed.watts, resumed.valid_until - resumed_at),
    );
    f.close().await;
}

#[tokio::test]
async fn powercalc_standby_is_known_and_estimates_never_increase_measured_total_or_rest() {
    let mut f = Fixture::new(None).await;
    f.update(Update::Refresh(false)).await;
    let start = now_ms();
    f.recorder.started = start;
    let power = f.power(start).unwrap();
    close(power.watts, 0.4);
    f.tick(start).await;
    f.tick(start + 60_000).await;
    close(f.kwh(), energy(0.4, 60_000));
    for (id, kwh) in [("grid", 10.0), ("whole", 8.0), ("circuit", 3.0)] {
        f.energy
            .inner
            .store
            .record(
                id,
                Reading { kwh, ts: start },
                &[HourRow {
                    meter: id.into(),
                    hour: meter::hour_of(start),
                    kwh,
                    cost: Some(kwh * 0.2),
                }],
            )
            .unwrap();
    }
    let rows = f.energy.inner.store.hours(0, i64::MAX as u64).unwrap();
    let period = Period::of(&f.energy.inner.config, &rows, 0, i64::MAX as u64);
    close(period.total.kwh, 10.0);
    close(period.unmeasured.unwrap().kwh, 5.0);
    // The measured integration path still accepts an actual numeric zero.
    let mut measured = Integral::default();
    measured.observe(Some(0.0), start, start);
    close(measured.observe(Some(0.0), start + 60_000, start).kwh, 0.0);
    f.close().await;
}

#[tokio::test]
async fn powercalc_failed_write_retains_only_the_known_pending_interval() {
    let dir = std::env::temp_dir().join(format!("moli-powercalc-pending-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("energy.db");
    let mut f = Fixture::new(Some(&path)).await;
    let start = f.start;
    let power = f.power(start).unwrap();
    f.tick(start).await;
    let external = rusqlite::Connection::open(&path).unwrap();
    external.execute_batch("CREATE TRIGGER fail_powercalc BEFORE INSERT ON energy_hour BEGIN SELECT RAISE(ABORT,'synthetic failure'); END").unwrap();
    f.update(Update::Available(false)).await;
    f.tick(start + 60_000).await;
    assert!(f.energy.inner.store.writes().1 > 0);
    close(f.kwh(), 0.0);
    f.tick(start + 600_000).await;
    close(f.kwh(), 0.0);
    external
        .execute_batch("DROP TRIGGER fail_powercalc")
        .unwrap();
    f.tick(start + 1_200_000).await;
    let known = energy(power.watts, 60_000);
    close(f.kwh(), known);
    f.tick(start + 1_500_000).await;
    close(f.kwh(), known);
    f.close().await;
    drop(external);
    std::fs::remove_dir_all(dir).unwrap();
}
