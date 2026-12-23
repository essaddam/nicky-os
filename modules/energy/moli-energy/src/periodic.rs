//! Explicit, ordered inputs for periodic counters. No clock, bus or task.
//!
//! A cumulative difference has measured energy but only an estimated temporal
//! allocation, as in the existing hourly recorder. Deltas belong to their input
//! instant. The caller owns sequencing, gap detection and authorization; these
//! library methods do not authorize a correction or activate a definition.

use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

use crate::EnergyError;
use crate::meter::kept_too_high;
use crate::report::{self, Step};

pub const MAX_METERS: usize = 128;
pub const MAX_TARIFF_CHANGES: usize = 128;
pub const MAX_FRAGMENTS: usize = 512;
pub const MAX_BALANCES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cycle {
    Day,
    Month,
}

impl Cycle {
    fn step(self) -> Step {
        match self {
            Self::Day => Step::Day,
            Self::Month => Step::Month,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Cumulative,
    Delta,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Basis {
    Measured,
    Estimated,
}

/// Immutable for a storage identity. Reconfiguration needs a separate, explicit
/// migration contract; a changed definition never silently reuses old balances.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub id: String,
    pub cycle: Cycle,
    pub timezone: String,
    pub source: Source,
    pub basis: Basis,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tariff {
    pub name: Option<String>,
    pub price_per_kwh: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    Sample {
        kwh: f64,
    },
    Reset {
        kwh: f64,
    },
    Tariff(Tariff),
    /// Adjust an already observed cycle/tariff. The signed cost is explicit;
    /// absent cost means unknown, never the price of the current tariff.
    Correction {
        cycle_start: u64,
        tariff: Option<String>,
        kwh: f64,
        cost: Option<f64>,
    },
    Gap,
    /// Move the current cycle without inventing a zero measurement.
    Advance,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    /// Starts at one, includes tariff/reset/correction/gap events, no holes.
    pub sequence: u64,
    /// UTC milliseconds. Equal instants are allowed with distinct sequences.
    pub ts: u64,
    pub change: Change,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub sequence: u64,
    pub ts: u64,
    pub cycle_start: u64,
    pub tariff: Tariff,
    pub source_kwh: Option<f64>,
    pub available: bool,
    pub gaps: u64,
    pub resets: u64,
    pub basis: Basis,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Receipt {
    pub duplicate: bool,
    pub state: Snapshot,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Balance {
    pub cycle_start: u64,
    pub tariff: Option<String>,
    pub consumed_kwh: f64,
    pub correction_kwh: f64,
    pub cost: Option<f64>,
    /// Energy provenance and temporal allocation are separate facts.
    pub basis: Basis,
    pub allocation_estimated: bool,
}

/// Stable machine codes for callers to translate at their own surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Rejected {
    #[error("periodic.invalid_definition")]
    InvalidDefinition,
    #[error("periodic.definition_changed")]
    DefinitionChanged,
    #[error("periodic.invalid_input")]
    InvalidInput,
    #[error("periodic.sequence_conflict")]
    SequenceConflict,
    #[error("periodic.sequence_gap")]
    SequenceGap,
    #[error("periodic.out_of_order")]
    OutOfOrder,
    #[error("periodic.source_decrease")]
    SourceDecrease,
    #[error("periodic.zero_duration")]
    ZeroDuration,
    #[error("periodic.unknown_balance")]
    UnknownBalance,
    #[error("periodic.limit")]
    Limit,
    #[error("periodic.busy")]
    Busy,
    /// Balances live in `energy.db` only; the recent writer has no table for them.
    #[error("periodic.unsupported_storage")]
    UnsupportedStorage,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct State {
    pub definition: Definition,
    pub snapshot: Snapshot,
    pub last: Input,
    anchor: Option<(u64, f64)>,
    tariffs: Vec<(u64, Tariff)>,
}

fn valid_name(name: Option<&str>) -> bool {
    name.is_none_or(|name| {
        !name.is_empty() && name.len() <= 64 && !name.chars().any(char::is_control)
    })
}

impl Definition {
    pub(crate) fn zone(&self) -> Result<TimeZone, EnergyError> {
        if self.id.is_empty()
            || self.id.len() > 64
            || !self
                .id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
            || self.timezone.len() > 128
        {
            return Err(Rejected::InvalidDefinition.into());
        }
        TimeZone::get(&self.timezone).map_err(|_| Rejected::InvalidDefinition.into())
    }
}

impl Input {
    pub(crate) fn check(&self) -> Result<(), EnergyError> {
        let valid = self.sequence > 0
            && i64::try_from(self.sequence).is_ok()
            && i64::try_from(self.ts).is_ok()
            && match &self.change {
                Change::Sample { kwh } | Change::Reset { kwh } => kwh.is_finite() && *kwh >= 0.0,
                Change::Tariff(t) => {
                    valid_name(t.name.as_deref())
                        && t.price_per_kwh.is_none_or(|p| p.is_finite() && p >= 0.0)
                }
                Change::Correction {
                    cycle_start,
                    tariff,
                    kwh,
                    cost,
                } => {
                    *cycle_start <= self.ts
                        && valid_name(tariff.as_deref())
                        && kwh.is_finite()
                        && cost.is_none_or(f64::is_finite)
                }
                Change::Gap | Change::Advance => true,
            };
        if !valid {
            return Err(Rejected::InvalidInput.into());
        }
        Ok(())
    }
}

impl State {
    pub(crate) fn new(
        definition: &Definition,
        input: &Input,
        tz: &TimeZone,
    ) -> Result<Self, EnergyError> {
        Ok(Self {
            definition: definition.clone(),
            snapshot: Snapshot {
                sequence: 0,
                ts: input.ts,
                cycle_start: report::floor(input.ts, definition.cycle.step(), tz)?,
                tariff: Tariff::default(),
                source_kwh: None,
                available: false,
                gaps: 0,
                resets: 0,
                basis: definition.basis,
            },
            last: input.clone(),
            anchor: None,
            tariffs: Vec::new(),
        })
    }

    /// Mutates a private candidate only. The Store publishes it after commit.
    pub(crate) fn apply(
        &mut self,
        input: &Input,
        tz: &TimeZone,
    ) -> Result<Vec<Balance>, EnergyError> {
        if input.sequence <= self.snapshot.sequence {
            return Err(Rejected::OutOfOrder.into());
        }
        if input.sequence != self.snapshot.sequence + 1 {
            return Err(Rejected::SequenceGap.into());
        }
        if input.ts < self.snapshot.ts {
            return Err(Rejected::OutOfOrder.into());
        }
        let mut changes = Vec::new();
        match &input.change {
            Change::Sample { kwh } => {
                if self.definition.source == Source::Delta {
                    changes.push(self.balance(
                        input.ts,
                        *kwh,
                        self.snapshot.tariff.clone(),
                        false,
                        tz,
                    )?);
                } else if let Some((from, was)) = self.anchor {
                    if *kwh < was && !kept_too_high(was, *kwh) {
                        return Err(Rejected::SourceDecrease.into());
                    }
                    if input.ts == from && *kwh > was {
                        return Err(Rejected::ZeroDuration.into());
                    }
                    changes = self.spread(from, input.ts, (*kwh - was).max(0.0), tz)?;
                }
                self.snapshot.available = true;
                if self.definition.source == Source::Cumulative {
                    self.set_anchor(input.ts, *kwh);
                }
            }
            Change::Reset { kwh } => {
                if self.definition.source != Source::Cumulative {
                    return Err(Rejected::InvalidInput.into());
                }
                self.set_anchor(input.ts, *kwh);
                self.snapshot.resets =
                    self.snapshot.resets.checked_add(1).ok_or(Rejected::Limit)?;
                self.snapshot.available = true;
            }
            Change::Tariff(tariff) => {
                if *tariff != self.snapshot.tariff && self.anchor.is_some() {
                    if self.tariffs.len() >= MAX_TARIFF_CHANGES {
                        return Err(Rejected::Limit.into());
                    }
                    self.tariffs.push((input.ts, tariff.clone()));
                }
                self.snapshot.tariff = tariff.clone();
            }
            Change::Correction {
                cycle_start,
                tariff,
                kwh,
                cost,
            } => {
                if report::floor(*cycle_start, self.definition.cycle.step(), tz)? != *cycle_start {
                    return Err(Rejected::InvalidInput.into());
                }
                changes.push(Balance {
                    cycle_start: *cycle_start,
                    tariff: tariff.clone(),
                    consumed_kwh: 0.0,
                    correction_kwh: *kwh,
                    cost: *cost,
                    basis: self.definition.basis,
                    allocation_estimated: false,
                });
            }
            Change::Gap => {
                self.snapshot.available = false;
                self.snapshot.gaps = self.snapshot.gaps.checked_add(1).ok_or(Rejected::Limit)?;
            }
            Change::Advance => {}
        }
        self.snapshot.sequence = input.sequence;
        self.snapshot.ts = input.ts;
        self.snapshot.cycle_start = report::floor(input.ts, self.definition.cycle.step(), tz)?;
        self.last = input.clone();
        Ok(changes)
    }

    fn set_anchor(&mut self, ts: u64, kwh: f64) {
        self.anchor = Some((ts, kwh));
        self.snapshot.source_kwh = Some(kwh);
        self.tariffs.clear();
        self.tariffs.push((ts, self.snapshot.tariff.clone()));
    }

    fn balance(
        &self,
        ts: u64,
        kwh: f64,
        tariff: Tariff,
        estimated: bool,
        tz: &TimeZone,
    ) -> Result<Balance, EnergyError> {
        Ok(Balance {
            cycle_start: report::floor(ts, self.definition.cycle.step(), tz)?,
            tariff: tariff.name,
            consumed_kwh: kwh,
            correction_kwh: 0.0,
            cost: if kwh == 0.0 {
                Some(0.0)
            } else {
                tariff.price_per_kwh.map(|p| p * kwh)
            },
            basis: self.definition.basis,
            allocation_estimated: estimated,
        })
    }

    #[allow(clippy::cast_precision_loss)] // Calendar milliseconds, like meter::spread.
    fn spread(
        &self,
        from: u64,
        to: u64,
        kwh: f64,
        tz: &TimeZone,
    ) -> Result<Vec<Balance>, EnergyError> {
        if from == to {
            return Ok(Vec::new());
        }
        let mut cursor = from;
        let mut out = Vec::new();
        let mut allocated = 0.0;
        while cursor < to {
            if out.len() == MAX_FRAGMENTS {
                return Err(Rejected::Limit.into());
            }
            let cycle = report::floor(cursor, self.definition.cycle.step(), tz)?;
            let mut end = to.min(report::next(cycle, self.definition.cycle.step(), tz)?);
            let i = self.tariffs.partition_point(|(ts, _)| *ts <= cursor);
            let tariff = i
                .checked_sub(1)
                .and_then(|i| self.tariffs.get(i))
                .map_or_else(Tariff::default, |(_, tariff)| tariff.clone());
            if let Some((ts, _)) = self.tariffs.get(i) {
                end = end.min(*ts);
            }
            if end <= cursor {
                return Err(Rejected::InvalidInput.into());
            }
            let remaining = (kwh - allocated).max(0.0);
            let amount = if end == to {
                remaining
            } else {
                (kwh * ((end - cursor) as f64 / (to - from) as f64)).min(remaining)
            };
            allocated += amount;
            out.push(self.balance(cursor, amount, tariff, kwh != 0.0, tz)?);
            cursor = end;
        }
        Ok(out)
    }
}
