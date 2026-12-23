//! Immutable named operations, written inside the business transaction.
pub use crate::export::{ArchiveStatus, BatchLimits, ExportBatch, ExportStats, Journal};
use moli_core::privacy;
use serde::{Deserialize, Serialize};
use serde_json::Number;

use crate::{StorageError, sql::Connection};

pub const SAMPLE_KIND: i64 = 1;
pub const ENERGY_KIND: i64 = 2;
pub const MAX_IDENTIFIER_BYTES: usize = 256;

/// A sample before the export-only text bound is applied.
#[derive(Clone, Copy)]
pub struct Sample<'a> {
    pub point: &'a str,
    pub ts: u64,
    pub kind: &'a str,
    pub num: Option<f64>,
    pub txt: Option<&'a str>,
}

impl std::fmt::Debug for Sample<'_> {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("Sample")
            .field("ts", &self.ts)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Operation {
    Sample {
        seq: i64,
        point: String,
        ts: i64,
        kind: String,
        num: Option<Number>,
        txt: Option<String>,
    },
    EnergyHour {
        seq: i64,
        meter: String,
        hour: i64,
        kwh: f64,
        cost: Option<f64>,
    },
}

impl std::fmt::Debug for Operation {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("Operation")
            .field("seq", &self.seq())
            .finish_non_exhaustive()
    }
}

impl Operation {
    pub(crate) fn seq(&self) -> i64 {
        match self {
            Self::Sample { seq, .. } | Self::EnergyHour { seq, .. } => *seq,
        }
    }

    pub(crate) fn validate(&self) -> Result<(), StorageError> {
        const CIVIL_MAX: i64 = 253_402_300_799_999;
        if self.seq() <= 0 {
            return Err(StorageError::Invalid("invalid_export_sequence".into()));
        }
        match self {
            Self::Sample {
                point,
                ts,
                kind,
                num,
                txt,
                ..
            } => {
                identifier(point)?;
                let scalar = num.as_ref().and_then(Number::as_f64);
                let valid = match kind.as_str() {
                    "b" => txt.is_none() && matches!(scalar, Some(0.0 | 1.0)),
                    "i" => {
                        txt.is_none() && scalar.is_some_and(|v| v.is_finite() && v.fract() == 0.0)
                    }
                    "f" => txt.is_none() && scalar.is_some_and(f64::is_finite),
                    "t" => {
                        num.is_none()
                            && txt
                                .as_ref()
                                .is_some_and(|s| s.chars().count() <= moli_core::MAX_TEXT)
                    }
                    "e" => txt.is_none() && enum_code(scalar),
                    "z" => num.is_none() && txt.is_none(),
                    _ => false,
                };
                if !(0..=CIVIL_MAX).contains(ts) || !valid {
                    return Err(StorageError::Invalid("invalid_export_sample".into()));
                }
            }
            Self::EnergyHour {
                meter,
                hour,
                kwh,
                cost,
                ..
            } => {
                identifier(meter)?;
                if !(0..=CIVIL_MAX).contains(hour)
                    || hour % 3_600_000 != 0
                    || !kwh.is_finite()
                    || cost.is_some_and(|v| !v.is_finite())
                {
                    return Err(StorageError::Invalid("invalid_export_energy".into()));
                }
            }
        }
        Ok(())
    }
}

/// A catalogue code: one byte in the scalar column, never a measurement.
fn enum_code(num: Option<f64>) -> bool {
    num.is_some_and(|code| (0.0..=255.0).contains(&code) && code.fract() == 0.0)
}

/// A whole number is written without a decimal part: `n.0` with sixteen digits
/// can come back from JSON as a fraction, no longer an integer for any reader.
#[allow(clippy::cast_possible_truncation)] // Whole and within 64 bits: exact.
fn number(kind: &str, value: f64) -> Option<Number> {
    const PAST_INTEGERS: f64 = 9_223_372_036_854_775_808.0;
    if kind == "i" && value.fract() == 0.0 && value.abs() < PAST_INTEGERS {
        Some((value as i64).into())
    } else {
        Number::from_f64(value)
    }
}

fn identifier(name: &str) -> Result<(), StorageError> {
    if name.is_empty() || name.len() > MAX_IDENTIFIER_BYTES || name.chars().any(char::is_control) {
        return Err(StorageError::Invalid("invalid_export_identifier".into()));
    }
    Ok(())
}

pub fn next_sequence(conn: &Connection) -> Result<i64, StorageError> {
    if conn.is_autocommit()? {
        return Err(StorageError::Invalid("export_requires_transaction".into()));
    }
    let seq: i64 = conn.query_row("SELECT next_seq FROM meta WHERE id = 1", (), |row| {
        row.get(0)
    })?;
    let next = seq
        .checked_add(1)
        .filter(|_| seq > 0)
        .ok_or_else(|| StorageError::Invalid("export_sequence_exhausted".into()))?;
    if conn.execute(
        "UPDATE meta SET next_seq = ?1 WHERE id = 1 AND next_seq = ?2",
        (next, seq),
    )? != 1
    {
        return Err(StorageError::Invalid("export_sequence_changed".into()));
    }
    Ok(seq)
}

pub fn append_sample(
    conn: &Connection,
    seq: i64,
    reference: i64,
    sample: Sample<'_>,
) -> Result<(), StorageError> {
    if sample.point.is_empty()
        || sample.point.len() > MAX_IDENTIFIER_BYTES
        || sample.point.chars().any(char::is_control)
    {
        return Err(StorageError::Invalid("invalid_export_identifier".into()));
    }
    // Inspect the entire original text. A bounded prefix need not remain JSON.
    if privacy::code_point(sample.point) || sample.txt.is_some_and(privacy::private_text) {
        return Err(StorageError::Invalid("private_export_refused".into()));
    }
    if sample.num.is_some_and(|value| !value.is_finite()) {
        return Err(StorageError::Invalid("non_finite_export_refused".into()));
    }
    let valid = match sample.kind {
        "b" => sample.txt.is_none() && matches!(sample.num, Some(0.0 | 1.0)),
        "i" => sample.txt.is_none() && sample.num.is_some_and(|value| value.fract() == 0.0),
        "f" => sample.txt.is_none() && sample.num.is_some(),
        "t" => sample.num.is_none() && sample.txt.is_some(),
        "e" => sample.txt.is_none() && enum_code(sample.num),
        "z" => sample.num.is_none() && sample.txt.is_none(),
        _ => false,
    };
    if !valid {
        return Err(StorageError::Invalid("invalid_export_scalar".into()));
    }
    let truncated = sample
        .txt
        .is_some_and(|text| text.chars().nth(moli_core::MAX_TEXT).is_some());
    let operation = Operation::Sample {
        seq,
        point: sample.point.to_owned(),
        ts: i64::try_from(sample.ts)
            .map_err(|_| StorageError::Invalid("invalid_export_timestamp".into()))?,
        kind: sample.kind.to_owned(),
        num: sample.num.and_then(|value| number(sample.kind, value)),
        txt: sample
            .txt
            .map(|text| text.chars().take(moli_core::MAX_TEXT).collect()),
    };
    operation.validate()?;
    let payload = serde_json::to_string(&operation)
        .map_err(|_| StorageError::Invalid("sample_export_encoding_failed".into()))?;
    append(conn, seq, SAMPLE_KIND, reference, &payload, truncated)
}

pub fn append_energy_hour(
    conn: &Connection,
    seq: i64,
    reference: i64,
    meter: &str,
    hour: u64,
    kwh: f64,
    cost: Option<f64>,
) -> Result<(), StorageError> {
    let operation = Operation::EnergyHour {
        seq,
        meter: meter.to_owned(),
        hour: i64::try_from(hour)
            .map_err(|_| StorageError::Invalid("invalid_export_timestamp".into()))?,
        kwh,
        cost,
    };
    operation.validate()?;
    let payload = serde_json::to_string(&operation)
        .map_err(|_| StorageError::Invalid("energy_export_encoding_failed".into()))?;
    append(conn, seq, ENERGY_KIND, reference, &payload, false)
}

fn append(
    conn: &Connection,
    seq: i64,
    kind: i64,
    reference: i64,
    payload: &str,
    truncated: bool,
) -> Result<(), StorageError> {
    if conn.is_autocommit()? {
        return Err(StorageError::Invalid("export_requires_transaction".into()));
    }
    crate::export::reserve(conn, payload.len().saturating_add(1))?;
    conn.execute(
        "INSERT INTO export_journal(seq,payload,published_at,truncated,queued_at) VALUES (?1,?2,NULL,?3,?4)",
        (seq, payload, i64::from(u8::from(truncated)),i64::try_from(moli_core::now_ms()).map_err(|_|StorageError::Invalid("export_time_overflow".into()))?),
    )?;
    conn.execute(
        "INSERT INTO outbox(seq,kind,ref) VALUES (?1,?2,?3)",
        (seq, kind, reference),
    )?;
    Ok(())
}
