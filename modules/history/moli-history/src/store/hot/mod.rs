//! Recent history on the shared rowid database.
mod queries;
mod retention;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

use moli_core::{PointId, Value, privacy};
use moli_storage::{HotStore, journal, sample_id, sql::Connection};

use super::{Floors, HistoryError, Observations, PointMetadata, lock, sqlite};

const TS_MAX: u64 = (1_u64 << 44) - 1;
const SAME_MS: u64 = 16;

#[derive(Debug)]
pub(crate) struct Store {
    hot: Arc<HotStore>,
    pub(super) reader: Mutex<Connection>,
    ids: Mutex<HashMap<String, i64>>,
    suspension_failed: AtomicBool,
    observations: Observations,
    /// Points whose unrecordable value was already logged.
    refused: Mutex<HashSet<String>>,
}

/// Why neither this file nor its export can ever hold a value.
fn unrecordable(point: &str, value: &Value) -> Option<&'static str> {
    if point.is_empty()
        || point.len() > journal::MAX_IDENTIFIER_BYTES
        || point.chars().any(char::is_control)
    {
        return Some("point name");
    }
    match value {
        Value::Float(number) if !number.is_finite() => Some("not a finite number"),
        Value::Text(text) if text.len() > privacy::MAX_JSON_TEXT_BYTES => Some("text too long"),
        _ => None,
    }
}

impl Store {
    pub(crate) fn open(hot: Arc<HotStore>) -> Result<Self, HistoryError> {
        Ok(Self {
            reader: Mutex::new(hot.reader()?),
            hot,
            ids: Mutex::default(),
            suspension_failed: AtomicBool::new(false),
            observations: Arc::default(),
            refused: Mutex::default(),
        })
    }

    /// A read-only connection of its own, for a query the curves must not wait for.
    pub(super) fn separate_reader(&self) -> Result<Connection, HistoryError> {
        Ok(self.hot.reader()?)
    }

    pub(crate) fn insert(
        &self,
        rows: &[(PointId, Value, u64)],
        restate: bool,
    ) -> Result<(), HistoryError> {
        self.record(rows, restate, None)
    }

    pub(crate) fn record(
        &self,
        rows: &[(PointId, Value, u64)],
        restate: bool,
        floors: Option<&dyn Fn(&str) -> Floors>,
    ) -> Result<(), HistoryError> {
        self.record_described(rows, restate, floors, &|_| None)
    }

    pub(crate) fn record_described(
        &self,
        rows: &[(PointId, Value, u64)],
        restate: bool,
        floors: Option<&dyn Fn(&str) -> Floors>,
        metadata: &dyn Fn(&str) -> Option<PointMetadata>,
    ) -> Result<(), HistoryError> {
        self.protect_write(|conn| self.record_in(conn, rows, restate, floors, metadata))
    }

    fn record_in(
        &self,
        conn: &mut Connection,
        rows: &[(PointId, Value, u64)],
        restate: bool,
        floors: Option<&dyn Fn(&str) -> Floors>,
        metadata: &dyn Fn(&str) -> Option<PointMetadata>,
    ) -> Result<(), HistoryError> {
        let tx = conn.transaction()?;
        let known = lock(&self.ids);
        let mut fresh = HashMap::new();
        let mut floored = HashSet::new();
        for (point, value, at) in rows {
            // Before catalog, business data, sequence, outbox and journal.
            if privacy::code_point(point.as_str()) || privacy::private_value(value) {
                continue;
            }
            if let Some(why) = unrecordable(point.as_str(), value) {
                // Skipped alone: an error would lose the whole batch with it.
                if lock(&self.refused).insert(point.as_str().to_owned()) {
                    tracing::warn!(
                        point = point.as_str(),
                        why,
                        "value not recorded in the history"
                    );
                }
                continue;
            }
            let mut created = false;
            let id = if let Some(id) = known
                .get(point.as_str())
                .or_else(|| fresh.get(point.as_str()))
            {
                *id
            } else {
                let existing = optional(tx.query_row(
                    "SELECT id FROM catalog WHERE point = ?1",
                    (point.as_str(),),
                    |row| row.get::<_, i64>(0),
                ))?;
                let id = if let Some(id) = existing {
                    id
                } else {
                    created = true;
                    tx.query_row(
                        "INSERT INTO catalog(id,point,family) VALUES ((SELECT COALESCE(MAX(id),0)+1 FROM catalog),?1,'unknown') RETURNING id",
                        (point.as_str(),),
                        |row| row.get(0),
                    )?
                };
                fresh.insert(point.as_str().to_owned(), id);
                id
            };
            // An unknown device leaves any previously known description intact.
            if let Some(metadata) = metadata(point.as_str()) {
                tx.execute(
                    "UPDATE catalog SET family=?2,unit=?3 WHERE id=?1",
                    (id, metadata.family.name(), metadata.unit.as_deref()),
                )?;
            }
            if let Some(floors) = floors
                && floored.insert(id)
            {
                let keep = floors(point.as_str());
                let days = if created { keep.first } else { keep.certain };
                tx.execute(
                    "INSERT INTO retention(point_id,days) VALUES (?1,?2) ON CONFLICT(point_id) DO UPDATE SET days=excluded.days WHERE excluded.days>retention.days",
                    (id, days),
                )?;
            }
            let (kind, num, txt) = sqlite::encode(value);
            for shift in 0..SAME_MS {
                let instant = at
                    .checked_add(shift)
                    .ok_or_else(|| HistoryError::Internal("sample_timestamp_overflow".into()))?;
                let key = key(id, instant)?;
                let inserted = tx.execute(
                    "INSERT INTO samples(id,point_id,ts,seq,kind,num,txt) VALUES (?1,?2,?3,(SELECT next_seq FROM meta WHERE id=1),?4,?5,?6) ON CONFLICT(id) DO NOTHING",
                    (key, id, sqlite::ts(instant), kind, num, txt),
                )?;
                if inserted == 1 {
                    let seq = journal::next_sequence(&tx)?;
                    journal::append_sample(
                        &tx,
                        seq,
                        key,
                        journal::Sample {
                            point: point.as_str(),
                            ts: instant,
                            kind,
                            num,
                            txt,
                        },
                    )?;
                    break;
                }
                if restate {
                    break;
                }
            }
        }
        tx.commit()?;
        self.hot.notify_export();
        drop(known);
        lock(&self.ids).extend(fresh);
        Ok(())
    }

    fn protect_write<T>(
        &self,
        write: impl FnOnce(&mut Connection) -> Result<T, HistoryError>,
    ) -> Result<T, HistoryError> {
        let writer = self.hot.writer();
        let mut conn = lock(&writer);
        let result = write(&mut conn);
        if result.is_err() {
            self.suspension_failed.store(true, SeqCst);
            match retention::mark_suspended(&mut conn, moli_core::now_ms(), 0) {
                Ok(()) => self.suspension_failed.store(false, SeqCst),
                Err(error) => tracing::error!(%error, "history suspension not written"),
            }
        }
        result
    }
}

fn key(id: i64, at: u64) -> Result<i64, HistoryError> {
    let point =
        u32::try_from(id).map_err(|_| HistoryError::Internal("invalid_recent_point_id".into()))?;
    Ok(sample_id(point, at)?)
}

fn optional<T>(result: Result<T, moli_storage::StorageError>) -> Result<Option<T>, HistoryError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(moli_storage::StorageError::NoRows) => Ok(None),
        Err(error) => Err(error.into()),
    }
}
