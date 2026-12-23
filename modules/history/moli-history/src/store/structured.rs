//! The only statements reachable from a structured query are the constants below.
use super::{Backend, HistoryError, SqlResult, Store, lock, sqlite};
use crate::query::{Query, Selector, collect::Collector};
use moli_core::{Value, privacy};
use std::time::{Duration, Instant};

const SELECT: &str = "ts,kind,num,CASE WHEN octet_length(txt)>65536 THEN NULL ELSE txt END,COALESCE(octet_length(txt)>65536,0)";
const WORK_ROWS: usize = 100_000;
const CATALOG_ROWS: usize = 4096;
const BUDGET: Duration = Duration::from_secs(2);
type Visitor<'a> = dyn FnMut(u64, Value) -> Result<bool, HistoryError> + 'a;
trait Source {
    fn points(&self, selector: &Selector) -> Result<Vec<(i64, Option<String>)>, HistoryError>;
    fn scan(
        &self,
        id: i64,
        query: &Query,
        limit: usize,
        visit: &mut Visitor<'_>,
    ) -> Result<(), HistoryError>;
}
fn point_sql(selector: &Selector) -> (&'static str, &str) {
    match selector {
        Selector::Point(point) => (
            "SELECT id,CASE WHEN octet_length(point)<=256 THEN point END FROM points WHERE point=?1",
            point,
        ),
        Selector::Pattern(_) => (
            "SELECT id,CASE WHEN octet_length(point)<=256 THEN point END FROM points WHERE ?1='' ORDER BY id LIMIT 4097",
            "",
        ),
    }
}
impl Source for rusqlite::Connection {
    fn points(&self, selector: &Selector) -> Result<Vec<(i64, Option<String>)>, HistoryError> {
        let (sql, argument) = point_sql(selector);
        Ok(self
            .prepare(sql)?
            .query_map([argument], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?)
    }
    fn scan(
        &self,
        id: i64,
        query: &Query,
        limit: usize,
        visit: &mut Visitor<'_>,
    ) -> Result<(), HistoryError> {
        let mut statement=self.prepare(&format!("SELECT {SELECT} FROM samples WHERE point_id=?1 AND ts BETWEEN ?2 AND ?3 ORDER BY ts LIMIT ?4"))?;
        let mut rows = statement.query(rusqlite::params![
            id,
            sqlite::ts(query.from),
            sqlite::ts(query.to),
            i64::try_from(limit).unwrap()
        ])?;
        while let Some(row) = rows.next()? {
            if row.get::<_, bool>(4)? {
                return Err(HistoryError::QueryLimit);
            }
            let value = sqlite::decode(&row.get::<_, String>(1)?, row.get(2)?, row.get(3)?);
            if !visit(sqlite::ms(row.get(0)?), value)? {
                break;
            }
        }
        Ok(())
    }
}
impl Source for moli_storage::sql::Connection {
    fn points(&self, selector: &Selector) -> Result<Vec<(i64, Option<String>)>, HistoryError> {
        let (sql, argument) = point_sql(selector);
        Ok(self.query_many(sql, (argument,), |row| Ok((row.get(0)?, row.get(1)?)))?)
    }
    fn scan(
        &self,
        id: i64,
        query: &Query,
        limit: usize,
        visit: &mut Visitor<'_>,
    ) -> Result<(), HistoryError> {
        let mut callback_error = None;
        let result = self.query_while(
            &format!(
                "SELECT {SELECT} FROM samples WHERE id BETWEEN ?1 AND ?2 ORDER BY id LIMIT ?3"
            ),
            (
                moli_storage::sample_id(
                    u32::try_from(id).map_err(|_| HistoryError::QueryInvalid)?,
                    query.from,
                )?,
                moli_storage::sample_id(
                    u32::try_from(id).map_err(|_| HistoryError::QueryInvalid)?,
                    query.to,
                )?,
                i64::try_from(limit).unwrap(),
            ),
            |row| {
                if row.get::<_, bool>(4)? {
                    callback_error = Some(HistoryError::QueryLimit);
                    return Ok(false);
                }
                let value = sqlite::decode(&row.get::<_, String>(1)?, row.get(2)?, row.get(3)?);
                match visit(sqlite::ms(row.get(0)?), value) {
                    Ok(keep) => Ok(keep),
                    Err(error) => {
                        callback_error = Some(error);
                        Ok(false)
                    }
                }
            },
        );
        result?;
        if let Some(error) = callback_error {
            return Err(error);
        }
        Ok(())
    }
}
fn run(source: &impl Source, query: &Query) -> Result<SqlResult, HistoryError> {
    let started = Instant::now();
    let points = source.points(&query.selector)?;
    if points.len() > CATALOG_ROWS {
        return Err(HistoryError::QueryLimit);
    }
    let points = points
        .into_iter()
        .map(|(id, point)| {
            point
                .map(|point| (id, point))
                .ok_or(HistoryError::QueryLimit)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let points = points
        .into_iter()
        .filter(|(_, point)| match &query.selector {
            Selector::Point(wanted) => point == wanted,
            Selector::Pattern(pattern) => crate::glob(pattern, point),
        })
        .collect::<Vec<_>>();
    if points.len() > 128 || points.iter().any(|(_, point)| point.len() > 256) {
        return Err(HistoryError::QueryLimit);
    }
    let mut collector = Collector::new(query);
    let mut scanned = 0;
    let mut keep = true;
    for (id, point) in points {
        if privacy::code_point(&point) {
            continue;
        }
        source.scan(id, query, WORK_ROWS - scanned + 1, &mut |at, value| {
            scanned += 1;
            if scanned > WORK_ROWS {
                return Err(HistoryError::QueryLimit);
            }
            if started.elapsed() > BUDGET {
                return Err(HistoryError::TooSlow);
            }
            // Admission and startup repair remain authoritative; no private legacy value escapes.
            if privacy::private_value(&value) {
                return Ok(true);
            }
            keep = collector.push(&point, at, &value)?;
            Ok(keep)
        })?;
        if !keep {
            break;
        }
    }
    if started.elapsed() > BUDGET {
        return Err(HistoryError::TooSlow);
    }
    collector.finish()
}
impl Store {
    pub fn query(&self, request: &Query) -> Result<SqlResult, HistoryError> {
        request.validate()?;
        // An agent may spend the whole budget: the curves share one reader and
        // must not wait behind it.
        let _one = lock(&self.queries);
        match &self.backend {
            Backend::Sqlite(store) => {
                let reader = store.separate_reader()?;
                let snapshot = reader.unchecked_transaction()?;
                let result = run(&*snapshot, request);
                snapshot.commit()?;
                result
            }
            Backend::Turso(store) => {
                let mut reader = store.separate_reader()?;
                let snapshot = reader.read_transaction()?;
                let result = run(&*snapshot, request);
                snapshot.commit()?;
                result
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::Operation;
    use std::sync::{Arc, mpsc};

    /// Runs `during` while a curve is being read.
    fn reading_a_curve<T>(store: &Store, during: impl FnOnce() -> T) -> T {
        match &store.backend {
            Backend::Sqlite(store) => {
                let _held = lock(&store.reader);
                during()
            }
            Backend::Turso(store) => {
                let _held = lock(&store.reader);
                during()
            }
        }
    }

    #[test]
    fn a_structured_query_and_the_curves_never_wait_for_each_other() {
        let dir = tempfile::tempdir().unwrap();
        let recent = dir.path().join("moli.db");
        let hot =
            moli_storage::HotStore::open(&recent, "UTC", moli_storage::Limits::default()).unwrap();
        for store in [
            Store::open(&dir.path().join("history.db")).unwrap(),
            Store::open_hot(hot).unwrap(),
        ] {
            store
                .insert(
                    &[("fixture:sensor/state".into(), Value::Bool(true), 1000)],
                    false,
                )
                .unwrap();
            let store = Arc::new(store);
            let (sent, answer) = mpsc::channel();
            let querying = Arc::clone(&store);
            let rows = reading_a_curve(&store, || {
                std::thread::spawn(move || {
                    let request = Query {
                        selector: Selector::Point("fixture:sensor/state".into()),
                        from: 0,
                        to: 2000,
                        operation: Operation::Counts,
                        max_rows: 10,
                    };
                    let _ = sent.send(querying.query(&request).unwrap().rows);
                });
                answer.recv_timeout(Duration::from_secs(10))
            });
            assert_eq!(rows.expect("the query waited for the curve").len(), 1);
        }
    }
}
