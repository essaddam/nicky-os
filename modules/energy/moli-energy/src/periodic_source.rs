//! Adapter for declared measured indexes. The Store owns all ingestion state;
//! the recorder owns scheduling. No second clock, worker or measured total.
use moli_core::{Kind, PointId, Semantic, Unit};
use moli_runtime::{DeviceView, Hub};
use serde::{Deserialize, Serialize};

use crate::config::PeriodicConfig;
use crate::meter::{Outcome, Reading, Tracker};
use crate::periodic::{Basis, Cycle, Definition, Source, Tariff};
use crate::periodic_operations::Operations;
pub(crate) use crate::periodic_operations::SourceDescriptor as Descriptor;
use crate::{Config, EnergyError, Step};

// Exact finite values define observation identity. A tolerance would silently
// accept conflicting readings; IEEE equality intentionally equates +/- zero.
#[allow(clippy::float_cmp)]
pub(crate) fn same_index(a: f64, b: f64) -> bool {
    a == b
}

pub(crate) const CONFIGURED_TARIFF: &str = "configured";

fn valid_currency(currency: &str) -> bool {
    !currency.is_empty() && currency.len() <= 64 && !currency.chars().any(char::is_control)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PriceRequest {
    pub price: Option<f64>,
    // Invalid configuration currency is a bounded monetary state, not a new
    // physical binding or an unbounded string in the durable checkpoint.
    pub currency: Option<String>,
}
impl PriceRequest {
    pub fn new(price: Option<f64>, currency: &str) -> Result<Self, EnergyError> {
        if price.is_some_and(|p| !p.is_finite() || p < 0.0) {
            return Err(crate::periodic::Rejected::InvalidInput.into());
        }
        Ok(Self {
            price: price.map(|p| if same_index(p, 0.0) { 0.0 } else { p }),
            currency: valid_currency(currency).then(|| currency.to_owned()),
        })
    }
    fn valid(&self) -> bool {
        self.price.is_none_or(|p| p.is_finite() && p >= 0.0)
            && self.currency.as_deref().is_none_or(valid_currency)
    }
}

/// Permanent writer barrier and a single coalesced configuration intention.
/// No tariff history, physical identity change, or renewable price clock.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pricing {
    pub version: u8,
    pub registry_currency: Option<String>,
    pub desired: PriceRequest,
    pub applied: Option<f64>,
    pub applied_at: Option<u64>,
    pub bridge_unknown: bool,
    pub armed_at: Option<u64>,
    pub overflow: bool,
}
impl Pricing {
    pub fn new(desired: PriceRequest, armed_at: u64) -> Self {
        let has_price = desired.price.is_some();
        Self {
            version: 1,
            registry_currency: has_price.then(|| desired.currency.clone()).flatten(),
            desired,
            applied: None,
            applied_at: None,
            bridge_unknown: has_price,
            armed_at: has_price.then_some(armed_at),
            overflow: false,
        }
    }
    pub fn sync(&mut self, desired: PriceRequest, now: u64, snapshot_at: Option<u64>) {
        if self.desired == desired {
            return;
        }
        if self.registry_currency.is_none() && desired.price.is_some() {
            self.registry_currency.clone_from(&desired.currency);
        }
        self.desired = desired;
        self.bridge_unknown = true;
        self.armed_at = Some(
            now.max(self.armed_at.unwrap_or(0))
                .max(snapshot_at.unwrap_or(0)),
        );
        self.overflow = false;
    }
    pub fn eligible_price(&self) -> Option<f64> {
        if self.overflow
            || self.desired.currency.is_none()
            || self.desired.currency != self.registry_currency
        {
            return None;
        }
        self.desired.price
    }
    pub fn tariff(&self) -> Tariff {
        self.applied.map_or_else(Tariff::default, |price| Tariff {
            name: Some(CONFIGURED_TARIFF.into()),
            price_per_kwh: Some(price),
        })
    }
    fn valid(&self) -> bool {
        let date = |ts: u64| i64::try_from(ts).is_ok();
        self.version == 1
            && self.desired.valid()
            && self.registry_currency.as_deref().is_none_or(valid_currency)
            && (self.desired.price.is_none()
                || self.desired.currency.is_none()
                || self.registry_currency.is_some())
            && self.applied.is_none_or(|p| p.is_finite() && p >= 0.0)
            && (self.applied.is_none()
                || (self.registry_currency.is_some() && self.applied_at.is_some()))
            && self.applied_at.is_none_or(date)
            && self.armed_at.is_none_or(date)
            && (!self.bridge_unknown || self.armed_at.is_some())
            && (!self.overflow || (self.applied.is_none() && self.desired.price.is_some()))
            && (self.bridge_unknown || self.applied == self.eligible_price())
    }
    pub fn info(&self) -> PricingInfo {
        let status = if self.desired.currency.is_none() {
            "invalid_currency"
        } else if self.registry_currency.is_some()
            && self.desired.currency != self.registry_currency
        {
            "currency_mismatch"
        } else if self.overflow {
            "overflow"
        } else if self.bridge_unknown {
            "pending"
        } else if self.desired.price.is_none() {
            "unconfigured"
        } else {
            "ready"
        };
        PricingInfo {
            currency: self.registry_currency.clone(),
            configured_price: self.desired.price,
            applied_price: self.applied,
            applied_at: self.applied_at,
            armed_at: self.armed_at,
            pending: self.bridge_unknown,
            status,
            source: "config",
        }
    }
}

// Missing means a legacy checkpoint. Present null/invalid means corrupt; it
// must never silently fall back to the pre-pricing writer format.
fn present_pricing<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Pricing>, D::Error> {
    Pricing::deserialize(deserializer).map(Some)
}

#[derive(Clone, Debug, Serialize)]
pub struct PricingInfo {
    pub currency: Option<String>,
    pub configured_price: Option<f64>,
    pub applied_price: Option<f64>,
    pub applied_at: Option<u64>,
    pub armed_at: Option<u64>,
    pub pending: bool,
    pub status: &'static str,
    pub source: &'static str,
}
impl PricingInfo {
    pub(crate) fn legacy() -> Self {
        Self {
            currency: None,
            configured_price: None,
            applied_price: None,
            applied_at: None,
            armed_at: None,
            pending: false,
            status: "unconfigured",
            source: "config",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Declaration {
    pub definition: Definition,
    pub meter: Option<String>,
    pub point: Option<String>,
    pub max_power_kw: Option<f64>,
    // Explicit normalizer contract; changing it cannot silently adopt a row.
    pub normalization: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub producer: Option<String>,
}
impl Declaration {
    pub fn of(config: &Config, entry: &PeriodicConfig) -> Result<Self, EnergyError> {
        if entry.meter.is_some() == entry.delta.is_some() {
            return Err(EnergyError::Invalid("periodic.source_xor".into()));
        }
        if entry.name.is_empty()
            || entry.name.len() > 256
            || entry.name.chars().any(char::is_control)
        {
            return Err(EnergyError::Invalid("periodic.invalid_name".into()));
        }
        if !config.max_power_kw.is_finite() || config.max_power_kw <= 0.0 {
            return Err(EnergyError::Invalid("periodic.invalid_power".into()));
        }
        if let Some(delta) = &entry.delta {
            if !crate::periodic_operations::identifier(&delta.producer)
                || delta.price.is_some_and(|p| !p.is_finite() || p < 0.0)
            {
                return Err(EnergyError::Invalid("periodic.invalid_delta".into()));
            }
            let definition = Definition {
                id: entry.id.clone(),
                cycle: entry.cycle,
                timezone: config.timezone.clone(),
                source: Source::Delta,
                basis: Basis::Measured,
            };
            definition.zone()?;
            return Ok(Self {
                definition,
                meter: None,
                point: None,
                max_power_kw: None,
                normalization: "explicit-seq-v1".into(),
                producer: Some(delta.producer.clone()),
            });
        }
        let meter = config
            .meters
            .iter()
            .find(|m| Some(&m.id) == entry.meter.as_ref())
            .ok_or_else(|| EnergyError::Invalid("periodic.unknown_meter".into()))?;
        if meter.integrate
            || meter.estimate
            || meter.reset != crate::Reset::Never
            || meter.period.is_some()
        {
            return Err(EnergyError::Invalid("periodic.unsupported_source".into()));
        }
        let definition = Definition {
            id: entry.id.clone(),
            cycle: entry.cycle,
            timezone: config.timezone.clone(),
            source: Source::Cumulative,
            basis: Basis::Measured,
        };
        definition.zone()?;
        Ok(Self {
            definition,
            meter: Some(meter.id.clone()),
            point: Some(meter.point.clone()),
            max_power_kw: Some(config.max_power_kw),
            normalization: "tracker-v1/never/unfiltered".into(),
            producer: None,
        })
    }
}

/// Conservative proof available in the current Hub: a read-only numeric Energy
/// point in Wh/kWh, published by a driver, excluding computed/virtual controls.
/// Driver-declared measurements remain subject to that driver's contract.
pub(crate) fn descriptor(hub: &Hub, declaration: &Declaration) -> Result<Descriptor, &'static str> {
    let point = PointId::from(declaration.point.clone().ok_or("invalid_source")?);
    let (id, key) = point.split().ok_or("invalid_source")?;
    let view = hub.device(&id).ok_or("missing")?;
    descriptor_in(&view, key)
}

fn descriptor_in(view: &DeviceView, key: &str) -> Result<Descriptor, &'static str> {
    let spec = view.device.point(key).ok_or("invalid_source")?;
    if !matches!(spec.kind, Kind::Numeric { .. })
        || !spec.access.read
        || spec.access.write
        || spec.semantic != Semantic::Energy
    {
        return Err("invalid_source");
    }
    let (unit, factor) = match &spec.unit {
        Some(Unit::WattHour) => ("Wh", 0.001),
        Some(Unit::KiloWattHour) => ("kWh", 1.0),
        _ => return Err("invalid_source"),
    };
    Ok(Descriptor {
        instance: view.device.instance.to_string(),
        manufacturer: view.device.manufacturer.as_deref().map(str::to_owned),
        model: view.device.model.as_deref().map(str::to_owned),
        unit: unit.into(),
        factor,
        basis: Basis::Measured,
    })
}

pub(crate) fn available(hub: &Hub, declaration: &Declaration) -> bool {
    declaration
        .point
        .as_ref()
        .and_then(|point| {
            PointId::from(point.clone())
                .split()
                .and_then(|(id, _)| hub.device(&id))
        })
        .is_some_and(|v| v.online == Some(true))
}

/// A single Hub model read captures descriptor, availability and raw sample.
/// Queued events only wake the recorder; they cannot supply a raw value under
/// a descriptor published later. Never combine separate state()/device() reads.
#[derive(Clone, Debug)]
pub(crate) struct Observation {
    pub descriptor: Result<Descriptor, &'static str>,
    pub available: bool,
    pub sample: Option<Reading>,
}

/// Read before DeviceView, then compared inside the ingestion transaction.
/// A control can invalidate an entire retained day/month capture without
/// changing the driver timestamp or reading the Hub under the SQL lock.
#[derive(Clone, Debug)]
pub(crate) struct CaptureFence {
    pub id: String,
    pub revision: u64,
}

pub(crate) fn observation(hub: &Hub, point: &str) -> Observation {
    let point = PointId::from(point.to_owned());
    let Some((device, key)) = point.split() else {
        return Observation {
            descriptor: Err("invalid_source"),
            available: false,
            sample: None,
        };
    };
    let Some(view) = hub.device(&device) else {
        return Observation {
            descriptor: Err("missing"),
            available: false,
            sample: None,
        };
    };
    let descriptor = descriptor_in(&view, key);
    let available = view.online == Some(true);
    let sample = if available {
        descriptor.as_ref().ok().and_then(|d| {
            let sample = view.state.get(key)?;
            sample.value.as_f64().map(|raw| Reading {
                kwh: raw * d.factor,
                ts: sample.ts,
            })
        })
    } else {
        None
    };
    Observation {
        descriptor,
        available,
        sample,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Checkpoint {
    pub declaration: Declaration,
    pub activated_at: u64,
    pub descriptor: Option<Descriptor>,
    pub tracker: Option<Tracker>,
    pub last_seen: Option<Reading>,
    pub first_anchor: Option<u64>,
    pub halted: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present_pricing"
    )]
    pub pricing: Option<Pricing>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present_operations"
    )]
    pub operations: Option<Operations>,
}
fn present_operations<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Operations>, D::Error> {
    Operations::deserialize(d).map(Some)
}
impl Checkpoint {
    pub fn new(declaration: Declaration, activated_at: u64) -> Self {
        let operations = (declaration.definition.source == Source::Delta).then(Operations::default);
        Self {
            declaration,
            activated_at,
            descriptor: None,
            tracker: None,
            last_seen: None,
            first_anchor: None,
            halted: false,
            pricing: None,
            operations,
        }
    }
    /// A suspect persists without an artificial periodic Input or sequence.
    pub fn observe(&mut self, next: Reading, now: u64) -> Result<bool, &'static str> {
        if self.halted {
            return Err("discontinuity");
        }
        if next.ts > now {
            return Err("future");
        }
        if next.ts <= self.activated_at {
            return Ok(false);
        }
        if !next.kwh.is_finite() || next.kwh < 0.0 || i64::try_from(next.ts).is_err() {
            return Err("invalid_sample");
        }
        if let Some(last) = self.last_seen {
            if next.ts < last.ts {
                return Err("out_of_order");
            }
            if next.ts == last.ts {
                return if same_index(next.kwh, last.kwh) {
                    Ok(false)
                } else {
                    Err("conflict")
                };
            }
        }
        self.last_seen = Some(next);
        let Some(tracker) = self.tracker.as_mut() else {
            self.tracker = Some(Tracker::new(next));
            self.first_anchor = Some(next.ts);
            return Ok(true);
        };
        let equal = same_index(next.kwh, tracker.last.kwh);
        match tracker.observe(
            next,
            crate::Reset::Never,
            self.declaration.max_power_kw.ok_or("invalid_source")?,
        ) {
            Outcome::Rebase => {
                self.halted = true;
                Ok(false)
            }
            Outcome::Consumed { .. } => Ok(true),
            Outcome::Hold => Ok(equal),
        }
    }
    pub fn valid(&self) -> bool {
        let source_valid = match self.declaration.definition.source {
            Source::Cumulative => {
                self.declaration.normalization == "tracker-v1/never/unfiltered"
                    && self.declaration.producer.is_none()
                    && self.declaration.meter.is_some()
                    && self.declaration.point.is_some()
                    && self
                        .declaration
                        .max_power_kw
                        .is_some_and(|p| p.is_finite() && p > 0.0)
                    && self.tracker.is_some() == self.first_anchor.is_some()
                    && self.operations.as_ref().is_none_or(|o| {
                        o.delivery.is_none() && o.gap_since.is_none() && o.control.is_some()
                    })
            }
            Source::Delta => {
                self.declaration.normalization == "explicit-seq-v1"
                    && self
                        .declaration
                        .producer
                        .as_deref()
                        .is_some_and(crate::periodic_operations::identifier)
                    && self.declaration.meter.is_none()
                    && self.declaration.point.is_none()
                    && self.declaration.max_power_kw.is_none()
                    && self.tracker.is_none()
                    && self.descriptor.is_none()
                    && self.operations.is_some()
                    && self.first_anchor.is_some() == self.last_seen.is_some()
            }
        };
        self.declaration.definition.zone().is_ok()
            && self.declaration.definition.basis == Basis::Measured
            && source_valid
            && self.operations.as_ref().is_none_or(Operations::valid)
            && self.operations.as_ref().is_none_or(|o| {
                o.delivery.as_ref().is_none_or(|r| {
                    r.request.delivery().is_some_and(|(producer, _, ts, _)| {
                        self.declaration.producer.as_deref() == Some(producer)
                            && ts > self.activated_at
                            && r.receipt.state.source_kwh.is_none()
                    })
                }) && o.gap_since.is_none_or(|at| {
                    at > self.activated_at
                        && o.delivery.as_ref().is_some_and(|r| {
                            r.request.delivery().is_some_and(|(_, _, ts, _)| at <= ts)
                        })
                }) && (self.declaration.definition.source != Source::Delta
                    || o.control.as_ref().is_none_or(|r| {
                        matches!(
                            &r.request,
                            crate::periodic_operations::OperationRequest::Correction { .. }
                        )
                    }))
            })
            && self.pricing.as_ref().is_none_or(Pricing::valid)
            && self.pricing.as_ref().is_none_or(|p| {
                p.applied_at
                    .is_none_or(|at| self.first_anchor.is_some_and(|first| at >= first))
                    && p.armed_at.is_none_or(|at| at >= self.activated_at)
            })
            && i64::try_from(self.activated_at).is_ok()
            && self.descriptor.as_ref().is_none_or(|d| {
                d.basis == Basis::Measured
                    && ((d.unit == "Wh" && same_index(d.factor, 0.001))
                        || (d.unit == "kWh" && same_index(d.factor, 1.0)))
            })
            && self.tracker.as_ref().is_none_or(Tracker::valid_checkpoint)
            && self.last_seen.is_none_or(|r| {
                r.kwh.is_finite()
                    && r.kwh >= 0.0
                    && r.ts > self.activated_at
                    && i64::try_from(r.ts).is_ok()
            })
            && self
                .tracker
                .is_none_or(|t| self.last_seen.is_some_and(|r| r.ts >= t.last.ts))
    }
}

/// A quantity known only over observations since its first anchor. Never added
/// to the measured hourly totals; no synthetic zero for an absent balance.
#[derive(Clone, Debug, Serialize)]
pub struct Window {
    pub from: u64,
    pub to: u64,
    pub kwh: Option<f64>,
    pub consumed_kwh: Option<f64>,
    pub correction_kwh: Option<f64>,
    pub adjusted: bool,
    pub cost: Option<f64>,
    pub cost_status: &'static str,
    pub partial: bool,
    pub allocation_estimated: bool,
}
#[derive(Clone, Debug, Serialize)]
pub struct PeriodicInfo {
    pub id: String,
    pub name: String,
    pub meter: Option<String>,
    pub point: Option<String>,
    pub source: Source,
    pub producer: Option<String>,
    pub delivery_sequence: Option<u64>,
    pub last_delta_kwh: Option<f64>,
    pub cycle: Cycle,
    pub timezone: String,
    pub basis: Basis,
    pub status: String,
    pub source_available: bool,
    pub activated_at: Option<u64>,
    pub sequence: u64,
    pub consumed_at: Option<u64>,
    pub source_kwh: Option<f64>,
    pub pricing: PricingInfo,
    pub current: Option<Window>,
    pub previous: Option<Window>,
}
impl PeriodicInfo {
    pub(crate) fn empty(declaration: &Declaration, name: &str) -> Self {
        let def = &declaration.definition;
        Self {
            id: def.id.clone(),
            name: name.into(),
            meter: declaration.meter.clone(),
            point: declaration.point.clone(),
            source: def.source,
            producer: declaration.producer.clone(),
            delivery_sequence: None,
            last_delta_kwh: None,
            cycle: def.cycle,
            timezone: def.timezone.clone(),
            basis: Basis::Measured,
            status: "initializing".into(),
            source_available: false,
            activated_at: None,
            sequence: 0,
            consumed_at: None,
            source_kwh: None,
            pricing: PricingInfo::legacy(),
            current: None,
            previous: None,
        }
    }
}
pub(crate) fn step(cycle: Cycle) -> Step {
    match cycle {
        Cycle::Day => Step::Day,
        Cycle::Month => Step::Month,
    }
}
