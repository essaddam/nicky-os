use anyhow::Result;
use moli_core::{DeviceId, InstanceId, Origin, PointId, Value, now_ms};
use moli_energy::Energy;
use moli_runtime::{Hub, HubOptions, spawn_driver};
use moli_storage::HotStore;
use std::{sync::Arc, time::Duration};
use tokio::{
    task::JoinHandle,
    time::{sleep, timeout},
};
use tokio_util::sync::CancellationToken;

pub(super) const POINT: &str = "fixture:d13/value";
pub(super) const METER: &str = "fixture_d13_meter";
const ENERGY_POINT: &str = "fixture:d13/energy";

pub(super) struct Producer {
    pub(super) hot: Arc<HotStore>,
    history: moli_history::Store,
    pub(super) energy: Energy,
    hub: Hub,
    cancel: CancellationToken,
    tasks: [JoinHandle<()>; 2],
    pub(super) next: u64,
    pub(super) started_ms: u64,
    last_ms: u64,
}
impl Producer {
    pub(super) async fn new(hot: Arc<HotStore>) -> Result<Self> {
        let hub = Hub::new(HubOptions::default())?;
        let cancel = CancellationToken::new();
        let config = serde_json::from_value(serde_json::json!({
            "timezone": "Europe/Paris", "max_power_kw": 1e12,
            "meter": [{"id": METER, "name": "D13 fixture", "point": ENERGY_POINT,
                       "role": "total", "price": 0.2}]
        }))?;
        let history = moli_history::Store::open_hot(Arc::clone(&hot))?;
        let (energy, recorder) = Energy::start_hot(&hub, Arc::clone(&hot), config, cancel.clone())?;
        let driver = spawn_driver(
            &hub,
            InstanceId::from("fixture"),
            Arc::new(super::meter::Meter),
            cancel.clone(),
        );
        let mut producer = Self {
            hot,
            history,
            energy,
            hub,
            cancel,
            tasks: [driver, recorder],
            next: 0,
            started_ms: now_ms(),
            last_ms: 0,
        };
        if let Err(error) = producer.initialize().await {
            producer.stop().await?;
            return Err(error);
        }
        Ok(producer)
    }
    async fn initialize(&mut self) -> Result<()> {
        timeout(Duration::from_secs(5), async {
            while self.hub.device(&DeviceId::from("fixture:d13")).is_none() {
                sleep(Duration::from_millis(1)).await;
            }
        })
        .await?;
        self.reading(0).await
    }
    pub(super) async fn reading(&mut self, watt_hours: u32) -> Result<()> {
        // Logical values/order are deterministic; public Hub timestamps are real.
        while now_ms() <= self.last_ms {
            sleep(Duration::from_millis(1)).await;
        }
        self.hub
            .command(
                &PointId::from(ENERGY_POINT),
                Value::Float(f64::from(watt_hours)),
                Origin::Ui,
                None,
            )
            .await?;
        self.last_ms = self
            .hub
            .state(&PointId::from(ENERGY_POINT))
            .ok_or_else(|| anyhow::anyhow!("missing meter state"))?
            .ts;
        timeout(Duration::from_secs(5), async {
            loop {
                let rows: Vec<f64> = self.hot.reader()?.query_many(
                    "SELECT last_kwh FROM meter_state WHERE meter=?1 AND last_kwh IS NOT NULL",
                    (METER,),
                    |row| row.get(0),
                )?;
                if rows
                    .first()
                    .is_some_and(|value| (*value - f64::from(watt_hours) * 0.001).abs() < 1e-12)
                {
                    return Ok::<_, anyhow::Error>(());
                }
                sleep(Duration::from_millis(1)).await;
            }
        })
        .await??;
        Ok(())
    }
    pub(super) async fn step(&mut self) -> Result<()> {
        let index = self.next + 1;
        if index.is_multiple_of(10) {
            self.reading(u32::try_from(index / 10)?).await?;
        } else {
            // Real history transaction: catalogue, row, sequence, outbox,
            // immutable journal. Never write the product tables ourselves.
            self.history.insert(
                &[(
                    PointId::from(POINT),
                    Value::Int(i64::try_from(index)?),
                    self.started_ms + index,
                )],
                false,
            )?;
        }
        self.next = index;
        Ok(())
    }
    pub(super) async fn stop(self) -> Result<()> {
        self.cancel.cancel();
        let mut outcome = Ok(());
        for task in self.tasks {
            if let Err(error) = task.await {
                outcome = Err(error.into());
            }
        }
        outcome
    }
}
