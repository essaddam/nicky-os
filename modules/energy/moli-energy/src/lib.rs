//! Energy: what the home consumes, hour by hour, and what it costs.
//!
//! Meters are points the user declares in `[energy]` (Linky indexes, a
//! clamp on the main feed, one per circuit…). A recorder listens to the
//! bus, turns each new reading into kWh spread over the hours since the
//! previous one, prices it, and files it in `energy.db`, kept forever.
//! Surfaces read headline figures (`summary`) or series (`report`).

pub mod config;
mod estimate;
pub mod meter;
pub mod periodic;
pub mod periodic_operations;
mod periodic_source;
pub use periodic_source::{PeriodicInfo, PricingInfo, Window as PeriodicWindow};
pub mod points;
pub mod report;
mod store;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use jiff::tz::TimeZone;
use moli_core::{Event, PointId, Unit, Value, now_ms};
use moli_runtime::Hub;
use serde::Serialize;
use tokio::sync::broadcast::error::RecvError;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

pub use config::{Config, MeterConfig, Reset, Role, Tariff};
use meter::{Integral, Outcome, Reading, Tracker};
pub use report::{Amount, Bucket, Period, Step};
pub use store::{EnergyError, HourRow as PricedHour};
use store::{HourRow, Store};

/// Cheap handle for the surfaces.
#[derive(Clone, Debug)]
pub struct Energy {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    store: Arc<Store>,
    config: Config,
    tz: TimeZone,
    hub: Hub,
    /// One periodic operation may occupy a blocking worker, including after
    /// its async caller is dropped. Excess calls fail before spawning work.
    periodic_slot: Arc<tokio::sync::Semaphore>,
}

/// A meter as the surfaces show it, with its live power if known.
#[derive(Clone, Debug, Serialize)]
pub struct MeterInfo {
    pub id: String,
    pub name: String,
    pub role: Role,
    pub point: String,
    /// Power point, for live updates from the event stream.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub power: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub power_w: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub power_ts: Option<u64>,
    /// An appliance's circuit, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub within: Option<String>,
    /// Devices it feeds (their cards show its power).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub feeds: Vec<String>,
    /// Estimated from the light's model, not measured.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub estimated: bool,
}

/// The supplier's meter right now (`[energy.live]`).
#[derive(Clone, Debug, Serialize)]
pub struct LiveInfo {
    /// Power point, for live updates from the event stream.
    pub point: String,
    pub max: f64,
    /// From here the draw is « soutenue ».
    pub warn: f64,
    /// The point's unit (« VA » for a Linky).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ts: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Summary {
    pub currency: String,
    pub timezone: String,
    /// First hour on record.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<u64>,
    /// Tariff period now (« HP.. ») and its price.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub period: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price_now: Option<f64>,
    /// The point holding the period (its history tells the off-peak hours).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub period_point: Option<String>,
    pub meters: Vec<MeterInfo>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub periodic: Vec<PeriodicInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live: Option<LiveInfo>,
    pub today: Period,
    pub yesterday: Period,
    pub month: Period,
    pub last_month: Period,
    /// This month at the pace so far.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub month_projection: Option<Amount>,
    /// The subscription per month, for an estimated bill.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monthly_fee: Option<f64>,
    /// The point holding the monthly budget (a helper the dashboard sets).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub budget_point: Option<String>,
}

/// Readings written / not written since start, the last failure (when,
/// what), the hour rows of the last 24 hours and what counting them cost
/// (absent if they could not be counted: `volume_error` says why).
#[derive(Clone, Debug, Serialize)]
pub struct Storage {
    pub writes_ok: u64,
    pub writes_failed: u64,
    pub last_error: Option<(u64, String)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rows_24h: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query_ms: Option<f64>,
    pub volume_error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub step: Step,
    pub from: u64,
    pub to: u64,
    pub currency: String,
    pub timezone: String,
    pub meters: Vec<MeterInfo>,
    pub buckets: Vec<Bucket>,
}

impl Energy {
    /// Trusted application entry; the HTTP surface establishes owner authority.
    /// The permit remains with the blocking write after a caller disconnects.
    pub async fn periodic_operation(
        &self,
        id: String,
        request: periodic_operations::OperationRequest,
    ) -> Result<periodic_operations::OperationReceipt, EnergyError> {
        request.check()?;
        let entry = self
            .inner
            .config
            .periodic
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| EnergyError::Invalid("periodic.unknown_counter".into()))?;
        let declaration = periodic_source::Declaration::of(&self.inner.config, entry)?;
        let price = periodic_source::PriceRequest::new(
            self.inner.config.periodic_price(entry),
            &self.inner.config.currency,
        )?;
        let permit = Arc::clone(&self.inner.periodic_slot)
            .try_acquire_owned()
            .map_err(|_| periodic::Rejected::Busy)?;
        // Capture before the SQL lock, never from an event payload. A retry is
        // recovered by Store before it considers this mutable observation.
        let observation = declaration
            .point
            .as_deref()
            .map(|point| periodic_source::observation(&self.inner.hub, point));
        let store = Arc::clone(&self.inner.store);
        let reset = matches!(
            &request,
            periodic_operations::OperationRequest::Reset { .. }
        );
        let delta = request.delivery().is_some();
        let result = blocking(move || {
            let _permit = permit;
            store.source_operation(
                &declaration,
                &request,
                observation.as_ref(),
                price,
                now_ms(),
            )
        })
        .await;
        if let Ok(receipt) = &result
            && (reset || delta)
        {
            self.inner.store.source_status(
                &id,
                if receipt.state.available {
                    "ready"
                } else {
                    "unavailable"
                },
            );
        }
        result
    }

    /// Recovery and one-cycle inspection only: this never activates or writes.
    pub async fn periodic_control(
        &self,
        id: String,
        cycle_start: Option<u64>,
    ) -> Result<periodic_operations::ControlView, EnergyError> {
        let entry = self
            .inner
            .config
            .periodic
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| EnergyError::Invalid("periodic.unknown_counter".into()))?;
        let declaration = periodic_source::Declaration::of(&self.inner.config, entry)?;
        let permit = Arc::clone(&self.inner.periodic_slot)
            .try_acquire_owned()
            .map_err(|_| periodic::Rejected::Busy)?;
        let observation = declaration
            .point
            .as_deref()
            .map(|point| periodic_source::observation(&self.inner.hub, point));
        let store = Arc::clone(&self.inner.store);
        blocking(move || {
            let _permit = permit;
            store.source_control(&declaration, observation.as_ref(), cycle_start)
        })
        .await
    }

    /// Apply one explicitly sequenced periodic input. No input is acknowledged
    /// before its balances and receipt commit together. This library entry does
    /// not authorize callers, subscribe to the bus or activate a definition.
    pub async fn periodic_apply(
        &self,
        definition: periodic::Definition,
        input: periodic::Input,
    ) -> Result<periodic::Receipt, EnergyError> {
        let permit = Arc::clone(&self.inner.periodic_slot)
            .try_acquire_owned()
            .map_err(|_| periodic::Rejected::Busy)?;
        let store = Arc::clone(&self.inner.store);
        blocking(move || {
            let _permit = permit;
            store.periodic_apply(&definition, &input)
        })
        .await
    }

    pub async fn periodic_state(
        &self,
        definition: periodic::Definition,
    ) -> Result<Option<periodic::Snapshot>, EnergyError> {
        let permit = Arc::clone(&self.inner.periodic_slot)
            .try_acquire_owned()
            .map_err(|_| periodic::Rejected::Busy)?;
        let store = Arc::clone(&self.inner.store);
        blocking(move || {
            let _permit = permit;
            store.periodic_state(&definition)
        })
        .await
    }

    /// Observed cycle starts in `[from, to)`, never synthesized zero buckets.
    pub async fn periodic_balances(
        &self,
        definition: periodic::Definition,
        from: u64,
        to: u64,
    ) -> Result<Vec<periodic::Balance>, EnergyError> {
        let permit = Arc::clone(&self.inner.periodic_slot)
            .try_acquire_owned()
            .map_err(|_| periodic::Rejected::Busy)?;
        let store = Arc::clone(&self.inner.store);
        blocking(move || {
            let _permit = permit;
            store.periodic_balances(&definition, from, to)
        })
        .await
    }

    /// Opens `energy.db` and starts recording. Start it before the
    /// drivers, like the history: it subscribes first.
    pub fn start(
        hub: &Hub,
        path: &Path,
        config: Config,
        cancel: CancellationToken,
    ) -> Result<(Self, JoinHandle<()>), EnergyError> {
        config.check().map_err(EnergyError::Invalid)?;
        let tz =
            TimeZone::get(&config.timezone).map_err(|e| EnergyError::Invalid(e.to_string()))?;
        let store = Arc::new(Store::open(path)?);
        Self::start_with_store(hub, config, tz, store, cancel)
    }

    /// Uses the same recent writer as history; never opens the legacy files.
    pub fn start_hot(
        hub: &Hub,
        hot: Arc<moli_storage::HotStore>,
        config: Config,
        cancel: CancellationToken,
    ) -> Result<(Self, JoinHandle<()>), EnergyError> {
        config.check().map_err(EnergyError::Invalid)?;
        if !config.periodic.is_empty() {
            // Before the file is touched: activation errors only become a status.
            return Err(periodic::Rejected::UnsupportedStorage.into());
        }
        let tz =
            TimeZone::get(&config.timezone).map_err(|e| EnergyError::Invalid(e.to_string()))?;
        let store = Arc::new(Store::open_hot(hot, &config.timezone)?);
        Self::start_with_store(hub, config, tz, store, cancel)
    }

    fn start_with_store(
        hub: &Hub,
        config: Config,
        tz: TimeZone,
        store: Arc<Store>,
        cancel: CancellationToken,
    ) -> Result<(Self, JoinHandle<()>), EnergyError> {
        // Subscribe before reading anything: no reading falls in between.
        let events = hub.subscribe();
        for entry in &config.periodic {
            let declaration = periodic_source::Declaration::of(&config, entry)?;
            let price = config.periodic_price(entry);
            if let Err(error) =
                store.source_activate_pricing(&declaration, price, &config.currency, now_ms())
            {
                store.source_status(&entry.id, source_error(&error));
            }
        }
        let last = store.last_readings()?;
        let recorder = Recorder::new(hub.clone(), config.clone(), last, Arc::clone(&store));
        let task = tokio::spawn(recorder.run(events, cancel));
        let energy = Self {
            inner: Arc::new(Inner {
                store,
                config,
                tz,
                hub: hub.clone(),
                periodic_slot: Arc::new(tokio::sync::Semaphore::new(1)),
            }),
        };
        Ok((energy, task))
    }

    #[must_use]
    pub fn config(&self) -> &Config {
        &self.inner.config
    }

    fn meters(&self) -> Vec<MeterInfo> {
        self.meters_at(now_ms())
    }

    fn meters_at(&self, now: u64) -> Vec<MeterInfo> {
        let hub = &self.inner.hub;
        self.inner
            .config
            .meters
            .iter()
            .map(|m| {
                let power = if m.estimate {
                    device_of(&m.point)
                        .and_then(|d| estimate::watts_at(hub, &d, now))
                        .map(|power| (power.watts, power.ts))
                } else {
                    m.power_point()
                        .and_then(|p| hub.state(&PointId::from(p.to_owned())))
                        .and_then(|s| s.value.as_f64().map(|w| (w, s.ts)))
                };
                MeterInfo {
                    id: m.id.clone(),
                    name: m.name.clone(),
                    role: m.role,
                    point: m.point.clone(),
                    power: m.power_point().map(str::to_owned),
                    power_w: power.map(|(w, _)| w),
                    power_ts: power.map(|(_, ts)| ts),
                    within: m.within.clone(),
                    feeds: m.feeds.clone(),
                    estimated: m.estimate,
                }
            })
            .collect()
    }

    fn live(&self) -> Option<LiveInfo> {
        let live = self.inner.config.live.as_ref()?;
        let hub = &self.inner.hub;
        let point = PointId::from(live.power.clone());
        let state = hub
            .state(&point)
            .and_then(|s| s.value.as_f64().map(|v| (v, s.ts)));
        let unit = point.split().and_then(|(device, key)| {
            let unit = hub.device(&device)?.device.point(key)?.unit.clone()?;
            Some(unit.symbol().to_owned())
        });
        Some(LiveInfo {
            point: live.power.clone(),
            max: live.max,
            warn: live.warn(),
            unit,
            value: state.map(|(v, _)| v),
            ts: state.map(|(_, ts)| ts),
        })
    }

    fn period_now(&self) -> Option<String> {
        let tariff = self.inner.config.tariff.as_ref()?;
        match self
            .inner
            .hub
            .state(&PointId::from(tariff.period.clone()))?
            .value
        {
            Value::Text(s) => Some(s.to_string()),
            _ => None,
        }
    }

    pub async fn summary(&self) -> Result<Summary, EnergyError> {
        let (tz, now) = (&self.inner.tz, now_ms());
        let today = report::floor(now, Step::Day, tz)?;
        let yesterday = report::floor(today - 1, Step::Day, tz)?;
        let month = report::floor(now, Step::Month, tz)?;
        let last_month = report::floor(month - 1, Step::Month, tz)?;
        let month_end = report::next(month, Step::Month, tz)?;
        let tomorrow = report::next(today, Step::Day, tz)?;
        let from = last_month.min(yesterday);
        let store = Arc::clone(&self.inner.store);
        let config = &self.inner.config;
        let settings = config.clone();
        let (today_period, yesterday_period, month_period, last_month_period, since) =
            blocking(move || {
                let rows = if store.is_hot() {
                    None
                } else {
                    Some(store.hours(from, tomorrow)?)
                };
                let period = |from, to, step| -> Result<Period, EnergyError> {
                    match &rows {
                        Some(rows) => Ok(Period::of(&settings, rows, from, to)),
                        None => Ok(Period::of(
                            &settings,
                            &store.rows_for(from, to, step)?,
                            from,
                            to,
                        )),
                    }
                };
                Ok((
                    period(today, tomorrow, Step::Day)?,
                    period(yesterday, today, Step::Day)?,
                    period(month, month_end, Step::Month)?,
                    period(last_month, month, Step::Month)?,
                    store.first_hour()?,
                ))
            })
            .await?;
        let declarations: Vec<_> = config
            .periodic
            .iter()
            .map(|entry| {
                periodic_source::Declaration::of(config, entry).map(|d| (d, entry.name.clone()))
            })
            .collect::<Result<_, _>>()?;
        let store = Arc::clone(&self.inner.store);
        let mut periodic = if declarations.is_empty() {
            Vec::new()
        } else {
            blocking(move || {
                Ok(declarations
                    .iter()
                    .map(|(d, name)| store.source_info(d, name, now))
                    .collect::<Vec<_>>())
            })
            .await?
        };
        for (info, entry) in periodic.iter_mut().zip(&config.periodic) {
            if info.source == periodic::Source::Delta {
                continue;
            }
            let mut declaration = periodic_source::Declaration::of(config, entry)?;
            declaration.point.clone_from(&info.point);
            info.source_available = periodic_source::available(&self.inner.hub, &declaration);
            if matches!(
                info.status.as_str(),
                "ready" | "initializing" | "unavailable" | "missing"
            ) {
                info.status = match periodic_source::descriptor(&self.inner.hub, &declaration) {
                    Err(code) => code.into(),
                    Ok(_) if !info.source_available => "unavailable".into(),
                    Ok(_) if info.sequence == 0 => "initializing".into(),
                    Ok(_) => "ready".into(),
                };
            }
        }
        let period = self.period_now();
        Ok(Summary {
            currency: config.currency.clone(),
            timezone: config.timezone.clone(),
            since,
            price_now: period.as_deref().and_then(|p| config.period_price(p)),
            period_point: config.tariff.as_ref().map(|t| t.period.clone()),
            period,
            meters: self.meters(),
            periodic,
            live: self.live(),
            today: today_period,
            yesterday: yesterday_period,
            month_projection: report::projection(&month_period, now, month_end),
            month: month_period,
            last_month: last_month_period,
            monthly_fee: config.monthly_fee,
            budget_point: config.budget.clone(),
        })
    }

    /// The last `count` buckets of `step`, the current one included
    /// (today's hours, the last 30 days, the last 12 months…).
    pub async fn recent(&self, step: Step, count: usize) -> Result<Report, EnergyError> {
        let tz = &self.inner.tz;
        let current = report::floor(now_ms(), step, tz)?;
        let mut from = current;
        for _ in 1..count.clamp(1, report::max_count(step)) {
            let Some(before) = from.checked_sub(1) else {
                break; // 1970
            };
            from = report::floor(before, step, tz)?;
        }
        self.report(from, report::next(current, step, tz)?, step)
            .await
    }

    /// How `energy.db` grows and how its writes go (`/api/system`). The
    /// count is not cached: a few hundred rows (meters × 24 hours) through
    /// the `hour` index, its cost measured each time.
    pub async fn storage(&self) -> Storage {
        let store = Arc::clone(&self.inner.store);
        let since = now_ms().saturating_sub(24 * 3_600_000);
        let started = std::time::Instant::now();
        let counted = blocking(move || store.rows_since(since)).await;
        let query_ms = started.elapsed().as_secs_f64() * 1000.0;
        let (writes_ok, writes_failed, last_error) = self.inner.store.writes();
        let (rows_24h, query_ms, volume_error) = match counted {
            Ok(n) => (Some(n), Some(query_ms), None),
            Err(e) => (None, None, Some(e.to_string())),
        };
        Storage {
            writes_ok,
            writes_failed,
            last_error,
            rows_24h,
            query_ms,
            volume_error,
        }
    }

    pub async fn report(&self, from: u64, to: u64, step: Step) -> Result<Report, EnergyError> {
        if to <= from {
            return Err(EnergyError::Invalid("`to` must be after `from`".into()));
        }
        let store = Arc::clone(&self.inner.store);
        let rows = blocking(move || store.rows_for(from, to, step)).await?;
        let config = &self.inner.config;
        Ok(Report {
            step,
            from,
            to,
            currency: config.currency.clone(),
            timezone: config.timezone.clone(),
            meters: self.meters(),
            buckets: report::buckets(&rows, from, to, step, &self.inner.tz)?,
        })
    }
}

/// The device of a point id (`device/key`).
fn device_of(point: &str) -> Option<moli_core::DeviceId> {
    PointId::from(point.to_owned()).split().map(|(d, _)| d)
}

/// One hour of history recorded elsewhere (Home Assistant statistics…).
#[derive(Clone, Debug, serde::Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ImportRow {
    pub meter: String,
    /// Start of the hour, ms since epoch (UTC, on the hour).
    pub hour: u64,
    pub kwh: f64,
}

#[derive(Clone, Debug, Default, Serialize, serde::Deserialize)]
pub struct ImportReport {
    pub inserted: usize,
    /// Already imported without a cost, now priced.
    pub repriced: usize,
    /// Hours already known, or recorded live by Moli.
    pub skipped: usize,
    /// Unknown meter, misaligned hour, impossible amount.
    pub invalid: usize,
}

/// Highest credible consumption of one meter in one hour.
const MAX_KWH_PER_HOUR: f64 = 500.0;

/// Files imported history into `energy.db`, priced like live readings:
/// a meter's own price, else that hour's billed price (the cost per kWh of
/// the grid meters in the same import: which Linky index moved tells « creuse »
/// from « pleine »). A Linky moves by whole kWh, so most hours show no
/// movement: those get the price learnt for that hour of the day over the
/// whole import (how often it was « creuse »).
pub fn import(
    path: &Path,
    config: &Config,
    rows: &[ImportRow],
) -> Result<ImportReport, EnergyError> {
    let (report, priced) = prepare_import(config, rows)?;
    apply_import(&Store::open(path)?, &priced, report)
}

pub fn import_hot(
    hot: Arc<moli_storage::HotStore>,
    config: &Config,
    rows: &[ImportRow],
) -> Result<ImportReport, EnergyError> {
    let (report, priced) = prepare_import(config, rows)?;
    apply_import(&Store::open_hot(hot, &config.timezone)?, &priced, report)
}

/// Compute prices over the whole import before dividing it into transactional chunks.
pub fn prepare_import(
    config: &Config,
    rows: &[ImportRow],
) -> Result<(ImportReport, Vec<PricedHour>), EnergyError> {
    config.check().map_err(EnergyError::Invalid)?;
    let tz = TimeZone::get(&config.timezone).map_err(|e| EnergyError::Invalid(e.to_string()))?;
    let meters: HashMap<&str, &MeterConfig> =
        config.meters.iter().map(|m| (m.id.as_str(), m)).collect();
    let mut report = ImportReport::default();
    let valid: Vec<(&MeterConfig, &ImportRow)> = rows
        .iter()
        .filter_map(|r| {
            let ok = r.hour % meter::HOUR_MS == 0
                && r.kwh.is_finite()
                && (0.0..=MAX_KWH_PER_HOUR).contains(&r.kwh);
            let meter = meters.get(r.meter.as_str()).filter(|_| ok);
            if meter.is_none() {
                report.invalid += 1;
            }
            meter.map(|m| (*m, r))
        })
        .collect();
    let local_hour = |hour: u64| -> usize {
        i64::try_from(hour)
            .ok()
            .and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok())
            .map_or(0, |t| {
                usize::try_from(t.to_zoned(tz.clone()).hour()).unwrap_or(0)
            })
    };
    // (kWh, cost) billed per hour, and per hour of the day.
    let mut billed: HashMap<u64, (f64, f64)> = HashMap::new();
    let mut by_hour_of_day = [(0.0_f64, 0.0_f64); 24];
    for (m, r) in &valid {
        if let (Role::Grid, Some(price)) = (m.role, m.price) {
            let hour = billed.entry(r.hour).or_default();
            hour.0 += r.kwh;
            hour.1 += r.kwh * price;
            let profile = &mut by_hour_of_day[local_hour(r.hour) % 24];
            profile.0 += r.kwh;
            profile.1 += r.kwh * price;
        }
    }
    let ratio = |(kwh, cost): (f64, f64)| (kwh > 0.0).then(|| cost / kwh);
    let priced: Vec<HourRow> = valid
        .iter()
        .map(|(m, r)| {
            let price = m.price.or_else(|| {
                billed
                    .get(&r.hour)
                    .copied()
                    .and_then(ratio)
                    .or_else(|| ratio(by_hour_of_day[local_hour(r.hour) % 24]))
            });
            HourRow {
                meter: m.id.clone(),
                hour: r.hour,
                kwh: r.kwh,
                cost: price.map(|p| p * r.kwh),
            }
        })
        .collect();
    Ok((report, priced))
}

fn apply_import(
    store: &Store,
    priced: &[PricedHour],
    mut report: ImportReport,
) -> Result<ImportReport, EnergyError> {
    let (inserted, repriced, skipped) = store.import(priced)?;
    report.inserted = inserted;
    report.repriced = repriced;
    report.skipped = skipped;
    Ok(report)
}

impl Energy {
    /// Local maintenance submits prices computed with the same whole-import profile as the CLI.
    pub async fn import_priced(&self, rows: Vec<PricedHour>) -> Result<ImportReport, EnergyError> {
        if rows.len() > 500
            || rows.iter().any(|row| {
                !self
                    .inner
                    .config
                    .meters
                    .iter()
                    .any(|meter| meter.id == row.meter)
                    || !row.hour.is_multiple_of(meter::HOUR_MS)
                    || !row.kwh.is_finite()
                    || !(0.0..=MAX_KWH_PER_HOUR).contains(&row.kwh)
                    || row.cost.is_some_and(|cost| !cost.is_finite() || cost < 0.0)
            })
        {
            return Err(EnergyError::Invalid(moli_i18n::tr!(
                "serveur.archive.configuration"
            )));
        }
        let store = self.inner.store.clone();
        blocking(move || apply_import(&store, &rows, ImportReport::default())).await
    }
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, EnergyError> + Send + 'static,
) -> Result<T, EnergyError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| EnergyError::Internal(e.to_string()))?
}

/// Tariff periods seen, in time order: what each hour was billed as.
#[derive(Debug, Default)]
struct Periods(Vec<(u64, String)>);

/// Enough to cover a month of downtime.
const PERIODS_KEPT: usize = 4_000;

impl Periods {
    /// Records a period change; an older one (backlog after a lag) is
    /// ignored. Returns whether it was taken.
    fn push(&mut self, ts: u64, period: &str) -> bool {
        if self.0.last().is_some_and(|(last, _)| ts < *last) {
            return false;
        }
        if self.0.last().is_none_or(|(_, p)| p != period) {
            self.0.push((ts, period.to_owned()));
            if self.0.len() > PERIODS_KEPT {
                self.0.remove(0);
            }
        }
        true
    }

    /// The period at `t` (the earliest known one before records began).
    fn at(&self, t: u64) -> Option<&str> {
        let i = self.0.partition_point(|(ts, _)| *ts <= t);
        self.0.get(i.saturating_sub(1)).map(|(_, p)| p.as_str())
    }

    /// Ms of `[a, b)` spent in `period`; before records began, all of it
    /// counts (unknown).
    fn time_in(&self, period: &str, a: u64, b: u64) -> u64 {
        let wanted = config::period_key(period);
        let Some(&(first, _)) = self.0.first() else {
            return b - a;
        };
        let mut eligible = b.min(first).saturating_sub(a);
        for (i, (start, p)) in self.0.iter().enumerate() {
            let end = self.0.get(i + 1).map_or(u64::MAX, |(t, _)| *t);
            let (lo, hi) = (a.max(*start), b.min(end));
            if lo < hi && config::period_key(p) == wanted {
                eligible += hi - lo;
            }
        }
        eligible
    }
}

struct Recorder {
    hub: Hub,
    config: Config,
    store: Arc<Store>,
    /// Meter index by point id.
    by_point: HashMap<String, usize>,
    periodic_by_point: HashMap<String, Vec<periodic_source::Declaration>>,
    trackers: HashMap<String, Tracker>,
    /// The refusal already logged, on the recent storage: one can last there
    /// (its export journal is full), for every reading of every meter.
    refused: Option<String>,
    /// kWh per unit of each meter's point, once its device is known (kW per
    /// unit for an integrated meter).
    factors: HashMap<String, f64>,
    periods: Periods,
    /// Integrated meters (power × time), by meter id.
    integrals: HashMap<String, Integral>,
    /// Estimated lights have a source expiry and retain one pending reading;
    /// ticks cannot renew an observation or count across a missing interval.
    estimates: HashMap<String, estimate::Accumulator>,
    /// When recording started: a power known from before is not counted
    /// over the time Moli was stopped.
    started: u64,
    /// Estimated lights by the devices that move them (the light, a
    /// fixture's bulbs): most events concern none, and say so at once.
    lit_by: HashMap<moli_core::DeviceId, Vec<usize>>,
}

/// How often a held power is counted, even if it does not change: the
/// hours fill as they pass.
const HOLD_TICK: std::time::Duration = std::time::Duration::from_secs(300);

impl Recorder {
    fn new(hub: Hub, config: Config, last: HashMap<String, Reading>, store: Arc<Store>) -> Self {
        let by_point = config
            .meters
            .iter()
            .enumerate()
            .filter(|(_, m)| !m.estimate)
            .map(|(i, m)| (m.point.clone(), i))
            .collect();
        let mut periodic_by_point: HashMap<String, Vec<periodic_source::Declaration>> =
            HashMap::new();
        for entry in &config.periodic {
            if let Ok(declaration) = periodic_source::Declaration::of(&config, entry) {
                let Some(point) = declaration.point.clone() else {
                    continue;
                };
                periodic_by_point
                    .entry(point)
                    .or_default()
                    .push(declaration);
            }
        }
        Self {
            hub,
            config,
            store,
            by_point,
            periodic_by_point,
            trackers: last
                .into_iter()
                .map(|(k, r)| (k, Tracker::new(r)))
                .collect(),
            refused: None,
            factors: HashMap::new(),
            periods: Periods::default(),
            integrals: HashMap::new(),
            estimates: HashMap::new(),
            started: now_ms(),
            lit_by: HashMap::new(),
        }
    }

    /// Which devices move which estimated light (at start, and when a
    /// device changes: a fixture's members).
    fn index_estimates(&mut self) {
        self.lit_by.clear();
        for (i, m) in self
            .config
            .meters
            .iter()
            .enumerate()
            .filter(|(_, m)| m.estimate)
        {
            let Some(device) = device_of(&m.point) else {
                continue;
            };
            for source in estimate::sources(&self.hub, &device) {
                self.lit_by.entry(source).or_default().push(i);
            }
        }
    }

    async fn run(
        mut self,
        mut events: tokio::sync::broadcast::Receiver<Event>,
        cancel: CancellationToken,
    ) {
        self.read_present().await;
        let mut tick = tokio::time::interval(HOLD_TICK);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                () = cancel.cancelled() => break,
                _ = tick.tick() => {
                    self.read_periodic().await;
                    self.hold_powers(None).await;
                },
                event = events.recv() => match event {
                    Ok(Event::Availability { device, online }) => {
                        if !online {
                            // Offline: what was held counts until now, nothing after.
                            self.hold_powers(Some(&device)).await;
                        }
                        // A light without power draws nothing; back, it draws again.
                        self.on_estimate(&device, now_ms()).await;
                    }
                    Ok(Event::State { point, value, ts, .. }) => {
                        self.on_state(point.as_str(), &value, ts).await;
                        if let Some(device) = device_of(point.as_str()) {
                            self.on_estimate(&device, ts).await;
                        }
                    }
                    Ok(Event::DeviceUpserted { device }) => {
                        self.read_periodic().await;
                        if self.config.meters.iter().any(|m| m.estimate) {
                            self.index_estimates();
                        }
                        // Its units may have changed: look them up again.
                        let prefix = format!("{}/", device.id);
                        let meters = &self.config.meters;
                        self.factors.retain(|id, _| {
                            meters.iter().any(|m| &m.id == id && !m.point.starts_with(&prefix))
                        });
                    }
                    Ok(_) => {}
                    Err(RecvError::Lagged(missed)) => {
                        // Counters are cumulative: the present says it all.
                        tracing::warn!(missed, "energy recorder lagged, re-reading the meters");
                        self.read_present().await;
                    }
                    Err(RecvError::Closed) => break,
                },
            }
        }
    }

    /// The tariff's and the meters' current values (at start, after a lag,
    /// once the tariff is first known).
    async fn read_present(&mut self) {
        let tariff = self.config.tariff.as_ref().map(|t| t.period.clone());
        let points: Vec<String> = tariff
            .into_iter()
            .chain(self.config.meters.iter().map(|m| m.point.clone()))
            .collect();
        for point in points {
            if let Some(sample) = self.hub.state(&PointId::from(point.clone())) {
                self.on_state(&point, &sample.value, sample.ts).await;
            }
        }
        self.index_estimates();
        let lights: Vec<moli_core::DeviceId> = self
            .config
            .meters
            .iter()
            .filter(|m| m.estimate)
            .filter_map(|m| device_of(&m.point))
            .collect();
        for device in lights {
            self.on_estimate(&device, now_ms()).await;
        }
    }

    /// A light's estimated power, counted over time like an integrated
    /// meter's (when its state, or one of its fixture's bulbs, moved).
    async fn on_estimate(&mut self, moved: &moli_core::DeviceId, _ts: u64) {
        let Some(indexes) = self.lit_by.get(moved) else {
            return; // no light moved
        };
        if self.config.tariff.is_some() && self.periods.0.is_empty() {
            return; // no price yet: a later state files it
        }
        let meters: Vec<MeterConfig> = indexes
            .iter()
            .map(|&i| self.config.meters[i].clone())
            .collect();
        let now = now_ms();
        for meter in meters {
            let power =
                device_of(&meter.point).and_then(|id| estimate::watts_at(&self.hub, &id, now));
            self.record_estimate_at(&meter, power, now).await;
        }
    }

    /// Finish known power at its validity end before admitting another value.
    /// A missing input stops the hold; return only anchors a new interval.
    async fn record_estimate_at(
        &mut self,
        meter: &MeterConfig,
        power: Option<estimate::Power>,
        now: u64,
    ) {
        if power.is_none() && !self.estimates.contains_key(&meter.id) {
            return;
        }
        let last = self.trackers.get(&meter.id).map_or(
            Reading {
                kwh: 0.0,
                ts: self.started,
            },
            |tracker| tracker.last,
        );
        let mut held = self
            .estimates
            .remove(&meter.id)
            .unwrap_or_else(|| estimate::Accumulator::new(last));
        let ended = held.finish(now, self.started);
        // Preserve pending energy on failure, but clear its running hold now:
        // a retry cannot invent more energy after the input was lost.
        self.estimates.insert(meter.id.clone(), held);
        self.file(meter, ended).await;
        let persisted = self.trackers.get(&meter.id).map(|tracker| tracker.last);
        if persisted.is_none_or(|reading| reading.kwh.to_bits() != ended.kwh.to_bits()) {
            return;
        }
        let Some(power) = power else {
            return;
        };
        if now < ended.ts || power.ts > now || now >= power.valid_until {
            return;
        }
        let anchor = Reading {
            kwh: ended.kwh,
            ts: now,
        };
        if persisted.is_none_or(|reading| reading.ts != now) {
            // The zero-energy anchor prevents the next consumption being
            // spread backwards over a gap or over process downtime.
            self.commit(&meter.id, Tracker::new(anchor), Vec::new())
                .await;
        }
        if self.trackers.get(&meter.id).is_some_and(|tracker| {
            tracker.last.ts == now && tracker.last.kwh.to_bits() == anchor.kwh.to_bits()
        }) {
            self.estimates
                .get_mut(&meter.id)
                .expect("estimate was inserted")
                .start(power, now);
        }
    }

    async fn on_state(&mut self, point: &str, value: &Value, ts: u64) {
        self.on_periodic(point).await;
        if self
            .config
            .tariff
            .as_ref()
            .is_some_and(|t| t.period == point)
        {
            if let Value::Text(period) = value {
                let first = self.periods.0.is_empty();
                if self.periods.push(ts, period) && first {
                    // Readings that waited for a price can be filed now.
                    self.read_meters().await;
                }
            }
            return;
        }
        self.on_meter(point, value, ts).await;
    }

    async fn read_meters(&mut self) {
        let points: Vec<String> = self.config.meters.iter().map(|m| m.point.clone()).collect();
        for point in points {
            if let Some(sample) = self.hub.state(&PointId::from(point.clone())) {
                self.on_meter(&point, &sample.value, sample.ts).await;
            }
        }
    }

    /// Bounded reread of declared indexes, including equal values refreshed
    /// without an Event. Never substitutes the tick time for Sample.ts.
    async fn read_periodic(&self) {
        for point in self.periodic_by_point.keys() {
            self.on_periodic(point).await;
        }
    }

    async fn on_periodic(&self, point: &str) {
        let Some(declarations) = self.periodic_by_point.get(point) else {
            return;
        };
        let capture_declarations = declarations.clone();
        let store = Arc::clone(&self.store);
        let fences = match blocking(move || {
            store.source_capture_fences_by_id(&capture_declarations)
        })
        .await
        {
            Ok(fences) => fences,
            Err(error) => {
                for declaration in declarations {
                    self.store
                        .source_status(&declaration.definition.id, source_error(&error));
                }
                return;
            }
        };
        // One coherent view for the source, shared by day/month definitions.
        // The event payload may precede a unit change, so it is only a wakeup.
        // Every fence precedes this view; no SQL lock is held across the Hub.
        let observation = periodic_source::observation(&self.hub, point);
        for (declaration, fence) in declarations.iter().zip(fences) {
            let fence = match fence {
                Ok(fence) => fence,
                Err(error) => {
                    self.store
                        .source_status(&declaration.definition.id, source_error(&error));
                    continue;
                }
            };
            let captured = observation.clone();
            let available = observation.available;
            let sample = observation.sample;
            let store = Arc::clone(&self.store);
            let declaration = declaration.clone();
            let id = declaration.definition.id.clone();
            let price = self
                .config
                .periodic
                .iter()
                .find(|entry| entry.id == id)
                .and_then(|entry| self.config.periodic_price(entry));
            let pricing = periodic_source::PriceRequest::new(price, &self.config.currency);
            let result = blocking(move || {
                store.source_update_captured(&declaration, captured, pricing?, &fence, now_ms())
            })
            .await;
            let status = match &result {
                // Keep the status installed by the completed control. A tick
                // or later event will capture again under its new revision.
                Ok("stale_capture") => continue,
                Ok(code) => *code,
                Err(error) => source_error(error),
            };
            self.store.source_status(
                &id,
                if available && sample.is_none() && status == "unavailable" {
                    "invalid_sample"
                } else {
                    status
                },
            );
        }
    }

    async fn on_meter(&mut self, point: &str, value: &Value, ts: u64) {
        let Some(&index) = self.by_point.get(point) else {
            return;
        };
        let Some(raw) = value.as_f64() else {
            return; // unavailable: nothing to count
        };
        let Some(factor) = self.factor(index) else {
            return;
        };
        let meter = self.config.meters[index].clone();
        if self.config.tariff.is_some() && meter.price.is_none() && self.periods.0.is_empty() {
            // No price yet: counters are cumulative, file it later.
            return;
        }
        let started = self.started;
        let next = if meter.integrate {
            self.integral(&meter.id)
                .observe(Some(raw * factor), ts, started)
        } else {
            Reading {
                kwh: raw * factor,
                ts,
            }
        };
        self.file(&meter, next).await;
    }

    /// An integrated meter's running energy (from the last filed reading).
    fn integral(&mut self, id: &str) -> &mut Integral {
        let filed = self.trackers.get(id).map_or(0.0, |t| t.last.kwh);
        self.integrals
            .entry(id.to_owned())
            .or_insert_with(|| Integral::new(filed))
    }

    /// Counts every held power until now (all meters, or one device's going
    /// offline: then nothing more is held).
    async fn hold_powers(&mut self, offline: Option<&moli_core::DeviceId>) {
        self.hold_powers_at(offline, now_ms()).await;
    }

    async fn hold_powers_at(&mut self, offline: Option<&moli_core::DeviceId>, now: u64) {
        let meters: Vec<MeterConfig> = self
            .config
            .meters
            .iter()
            .filter(|m| m.integrate || m.estimate)
            .filter(|m| {
                offline.is_none_or(|d| {
                    PointId::from(m.point.clone())
                        .split()
                        .is_some_and(|(device, _)| &device == d)
                })
            })
            .cloned()
            .collect();
        for meter in meters {
            if meter.estimate {
                let power = if offline.is_none() {
                    device_of(&meter.point).and_then(|id| estimate::watts_at(&self.hub, &id, now))
                } else {
                    None
                };
                self.record_estimate_at(&meter, power, now).await;
                continue;
            }
            let started = self.started;
            let integral = self.integral(&meter.id);
            let Some((kw, _)) = integral.held else {
                continue;
            };
            let held = offline.is_none().then_some(kw);
            let next = integral.observe(held, now, started);
            self.file(&meter, next).await;
        }
    }

    /// A meter's new reading (a counter's, or an integral's), filed.
    async fn file(&mut self, meter: &MeterConfig, next: Reading) {
        let Some(&tracker) = self.trackers.get(&meter.id) else {
            // First reading ever: the reference for the next ones.
            self.commit(&meter.id, Tracker::new(next), Vec::new()).await;
            return;
        };
        let mut tracker = tracker;
        match tracker.observe(next, meter.reset, self.config.max_power_kw) {
            Outcome::Hold => {
                // Remember a suspect reading (memory only).
                self.trackers.insert(meter.id.clone(), tracker);
            }
            Outcome::Rebase => {
                tracing::warn!(
                    meter = meter.id,
                    kwh = next.kwh,
                    "energy counter jumped to a new baseline: followed, nothing counted"
                );
                self.commit(&meter.id, tracker, Vec::new()).await;
            }
            Outcome::Consumed { from, kwh } => {
                let slices = self.slices(meter, kwh, from, next.ts);
                self.commit(&meter.id, tracker, slices).await;
            }
        }
    }

    /// Spreads `kwh` over `[from, to)` and prices each hour.
    fn slices(&self, meter: &MeterConfig, kwh: f64, from: u64, to: u64) -> Vec<HourRow> {
        let pieces = match &meter.period {
            Some(period) => {
                meter::spread_weighted(kwh, from, to, |a, b| self.periods.time_in(period, a, b))
            }
            None => meter::spread(kwh, from, to),
        };
        pieces
            .into_iter()
            .map(|(hour, kwh)| {
                // The price in the middle of the slice's own time.
                let middle = hour.max(from) / 2 + (hour + meter::HOUR_MS).min(to) / 2;
                let price = meter.price.or_else(|| {
                    self.periods
                        .at(middle)
                        .and_then(|p| self.config.period_price(p))
                });
                HourRow {
                    meter: meter.id.clone(),
                    hour,
                    kwh,
                    cost: price.map(|p| p * kwh),
                }
            })
            .collect()
    }

    /// Files a reading; memory follows only once it is on disk, so a failed
    /// write is carried by the next reading instead of being lost.
    async fn commit(&mut self, meter: &str, tracker: Tracker, slices: Vec<HourRow>) {
        let (store, id, last) = (Arc::clone(&self.store), meter.to_owned(), tracker.last);
        let hours = !slices.is_empty();
        match blocking(move || store.record(&id, last, &slices)).await {
            Ok(()) => {
                self.trackers.insert(meter.to_owned(), tracker);
                // A reading without an hour takes no room in the journal: it
                // does not say that the refusal is over.
                if hours {
                    self.refused = None;
                }
            }
            Err(e) => {
                let cause = Some(e.to_string());
                if !self.store.is_hot() || self.refused != cause {
                    tracing::warn!(
                        error = %e,
                        meter,
                        "energy reading not written, carried by the next one"
                    );
                    self.refused = cause;
                }
            }
        }
    }

    /// kWh per unit of the meter's point (Wh → 0.001). Unknown until the
    /// driver published the device; an energy-less unit is refused (looked
    /// up again when the device changes).
    fn factor(&mut self, index: usize) -> Option<f64> {
        let meter = &self.config.meters[index];
        if let Some(&f) = self.factors.get(&meter.id) {
            return f.is_finite().then_some(f);
        }
        let point = PointId::from(meter.point.clone());
        let (device, key) = point.split()?;
        let view = self.hub.device(&device)?;
        let factor = match (meter.integrate, &view.device.point(key)?.unit) {
            (false, Some(Unit::WattHour)) | (true, Some(Unit::Watt)) => 0.001,
            (false, Some(Unit::KiloWattHour)) => 1.0,
            (_, other) => {
                tracing::warn!(meter = meter.id, unit = ?other, integrate = meter.integrate, "energy meter point is not in Wh or kWh (W to integrate): ignored");
                f64::NAN
            }
        };
        self.factors.insert(meter.id.clone(), factor);
        factor.is_finite().then_some(factor)
    }
}

fn source_error(error: &EnergyError) -> &'static str {
    match error {
        EnergyError::Periodic(periodic::Rejected::Limit) => "limit",
        EnergyError::Periodic(periodic::Rejected::DefinitionChanged) => "binding_changed",
        _ => "storage_error",
    }
}

#[cfg(test)]
#[path = "../tests/estimate/support.rs"]
mod powercalc_test_support;

#[cfg(test)]
#[path = "../tests/estimate/recorder.rs"]
mod powercalc_recorder;

#[cfg(test)]
mod tests {
    use super::*;

    const H: u64 = meter::HOUR_MS;

    #[tokio::test]
    async fn periodic_admission_is_bounded_before_spawning_work() {
        let hub = Hub::new(moli_runtime::HubOptions::default()).unwrap();
        let store = Arc::new(Store::memory());
        let energy = Energy {
            inner: Arc::new(Inner {
                store,
                config: serde_json::from_str("{}").unwrap(),
                tz: TimeZone::get("UTC").unwrap(),
                hub,
                periodic_slot: Arc::new(tokio::sync::Semaphore::new(1)),
            }),
        };
        let definition: periodic::Definition = serde_json::from_str(
            r#"{"id":"synthetic","cycle":"day","timezone":"UTC","source":"delta","basis":"measured"}"#,
        ).unwrap();
        let input = periodic::Input {
            sequence: 1,
            ts: H,
            change: periodic::Change::Sample { kwh: 1.0 },
        };
        let permit = Arc::clone(&energy.inner.periodic_slot)
            .try_acquire_owned()
            .unwrap();
        assert!(matches!(
            energy
                .periodic_apply(definition.clone(), input.clone())
                .await,
            Err(EnergyError::Periodic(periodic::Rejected::Busy))
        ));
        assert!(
            energy
                .inner
                .store
                .periodic_state(&definition)
                .unwrap()
                .is_none()
        );
        drop(permit);
        assert!(
            !energy
                .periodic_apply(definition.clone(), input.clone())
                .await
                .unwrap()
                .duplicate
        );
        assert!(
            energy
                .periodic_apply(definition.clone(), input)
                .await
                .unwrap()
                .duplicate
        );
        assert_eq!(
            energy
                .periodic_state(definition.clone())
                .await
                .unwrap()
                .unwrap()
                .sequence,
            1
        );
        assert_eq!(
            energy
                .periodic_balances(definition, 0, 24 * H)
                .await
                .unwrap()[0]
                .consumed_kwh,
            1.0
        );
    }

    #[tokio::test]
    async fn periodic_abandoned_call_keeps_its_worker_slot_until_commit() {
        let dir =
            std::env::temp_dir().join(format!("moli-periodic-abandon-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("energy.db");
        let store = Arc::new(Store::open(&path).unwrap());
        let energy = Energy {
            inner: Arc::new(Inner {
                store,
                config: serde_json::from_str("{}").unwrap(),
                tz: TimeZone::get("UTC").unwrap(),
                hub: Hub::new(moli_runtime::HubOptions::default()).unwrap(),
                periodic_slot: Arc::new(tokio::sync::Semaphore::new(1)),
            }),
        };
        let definition: periodic::Definition = serde_json::from_str(
            r#"{"id":"synthetic","cycle":"day","timezone":"UTC","source":"delta","basis":"measured"}"#,
        ).unwrap();
        let input = periodic::Input {
            sequence: 1,
            ts: H,
            change: periodic::Change::Sample { kwh: 1.0 },
        };
        let blocker = rusqlite::Connection::open(&path).unwrap();
        blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
        let submitted = {
            let energy = energy.clone();
            let definition = definition.clone();
            let input = input.clone();
            tokio::spawn(async move { energy.periodic_apply(definition, input).await })
        };
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            while energy.inner.periodic_slot.available_permits() != 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        // No await occurs between admission and spawn_blocking: even when the
        // caller disappears, its accepted transaction owns the permit.
        submitted.abort();
        assert!(submitted.await.unwrap_err().is_cancelled());
        assert!(matches!(
            energy
                .periodic_apply(definition.clone(), input.clone())
                .await,
            Err(EnergyError::Periodic(periodic::Rejected::Busy))
        ));
        blocker.execute_batch("COMMIT").unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            while energy.inner.periodic_slot.available_permits() != 1 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert!(
            energy
                .periodic_apply(definition, input)
                .await
                .unwrap()
                .duplicate
        );
        drop(blocker);
        drop(energy);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn imports_price_unbilled_hours_by_hour_of_day() {
        let dir = std::env::temp_dir().join(format!("moli-energy-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let config: Config = serde_json::from_value(serde_json::json!({
            "meter": [
                { "id": "hc", "name": "HC", "point": "z:l/1", "role": "grid", "price": 0.1 },
                { "id": "hp", "name": "HP", "point": "z:l/2", "role": "grid", "price": 0.2 },
                { "id": "general", "name": "G", "point": "p:e/1", "role": "total" },
            ]
        }))
        .unwrap();
        let day = 24 * H;
        let r = |meter: &str, hour: u64, kwh: f64| ImportRow {
            meter: meter.into(),
            hour,
            kwh,
        };
        let rows = [
            r("hc", 3 * H, 1.0),            // 03:00 UTC is « creuse »…
            r("general", 3 * H, 1.0),       // …billed that very hour
            r("general", day + 3 * H, 2.0), // the Linky did not move: learnt
            r("hp", 15 * H, 1.0),
            r("general", 9 * H, 1.0),     // nothing known at 09:00
            r("nope", 3 * H, 1.0),        // unknown meter
            r("general", 3 * H + 5, 1.0), // not on the hour
        ];
        let path = dir.join("energy.db");
        let report = import(&path, &config, &rows).unwrap();
        assert_eq!((report.inserted, report.invalid), (5, 2));
        let costs: HashMap<(String, u64), Option<f64>> = Store::open(&path)
            .unwrap()
            .hours(0, 10 * day)
            .unwrap()
            .into_iter()
            .map(|row| ((row.meter, row.hour), row.cost))
            .collect();
        let cost = |m: &str, h: u64| costs[&(m.to_owned(), h)];
        assert_eq!(cost("general", 3 * H), Some(0.1));
        assert_eq!(cost("general", day + 3 * H), Some(0.2));
        assert_eq!(cost("general", 9 * H), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn periods_answer_what_each_moment_was() {
        let mut p = Periods::default();
        assert_eq!(p.time_in("HC", 0, H), H, "unknown: all eligible");
        assert!(p.push(10 * H, "HP.."));
        assert!(p.push(22 * H, "HC.."));
        assert!(!p.push(21 * H, "HP.."), "backlog after a lag: ignored");
        assert_eq!(p.at(23 * H), Some("HC.."));
        assert_eq!(p.at(12 * H), Some("HP.."));
        assert_eq!(p.at(H), Some("HP.."), "before records: the earliest");
        // 20:00 → 24:00: two hours of each.
        assert_eq!(p.time_in("hc", 20 * H, 24 * H), 2 * H);
        assert_eq!(p.time_in("HP", 20 * H, 24 * H), 2 * H);
        // Before 10:00 nothing is known: eligible.
        assert_eq!(p.time_in("HC", 8 * H, 11 * H), 2 * H);
    }
}

#[cfg(test)]
mod periodic_source_r1 {
    use super::*;
    use moli_core::{Access, Device, Kind, PointSpec, Semantic};
    use moli_runtime::{BoxFuture, Driver, DriverCtx, HubOptions, spawn_driver};
    use std::sync::Mutex;
    use tokio::sync::{mpsc, oneshot};

    enum Update {
        Unit(Unit),
        Index(f64),
    }
    type Message = (Update, oneshot::Sender<()>);
    struct Source {
        updates: Mutex<Option<mpsc::Receiver<Message>>>,
        ready: Mutex<Option<oneshot::Sender<()>>>,
    }
    fn device(ctx: &DriverCtx, unit: Unit) -> Device {
        Device {
            id: ctx.device_id("meter"),
            instance: ctx.instance().clone(),
            native_name: "Synthetic index".into(),
            manufacturer: None,
            model: None,
            description: None,
            native_room: None,
            members: Vec::new(),
            points: vec![PointSpec {
                key: "index".into(),
                label: "Index".into(),
                semantic: Semantic::Energy,
                kind: Kind::Numeric {
                    min: Some(0.0),
                    max: None,
                    step: None,
                },
                unit: Some(unit),
                access: Access {
                    read: true,
                    write: false,
                },
            }],
        }
    }
    impl Driver for Source {
        fn kind(&self) -> &'static str {
            "synthetic"
        }
        fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
            let mut updates = self.updates.lock().unwrap().take().unwrap();
            Box::pin(async move {
                let id = ctx.device_id("meter");
                ctx.upsert_device(device(ctx, Unit::KiloWattHour));
                ctx.set_availability(&id, true);
                ctx.ready();
                let _ = self.ready.lock().unwrap().take().unwrap().send(());
                while let Some((update, ack)) = updates.recv().await {
                    // Enforce distinct real timestamps after persistent activation.
                    tokio::time::sleep(std::time::Duration::from_millis(2)).await;
                    match update {
                        Update::Unit(unit) => ctx.upsert_device(device(ctx, unit)),
                        Update::Index(value) => ctx.pulse_state(&id, "index", Value::Float(value)),
                    }
                    let _ = ack.send(());
                }
                Ok(())
            })
        }
    }
    struct Fixture {
        recorder: Recorder,
        declaration: periodic_source::Declaration,
        events: tokio::sync::broadcast::Receiver<Event>,
        updates: mpsc::Sender<Message>,
        stop: CancellationToken,
        driver: JoinHandle<()>,
    }
    impl Fixture {
        async fn new() -> Self {
            let hub = Hub::new(HubOptions::default()).unwrap();
            let events = hub.subscribe();
            let config: Config = serde_json::from_value(serde_json::json!({
                "meter":[{"id":"index","name":"Index","point":"synthetic:meter/index","role":"total","reset":"never"}],
                "periodic":[{"id":"day","name":"Daily","meter":"index","cycle":"day"}]
            })).unwrap();
            let declaration =
                periodic_source::Declaration::of(&config, &config.periodic[0]).unwrap();
            let store = Arc::new(Store::memory());
            store.source_activate(&declaration, now_ms()).unwrap();
            let recorder = Recorder::new(hub.clone(), config, HashMap::new(), store);
            let (updates, receiver) = mpsc::channel(4);
            let (send, wait) = oneshot::channel();
            let stop = CancellationToken::new();
            let driver = spawn_driver(
                &hub,
                "synthetic".into(),
                Arc::new(Source {
                    updates: Mutex::new(Some(receiver)),
                    ready: Mutex::new(Some(send)),
                }),
                stop.clone(),
            );
            tokio::time::timeout(std::time::Duration::from_secs(2), wait)
                .await
                .unwrap()
                .unwrap();
            Self {
                recorder,
                declaration,
                events,
                updates,
                stop,
                driver,
            }
        }
        async fn update(&self, update: Update) {
            let (send, wait) = oneshot::channel();
            self.updates.send((update, send)).await.unwrap();
            tokio::time::timeout(std::time::Duration::from_secs(2), wait)
                .await
                .unwrap()
                .unwrap();
        }
        async fn publish(&mut self, value: f64) -> (Value, u64) {
            self.update(Update::Index(value)).await;
            tokio::time::timeout(std::time::Duration::from_secs(2), async {
                loop {
                    if let Event::State {
                        point, value, ts, ..
                    } = self.events.recv().await.unwrap()
                        && point.as_str() == "synthetic:meter/index"
                        && value.as_f64().is_some()
                    {
                        return (value, ts);
                    }
                }
            })
            .await
            .unwrap()
        }
        async fn deliver(&mut self, event: &(Value, u64)) {
            self.recorder
                .on_state("synthetic:meter/index", &event.0, event.1)
                .await;
        }
        fn snapshot(&self) -> Option<periodic::Snapshot> {
            self.recorder
                .store
                .periodic_state(&self.declaration.definition)
                .unwrap()
        }
        fn amount(&self) -> Option<f64> {
            let rows = self
                .recorder
                .store
                .periodic_balances(&self.declaration.definition, 0, i64::MAX as u64)
                .unwrap();
            (!rows.is_empty()).then(|| rows.iter().map(|r| r.consumed_kwh).sum())
        }
        async fn close(self) {
            self.stop.cancel();
            tokio::time::timeout(std::time::Duration::from_secs(2), self.driver)
                .await
                .unwrap()
                .unwrap();
        }
    }
    #[tokio::test]
    async fn periodic_source_r1_queued_kwh_event_cannot_bind_to_a_new_wh_descriptor() {
        let mut f = Fixture::new().await;
        f.recorder.read_periodic().await;
        let retained = f.publish(0.5).await;
        f.update(Update::Unit(Unit::WattHour)).await;
        assert_eq!(
            f.recorder
                .hub
                .state(&PointId::from("synthetic:meter/index"))
                .unwrap()
                .value,
            Value::Null
        );
        f.deliver(&retained).await;
        let after_retained = f.snapshot();
        let fresh = f.publish(500.0).await;
        f.deliver(&fresh).await;
        let fresh_anchor = f.snapshot().unwrap().source_kwh;
        let before_equal = f.amount();
        let equal = f.publish(500.0).await;
        f.deliver(&equal).await;
        let amount = f.amount();
        f.close().await;
        assert!(
            after_retained.is_none(),
            "an event from the old descriptor must not create the first anchor"
        );
        assert_eq!(fresh_anchor, Some(0.5));
        assert!(before_equal.is_none());
        assert_eq!(
            amount,
            Some(0.0),
            "same physical index in Wh must not invent 0.4995 kWh"
        );
    }
    #[tokio::test]
    async fn periodic_source_r1_stable_unit_still_counts_a_real_increment() {
        let mut f = Fixture::new().await;
        let first = f.publish(0.5).await;
        f.deliver(&first).await;
        let second = f.publish(1.0).await;
        f.deliver(&second).await;
        assert_eq!(f.amount(), Some(0.5));
        assert_eq!(f.snapshot().unwrap().sequence, 2);
        f.close().await;
    }
    #[tokio::test]
    async fn periodic_source_r1_reread_uses_the_current_sample_and_its_unit() {
        let mut f = Fixture::new().await;
        let _retained = f.publish(0.5).await;
        f.update(Update::Unit(Unit::WattHour)).await;
        f.recorder.read_periodic().await;
        assert!(f.snapshot().is_none());
        let _fresh = f.publish(500.0).await;
        f.recorder.read_periodic().await;
        assert_eq!(f.snapshot().unwrap().source_kwh, Some(0.5));
        let _equal = f.publish(500.0).await;
        f.recorder.read_periodic().await;
        assert_eq!(f.amount(), Some(0.0));
        f.close().await;
    }
    #[tokio::test]
    async fn periodic_source_r1_retained_capture_cannot_halt_a_completed_reset() {
        let mut f = Fixture::new().await;
        let first = f.publish(100.0).await;
        f.deliver(&first).await;
        let second = f.publish(100.5).await;
        f.deliver(&second).await;
        let fence = f
            .recorder
            .store
            .source_capture_fences(std::slice::from_ref(&f.declaration))
            .unwrap()
            .remove(0);
        let retained = periodic_source::observation(&f.recorder.hub, "synthetic:meter/index");
        f.update(Update::Unit(Unit::WattHour)).await;
        let _replacement = f.publish(50_000.0).await;
        let current = periodic_source::observation(&f.recorder.hub, "synthetic:meter/index");
        let reading = current.sample.unwrap();
        let reset = periodic_operations::OperationRequest::Reset {
            request_id: "capture_reset".into(),
            expected_revision: 0,
            candidate: periodic_operations::ResetCandidate {
                descriptor: current.descriptor.clone().unwrap(),
                ts: reading.ts,
                kwh: reading.kwh,
            },
            accept_replacement: true,
        };
        let pricing = periodic_source::PriceRequest::new(None, "EUR").unwrap();
        let receipt = f
            .recorder
            .store
            .source_operation(
                &f.declaration,
                &reset,
                Some(&current),
                pricing.clone(),
                now_ms(),
            )
            .unwrap();
        let before = serde_json::to_value(
            f.recorder
                .store
                .source_control(&f.declaration, None, None)
                .unwrap(),
        )
        .unwrap();
        let retained_status = f
            .recorder
            .store
            .source_update_captured(&f.declaration, retained, pricing.clone(), &fence, now_ms())
            .unwrap();
        let after = serde_json::to_value(
            f.recorder
                .store
                .source_control(&f.declaration, None, None)
                .unwrap(),
        )
        .unwrap();
        let fresh = f.publish(50_200.0).await;
        f.deliver(&fresh).await;
        let quantity = f.amount();
        let retry = f
            .recorder
            .store
            .source_operation(&f.declaration, &reset, None, pricing, 1)
            .unwrap();
        f.close().await;
        assert_eq!(
            after, before,
            "retained capture must not undo a completed reset"
        );
        assert_ne!(retained_status, "discontinuity");
        assert!((quantity.unwrap() - 0.7).abs() < 1e-9);
        assert!(retry.duplicate);
        assert_eq!(retry.state, receipt.state);
    }

    #[tokio::test]
    async fn periodic_source_r1_rebase_requires_three_consumed_coherent_observations() {
        let mut f = Fixture::new().await;
        for value in [100.0, 100.5, 50.0, 50.1, 50.2] {
            let event = f.publish(value).await;
            // Await the real recorder, not merely publication into the Hub.
            f.deliver(&event).await;
        }
        let status = f
            .recorder
            .store
            .source_info(&f.declaration, "Counter", now_ms())
            .status;
        let sequence = f.snapshot().unwrap().sequence;
        let amount = f.amount();
        f.close().await;
        assert_eq!(status, "discontinuity");
        assert_eq!(sequence, 2);
        assert_eq!(amount, Some(0.5));
    }
}
