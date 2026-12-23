//! History storage selection; the public history and retention contracts are shared.
mod hot;
mod sqlite;
mod structured;

use moli_core::{PointId, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

pub use sqlite::{Bucket, Cut, Doomed, Floors, HistoryError, Series, SqlResult, Validation};
pub(crate) use sqlite::{Consents, Guard, Observations, Observed, lock};

/// A point's current description, independent of its recorded value.
pub(crate) struct PointMetadata {
    pub(crate) family: crate::policy::Family,
    pub(crate) unit: Option<String>,
}

#[derive(Debug)]
pub struct Store {
    backend: Backend,
    /// Structured queries run one at a time, away from the curves' reader.
    queries: Mutex<()>,
}

#[derive(Debug)]
enum Backend {
    Sqlite(Box<sqlite::Store>),
    Turso(hot::Store),
}

impl Store {
    pub(crate) fn is_hot(&self) -> bool {
        matches!(&self.backend, Backend::Turso(_))
    }

    pub fn open(path: &Path) -> Result<Self, HistoryError> {
        Ok(Self {
            backend: Backend::Sqlite(Box::new(sqlite::Store::open(path)?)),
            queries: Mutex::default(),
        })
    }

    pub fn open_hot(store: Arc<moli_storage::HotStore>) -> Result<Self, HistoryError> {
        Ok(Self {
            backend: Backend::Turso(hot::Store::open(store)?),
            queries: Mutex::default(),
        })
    }

    pub fn insert(
        &self,
        rows: &[(PointId, Value, u64)],
        restate: bool,
    ) -> Result<(), HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.insert(rows, restate),
            Backend::Turso(store) => store.insert(rows, restate),
        }
    }

    pub fn record(
        &self,
        rows: &[(PointId, Value, u64)],
        restate: bool,
        floors: Option<&dyn Fn(&str) -> Floors>,
    ) -> Result<(), HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.record(rows, restate, floors),
            Backend::Turso(store) => store.record(rows, restate, floors),
        }
    }

    pub(crate) fn record_described(
        &self,
        rows: &[(PointId, Value, u64)],
        restate: bool,
        floors: Option<&dyn Fn(&str) -> Floors>,
        metadata: &dyn Fn(&str) -> Option<PointMetadata>,
    ) -> Result<(), HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.record(rows, restate, floors),
            Backend::Turso(store) => store.record_described(rows, restate, floors, metadata),
        }
    }

    pub fn points(&self) -> Result<Vec<(i64, String)>, HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.points(),
            Backend::Turso(store) => store.points(),
        }
    }

    pub fn anchor(&self, id: i64, cutoff: u64) -> Result<Option<u64>, HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.anchor(id, cutoff),
            Backend::Turso(store) => store.anchor(id, cutoff),
        }
    }

    pub fn doomed(&self, id: i64, cutoff: u64) -> Result<Option<Doomed>, HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.doomed(id, cutoff),
            Backend::Turso(store) => store.doomed(id, cutoff),
        }
    }

    pub fn prune(
        &self,
        cuts: &[Cut],
        lot: usize,
        between: impl FnMut(),
    ) -> Result<usize, HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.prune(cuts, lot, between),
            Backend::Turso(store) => store.prune(cuts, lot, between),
        }
    }

    pub fn floors(&self) -> Result<Option<HashMap<i64, u32>>, HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.floors(),
            Backend::Turso(store) => store.floors(),
        }
    }

    pub fn set_up_floors(&self, days: u32, at: u64) -> Result<(), HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.set_up_floors(days, at),
            Backend::Turso(store) => store.set_up_floors(days, at),
        }
    }

    pub fn raise_floors(&self, floors: &[(i64, u32)]) -> Result<(), HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.raise_floors(floors),
            Backend::Turso(store) => store.raise_floors(floors),
        }
    }

    #[cfg(test)]
    pub(crate) fn raise_named_floors(
        &self,
        points: &[(String, Observed)],
        days: &dyn Fn(&str) -> u32,
    ) -> Result<(), HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.raise_named_floors(points, days),
            Backend::Turso(store) => store.raise_named_floors(points, days),
        }
    }

    pub(crate) fn raise_described_floors(
        &self,
        points: &[(String, Observed)],
        days: &dyn Fn(&str) -> u32,
        metadata: &dyn Fn(&str) -> Option<PointMetadata>,
    ) -> Result<(), HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.raise_named_floors(points, days),
            Backend::Turso(store) => {
                for chunk in points.chunks(crate::HOT_BATCH_MAX) {
                    store.raise_described_floors(chunk, days, metadata)?;
                }
                Ok(())
            }
        }
    }

    pub(crate) fn observations(&self) -> Observations {
        match &self.backend {
            Backend::Sqlite(store) => store.observations(),
            Backend::Turso(store) => store.observations(),
        }
    }

    pub(crate) fn open_run(&self) -> Result<(), HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.open_run(),
            Backend::Turso(store) => store.open_run(),
        }
    }

    pub(crate) fn close_run(&self) -> Result<(), HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.close_run(),
            Backend::Turso(store) => store.close_run(),
        }
    }

    pub(crate) fn guard(&self) -> Result<Guard, HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.guard(),
            Backend::Turso(store) => store.guard(),
        }
    }

    pub(crate) fn consents(&self) -> Result<Consents, HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.consents(),
            Backend::Turso(store) => store.consents(),
        }
    }

    pub fn suspend(&self, at: u64, points: usize) -> Result<(), HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.suspend(at, points),
            Backend::Turso(store) => store.suspend(at, points),
        }
    }

    pub fn suspended(&self) -> Result<bool, HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.suspended(),
            Backend::Turso(store) => store.suspended(),
        }
    }

    pub(crate) fn validate_floors(
        &self,
        floors: &[(i64, u32, u32)],
        at: u64,
        who: Option<&str>,
        rows: u64,
        guard: Guard,
    ) -> Result<Option<Consents>, HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.validate_floors(floors, at, who, rows, guard),
            Backend::Turso(store) => store.validate_floors(floors, at, who, rows, guard),
        }
    }

    pub fn last_validation(&self) -> Result<Option<Validation>, HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.last_validation(),
            Backend::Turso(store) => store.last_validation(),
        }
    }

    pub fn series(
        &self,
        point: &str,
        from: u64,
        to: u64,
        max_points: usize,
    ) -> Result<Series, HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.series(point, from, to, max_points),
            Backend::Turso(store) => store.series(point, from, to, max_points),
        }
    }

    pub fn volume(
        &self,
        since_ms: u64,
        top: usize,
    ) -> Result<(u64, Vec<(String, u64)>), HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.volume(since_ms, top),
            Backend::Turso(store) => store.volume(since_ms, top),
        }
    }

    pub fn query_sql(&self, sql: &str, max_rows: usize) -> Result<SqlResult, HistoryError> {
        match &self.backend {
            Backend::Sqlite(store) => store.query_sql(sql, max_rows),
            Backend::Turso(_) => hot::Store::query_sql(sql, max_rows),
        }
    }
}
