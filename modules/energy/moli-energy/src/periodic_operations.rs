//! Explicit application inputs for configured periodic counters.
//! Authentication belongs to the calling surface; this is not a driver bus.
use serde::{Deserialize, Serialize};

use crate::periodic::{Basis, Snapshot, Source};
use crate::{EnergyError, periodic::Rejected};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceDescriptor {
    pub instance: String,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub unit: String,
    pub factor: f64,
    pub basis: Basis,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResetCandidate {
    pub descriptor: SourceDescriptor,
    pub ts: u64,
    pub kwh: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Compartment {
    Unpriced,
    Configured,
}
impl Compartment {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Unpriced => "",
            Self::Configured => "configured",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum OperationRequest {
    DeltaSample {
        producer: String,
        delivery_sequence: u64,
        ts: u64,
        kwh: f64,
    },
    DeltaGap {
        producer: String,
        delivery_sequence: u64,
        ts: u64,
    },
    Reset {
        request_id: String,
        expected_revision: u64,
        candidate: ResetCandidate,
        #[serde(default)]
        accept_replacement: bool,
    },
    Correction {
        request_id: String,
        expected_revision: u64,
        cycle_start: u64,
        bucket: Compartment,
        delta_kwh: f64,
        delta_cost: Option<f64>,
        currency: Option<String>,
    },
}

pub(crate) fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
fn date(n: u64) -> bool {
    i64::try_from(n).is_ok()
}
impl OperationRequest {
    pub(crate) fn delivery(&self) -> Option<(&str, u64, u64, Option<f64>)> {
        match self {
            Self::DeltaSample {
                producer,
                delivery_sequence,
                ts,
                kwh,
            } => Some((producer, *delivery_sequence, *ts, Some(*kwh))),
            Self::DeltaGap {
                producer,
                delivery_sequence,
                ts,
            } => Some((producer, *delivery_sequence, *ts, None)),
            Self::Reset { .. } | Self::Correction { .. } => None,
        }
    }
    pub(crate) fn control(&self) -> Option<(&str, u64)> {
        match self {
            Self::Reset {
                request_id,
                expected_revision,
                ..
            }
            | Self::Correction {
                request_id,
                expected_revision,
                ..
            } => Some((request_id, *expected_revision)),
            Self::DeltaSample { .. } | Self::DeltaGap { .. } => None,
        }
    }
    /// Shape only: clocks and current reset candidates are checked AFTER retry recovery.
    pub(crate) fn check(&self) -> Result<(), EnergyError> {
        if serde_json::to_vec(self)
            .map_err(|e| EnergyError::Internal(e.to_string()))?
            .len()
            > 8192
        {
            return Err(Rejected::Limit.into());
        }
        let valid = if let Some((producer, sequence, ts, value)) = self.delivery() {
            identifier(producer)
                && sequence > 0
                && date(sequence)
                && date(ts)
                && value.is_none_or(|v| v.is_finite() && v >= 0.0)
        } else if let Some((id, revision)) = self.control() {
            identifier(id)
                && date(revision)
                && match self {
                    Self::Reset { candidate, .. } => {
                        date(candidate.ts)
                            && candidate.kwh.is_finite()
                            && candidate.kwh >= 0.0
                            && candidate.descriptor.basis == Basis::Measured
                            && candidate.descriptor.factor.is_finite()
                            && candidate.descriptor.factor > 0.0
                    }
                    Self::Correction {
                        cycle_start,
                        delta_kwh,
                        delta_cost,
                        currency,
                        ..
                    } => {
                        date(*cycle_start)
                            && delta_kwh.is_finite()
                            && delta_cost.is_none_or(f64::is_finite)
                            && currency.as_ref().is_none_or(|c| {
                                !c.is_empty() && c.len() <= 64 && !c.chars().any(char::is_control)
                            })
                    }
                    Self::DeltaSample { .. } | Self::DeltaGap { .. } => false,
                }
        } else {
            false
        };
        if valid {
            Ok(())
        } else {
            Err(Rejected::InvalidInput.into())
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperationReceipt {
    pub duplicate: bool,
    pub state: Snapshot,
    pub control_revision: u64,
    pub delivery_sequence: Option<u64>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperationRecord {
    pub request: OperationRequest,
    pub receipt: OperationReceipt,
}

/// Two independent last-receipt lanes; never an unbounded operation journal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Operations {
    pub version: u8,
    pub revision: u64,
    pub delivery: Option<OperationRecord>,
    pub control: Option<OperationRecord>,
    pub gap_since: Option<u64>,
}
impl Default for Operations {
    fn default() -> Self {
        Self {
            version: 1,
            revision: 0,
            delivery: None,
            control: None,
            gap_since: None,
        }
    }
}
impl Operations {
    pub fn valid(&self) -> bool {
        self.version == 1
            && date(self.revision)
            && self.gap_since.is_none_or(date)
            && self.control.is_some() == (self.revision > 0)
            && self.control.as_ref().is_none_or(|r| {
                valid_record(r)
                    && r.request
                        .control()
                        .is_some_and(|(_, revision)| revision.checked_add(1) == Some(self.revision))
                    && r.receipt.control_revision == self.revision
                    && !r.receipt.duplicate
            })
            && self.delivery.as_ref().is_none_or(|r| {
                valid_record(r)
                    && r.request.delivery().is_some_and(|(_, sequence, _, _)| {
                        r.receipt.delivery_sequence == Some(sequence)
                    })
                    && r.receipt.control_revision <= self.revision
                    && !r.receipt.duplicate
            })
    }
}
fn valid_record(record: &OperationRecord) -> bool {
    let s = &record.receipt.state;
    record.request.check().is_ok()
        && s.sequence > 0
        && date(s.sequence)
        && date(s.ts)
        && date(s.cycle_start)
        && s.cycle_start <= s.ts
        && s.basis == Basis::Measured
        && s.source_kwh.is_none_or(|v| v.is_finite() && v >= 0.0)
        && match s.tariff.name.as_deref() {
            None => s.tariff.price_per_kwh.is_none(),
            Some("configured") => s
                .tariff
                .price_per_kwh
                .is_some_and(|v| v.is_finite() && v >= 0.0),
            Some(_) => false,
        }
}

#[derive(Clone, Debug, Serialize)]
pub struct ControlBalance {
    pub cycle_start: u64,
    pub bucket: Compartment,
    pub consumed_kwh: f64,
    pub correction_kwh: f64,
    pub kwh: f64,
    pub cost: Option<f64>,
    pub adjusted: bool,
    pub partial: bool,
}
#[derive(Clone, Debug, Serialize)]
pub struct ControlView {
    pub id: String,
    pub source: Source,
    pub activated_at: u64,
    pub halted: bool,
    pub control_revision: u64,
    pub delivery_sequence: Option<u64>,
    pub next_delivery_sequence: Option<u64>,
    pub last_delivery: Option<OperationRecord>,
    pub last_control: Option<OperationRecord>,
    pub state: Option<Snapshot>,
    pub currency: Option<String>,
    pub reset_candidate: Option<ResetCandidate>,
    pub balances: Option<Vec<ControlBalance>>,
}
