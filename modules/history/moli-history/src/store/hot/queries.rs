use moli_core::Value;
use moli_storage::sql::Row;

use super::{Store, TS_MAX, key, optional};
use crate::store::{Bucket, Doomed, HistoryError, Series, SqlResult, lock, sqlite};

mod real_sum;

fn value(row: &Row) -> Result<(u64, Value), moli_storage::StorageError> {
    Ok((
        sqlite::ms(row.get(0)?),
        sqlite::decode(&row.get::<_, String>(1)?, row.get(2)?, row.get(3)?),
    ))
}

impl Store {
    pub(crate) fn points(&self) -> Result<Vec<(i64, String)>, HistoryError> {
        Ok(lock(&self.reader).query_many(
            "SELECT id,point FROM catalog ORDER BY id",
            (),
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    }

    pub(crate) fn anchor(&self, id: i64, cutoff: u64) -> Result<Option<u64>, HistoryError> {
        if cutoff == 0 {
            return Ok(None);
        }
        Ok(optional(lock(&self.reader).query_row(
            "SELECT ts FROM samples WHERE id BETWEEN ?1 AND ?2 ORDER BY id DESC LIMIT 1",
            (key(id, 0)?, key(id, (cutoff - 1).min(TS_MAX))?),
            |row| row.get::<_, i64>(0),
        ))?
        .map(sqlite::ms))
    }

    pub(crate) fn doomed(&self, id: i64, cutoff: u64) -> Result<Option<Doomed>, HistoryError> {
        let Some(anchor) = self.anchor(id, cutoff)? else {
            return Ok(None);
        };
        let (rows, oldest): (i64, Option<i64>) = if anchor == 0 {
            (0, None)
        } else {
            lock(&self.reader).query_row(
                "SELECT COUNT(*),MIN(ts) FROM samples WHERE id BETWEEN ?1 AND ?2",
                (key(id, 0)?, key(id, anchor - 1)?),
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?
        };
        Ok(Some(Doomed {
            anchor,
            rows: u64::try_from(rows).unwrap_or(0),
            oldest: oldest.map(sqlite::ms),
        }))
    }

    pub(crate) fn series(
        &self,
        point: &str,
        from: u64,
        to: u64,
        max_points: usize,
    ) -> Result<Series, HistoryError> {
        self.series_after_count(point, from, to, max_points, || Ok(()))
    }

    fn series_after_count(
        &self,
        point: &str,
        from: u64,
        to: u64,
        max_points: usize,
        after_count: impl FnOnce() -> Result<(), HistoryError>,
    ) -> Result<Series, HistoryError> {
        let mut reader = lock(&self.reader);
        // All component queries must see the same committed state, including
        // after a cursor reset. The writer remains free to commit meanwhile.
        let conn = reader.read_transaction()?;
        let mut series = Series {
            point: point.to_owned(),
            from,
            to,
            ..Series::default()
        };
        let Some(id) = optional(conn.query_row(
            "SELECT id FROM catalog WHERE point = ?1",
            (point,),
            |row| row.get::<_, i64>(0),
        ))?
        else {
            return Ok(series);
        };
        if from > 0 {
            series.before = optional(conn.query_row(
                "SELECT ts,kind,num,txt FROM samples WHERE id BETWEEN ?1 AND ?2 ORDER BY id DESC LIMIT 1",
                (key(id, 0)?, key(id, (from - 1).min(TS_MAX))?), value,
            ))?;
        }
        if from > to || from > TS_MAX {
            return Ok(series);
        }
        let low = key(id, from)?;
        let high = key(id, to.min(TS_MAX))?;
        let total: i64 = conn.query_row(
            "SELECT COUNT(*) FROM samples WHERE id BETWEEN ?1 AND ?2",
            (low, high),
            |row| row.get(0),
        )?;
        after_count()?;
        series.total = u64::try_from(total).unwrap_or(0);
        series.first = optional(conn.query_row(
            "SELECT ts,kind,num,txt FROM samples WHERE id BETWEEN ?1 AND ?2 ORDER BY id LIMIT 1",
            (low, high),
            value,
        ))?;
        series.last = optional(conn.query_row(
            "SELECT ts,kind,num,txt FROM samples WHERE id BETWEEN ?1 AND ?2 ORDER BY id DESC LIMIT 1",
            (low, high), value,
        ))?;
        let max = i64::try_from(max_points.max(1)).unwrap_or(i64::MAX);
        if total <= max {
            series.raw = conn.query_many(
                "SELECT ts,kind,num,txt FROM samples WHERE id BETWEEN ?1 AND ?2 ORDER BY id",
                (low, high),
                value,
            )?;
        } else if conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM samples WHERE id BETWEEN ?1 AND ?2 AND num IS NOT NULL AND kind IN ('b','i','f') LIMIT 1)",
            (low,high),|row|row.get::<_,bool>(0),
        )? {
            let width = ((sqlite::ts(to) - sqlite::ts(from)) / max).max(1);
            series.buckets = numeric_buckets(&conn,low,high,from,u64::try_from(width).expect("positive bucket width"))?;
        } else {
            series.raw = conn.query_many(
                "SELECT ts,kind,num,txt FROM samples WHERE id BETWEEN ?1 AND ?2 ORDER BY id DESC LIMIT ?3",
                (low, high, max), value,
            )?;
            series.raw.reverse();
            series.truncated = true;
        }
        conn.commit()?;
        Ok(series)
    }

    pub(crate) fn volume(
        &self,
        since_ms: u64,
        top: usize,
    ) -> Result<(u64, Vec<(String, u64)>), HistoryError> {
        if since_ms > TS_MAX {
            return Ok((0, Vec::new()));
        }
        let mut counts: Vec<(String, u64)> = lock(&self.reader).query_many(
            "SELECT c.point,(SELECT COUNT(*) FROM samples s WHERE s.id BETWEEN (c.id << 44)+?1 AND (c.id << 44)+17592186044415) FROM catalog c",
            (sqlite::ts(since_ms),), |row| Ok((row.get(0)?, u64::try_from(row.get::<_, i64>(1)?).unwrap_or(0))),
        )?;
        let total = counts.iter().map(|(_, count)| count).sum();
        counts.retain(|(_, count)| *count > 0);
        counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        counts.truncate(top);
        Ok((total, counts))
    }

    pub(crate) fn query_sql(_sql: &str, _max_rows: usize) -> Result<SqlResult, HistoryError> {
        // No arbitrary agent SQL is executed against the Turso connection.
        Err(HistoryError::SqlUnavailable)
    }
}

/// Rowid order is timestamp order for one point: aggregate without a sorting temporary table.
/// Enum codes share the scalar column but are categorical: never averaged.
#[allow(clippy::cast_precision_loss)]
fn numeric_buckets(
    conn: &moli_storage::sql::Connection,
    low: i64,
    high: i64,
    from: u64,
    width: u64,
) -> Result<Vec<Bucket>, moli_storage::StorageError> {
    let mut buckets = Vec::<Bucket>::new();
    let mut current = None;
    let mut sum = real_sum::RealSum::default();
    conn.query_each(
        "SELECT ts,num FROM samples WHERE id BETWEEN ?1 AND ?2 AND num IS NOT NULL AND kind IN ('b','i','f') ORDER BY id",
        (low, high),
        |row| {
            let at = sqlite::ms(row.get(0)?);
            let number: f64 = row.get(1)?;
            let index = (at - from) / width;
            if current == Some(index) {
                let bucket = buckets.last_mut().expect("current bucket");
                bucket.count += 1;
                bucket.min = bucket.min.min(number);
                bucket.max = bucket.max.max(number);
            } else {
                if let Some(previous) = buckets.last_mut() {
                    previous.avg = sum.value() / previous.count as f64;
                }
                current = Some(index);
                sum = real_sum::RealSum::default();
                buckets.push(Bucket {
                    ts: at,
                    avg: 0.0,
                    min: number,
                    max: number,
                    count: 1,
                });
            }
            sum.add(number);
            Ok(())
        },
    )?;
    if let Some(last) = buckets.last_mut() {
        last.avg = sum.value() / last.count as f64;
    }
    Ok(buckets)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod averages;
