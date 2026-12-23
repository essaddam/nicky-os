//! Energy persistence, with the legacy SQLite contract and a shared recent writer.
mod hot;
mod sqlite;
mod totals;
use crate::meter::Reading;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, PoisonError};

use sqlite::{ms, unms};

mod periodic;
mod periodic_source;

#[cfg(test)]
mod periodic_tests;

#[derive(Debug, thiserror::Error)]
pub enum EnergyError {
    #[error(transparent)]
    Periodic(#[from] crate::periodic::Rejected),
    #[error("energy database: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error(transparent)]
    Recent(#[from] moli_storage::StorageError),
    #[error("{0}")]
    Invalid(String),
    #[error("internal: {0}")]
    Internal(String),
}

/// One slice of consumption: a meter, an hour (ms, UTC), kWh and cost.
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct HourRow {
    pub meter: String,
    pub hour: u64,
    pub kwh: f64,
    pub cost: Option<f64>,
}

#[derive(Debug)]
pub struct Store {
    backend: Backend,
    writes: Writes,
    source_errors: Mutex<HashMap<String, String>>,
}
#[derive(Debug)]
enum Backend {
    Sqlite(sqlite::Store),
    Turso(hot::Store),
}
#[derive(Debug, Default)]
struct Writes {
    ok: AtomicU64,
    failed: AtomicU64,
    last_error: Mutex<Option<(u64, String)>>,
}

impl Store {
    /// Every periodic entry point goes through here: refused on the recent
    /// writer, never skipped.
    fn sqlite(&self) -> Result<&sqlite::Store, EnergyError> {
        match &self.backend {
            Backend::Sqlite(store) => Ok(store),
            Backend::Turso(_) => Err(crate::periodic::Rejected::UnsupportedStorage.into()),
        }
    }
    #[cfg(test)]
    fn conn(&self) -> std::sync::MutexGuard<'_, rusqlite::Connection> {
        self.sqlite().unwrap().conn()
    }
    pub fn is_hot(&self) -> bool {
        matches!(self.backend, Backend::Turso(_))
    }
    pub fn open(path: &Path) -> Result<Self, EnergyError> {
        Ok(Self {
            backend: Backend::Sqlite(sqlite::Store::open(path)?),
            writes: Writes::default(),
            source_errors: Mutex::new(HashMap::new()),
        })
    }
    pub fn open_hot(hot: Arc<moli_storage::HotStore>, timezone: &str) -> Result<Self, EnergyError> {
        Ok(Self {
            backend: Backend::Turso(hot::Store::open(hot, timezone)?),
            writes: Writes::default(),
            source_errors: Mutex::new(HashMap::new()),
        })
    }
    #[cfg(test)]
    pub fn memory() -> Self {
        Self {
            backend: Backend::Sqlite(sqlite::Store::memory()),
            writes: Writes::default(),
            source_errors: Mutex::new(HashMap::new()),
        }
    }
    pub fn record(
        &self,
        meter: &str,
        last: Reading,
        slices: &[HourRow],
    ) -> Result<(), EnergyError> {
        let result = match &self.backend {
            Backend::Sqlite(s) => s.write(meter, last, slices),
            Backend::Turso(s) => s.record(meter, last, slices),
        };
        match &result {
            Ok(()) => {
                self.writes.ok.fetch_add(1, Relaxed);
            }
            Err(e) => {
                self.writes.failed.fetch_add(1, Relaxed);
                *self
                    .writes
                    .last_error
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) =
                    Some((moli_core::now_ms(), e.to_string()));
            }
        }
        result
    }
    pub fn writes(&self) -> (u64, u64, Option<(u64, String)>) {
        (
            self.writes.ok.load(Relaxed),
            self.writes.failed.load(Relaxed),
            self.writes
                .last_error
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
        )
    }
    pub fn last_readings(&self) -> Result<HashMap<String, Reading>, EnergyError> {
        match &self.backend {
            Backend::Sqlite(s) => s.last_readings(),
            Backend::Turso(s) => s.last_readings(),
        }
    }
    pub fn rows_since(&self, from: u64) -> Result<u64, EnergyError> {
        match &self.backend {
            Backend::Sqlite(s) => s.rows_since(from),
            Backend::Turso(s) => s.rows_since(from),
        }
    }
    pub fn import(&self, rows: &[HourRow]) -> Result<(usize, usize, usize), EnergyError> {
        match &self.backend {
            Backend::Sqlite(s) => s.import(rows),
            Backend::Turso(s) => s.import(rows),
        }
    }
    pub fn hours(&self, from: u64, to: u64) -> Result<Vec<HourRow>, EnergyError> {
        match &self.backend {
            Backend::Sqlite(s) => s.hours(from, to),
            Backend::Turso(s) => s.hours(from, to),
        }
    }
    pub fn rows_for(
        &self,
        from: u64,
        to: u64,
        step: crate::report::Step,
    ) -> Result<Vec<HourRow>, EnergyError> {
        match &self.backend {
            Backend::Sqlite(store) => store.hours(from, to),
            Backend::Turso(store) => store.rows_for(from, to, step),
        }
    }
    pub fn first_hour(&self) -> Result<Option<u64>, EnergyError> {
        match &self.backend {
            Backend::Sqlite(s) => s.first_hour(),
            Backend::Turso(s) => s.first_hour(),
        }
    }
}
#[cfg(test)]
#[path = "hot_storage_tests.rs"]
mod hot_storage_tests;
