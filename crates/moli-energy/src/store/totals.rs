//! Check derived totals before admitting an energy reader or recorder.
use super::EnergyError;
use crate::report::{self, Step};
use jiff::tz::TimeZone;
use moli_storage::{HotStore, StorageError, sql::Connection};
use std::collections::BTreeMap;
use std::sync::PoisonError;

const MAX_TOTALS: usize = 131_072;
type Amount = (f64, Option<f64>);
type Totals = BTreeMap<(bool, u64, i64), Amount>;

fn sums(conn: &Connection, span: Option<&str>) -> Result<BTreeMap<i64, Amount>, StorageError> {
    let mut sums = BTreeMap::<i64, Amount>::new();
    let mut add = |row: &moli_storage::sql::Row| {
        let id: i64 = row.get(0)?;
        let kwh: f64 = row.get(1)?;
        let cost: Option<f64> = row.get(2)?;
        if sums.len() >= 1024 && !sums.contains_key(&id) {
            return Err(StorageError::Invalid("energy_meter_limit".into()));
        }
        let total = sums.entry(id).or_insert((0.0, None));
        total.0 += kwh;
        if let Some(cost) = cost {
            total.1 = Some(total.1.unwrap_or(0.0) + cost);
        }
        Ok(())
    };
    if let Some(span) = span {
        conn.query_each(
            "SELECT meter_id,kwh,cost FROM energy_total WHERE span=?1 ORDER BY id",
            (span,),
            &mut add,
        )?;
    } else {
        conn.query_each(
            "SELECT meter_id,kwh,cost FROM energy_hour ORDER BY id",
            (),
            &mut add,
        )?;
    }
    Ok(sums)
}

fn same(a: &BTreeMap<i64, Amount>, b: &BTreeMap<i64, Amount>) -> bool {
    let equal = |a: f64, b: f64| {
        a.is_finite() && b.is_finite() && (a - b).abs() <= 1e-10 * a.abs().max(b.abs()).max(1.0)
    };
    a.len() == b.len()
        && a.iter().all(|(id, (kwh, cost))| {
            b.get(id).is_some_and(|(other, price)| {
                equal(*kwh, *other)
                    && match (cost, price) {
                        (Some(a), Some(b)) => equal(*a, *b),
                        (None, None) => true,
                        _ => false,
                    }
            })
        })
}

pub(super) fn verify(hot: &HotStore, timezone: &TimeZone, name: &str) -> Result<(), EnergyError> {
    let writer = hot.writer();
    let mut conn = writer.lock().unwrap_or_else(PoisonError::into_inner);
    conn.execute_batch("CREATE TABLE IF NOT EXISTS energy_settings(id INTEGER PRIMARY KEY CHECK(id=1),timezone TEXT NOT NULL,repairing INTEGER NOT NULL) STRICT;
        CREATE TABLE IF NOT EXISTS energy_repairs(id INTEGER PRIMARY KEY,at INTEGER NOT NULL,rows INTEGER NOT NULL) STRICT;")?;
    let previous = match conn.query_row(
        "SELECT timezone,repairing FROM energy_settings WHERE id=1",
        (),
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)),
    ) {
        Ok(v) => Some(v),
        Err(StorageError::NoRows) => None,
        Err(e) => return Err(e.into()),
    };
    let source = sums(&conn, None)?;
    if previous
        .as_ref()
        .is_some_and(|(tz, dirty)| tz == name && !dirty)
        && same(&source, &sums(&conn, Some("day"))?)
        && same(&source, &sums(&conn, Some("month"))?)
    {
        return Ok(());
    }
    let totals = collect(&conn, timezone)?;
    {
        let tx = conn.transaction()?;
        tx.execute("INSERT INTO energy_settings(id,timezone,repairing) VALUES(1,?1,1) ON CONFLICT(id) DO UPDATE SET repairing=1",(name,))?;
        tx.commit()?;
    }
    drop(conn);
    // The dirty marker survives each bounded transaction. A failed repair
    // exposes no Energy handle, and the next opening starts it again.
    loop {
        let mut conn = writer.lock().unwrap_or_else(PoisonError::into_inner);
        let tx = conn.transaction()?;
        let removed=tx.execute("DELETE FROM energy_total WHERE id IN (SELECT id FROM energy_total ORDER BY id LIMIT 500)",())?;
        tx.commit()?;
        if removed == 0 {
            break;
        }
    }
    let mut batch = Vec::with_capacity(500);
    for entry in totals {
        batch.push(entry);
        if batch.len() == 500 {
            write_batch(
                &mut writer.lock().unwrap_or_else(PoisonError::into_inner),
                &batch,
            )?;
            batch.clear();
        }
    }
    if !batch.is_empty() {
        write_batch(
            &mut writer.lock().unwrap_or_else(PoisonError::into_inner),
            &batch,
        )?;
    }
    let mut conn = writer.lock().unwrap_or_else(PoisonError::into_inner);
    let tx = conn.transaction()?;
    let count: i64 = tx.query_row("SELECT COUNT(*) FROM energy_total", (), |r| r.get(0))?;
    tx.execute(
        "INSERT INTO energy_repairs(at,rows) VALUES(?1,?2)",
        (
            i64::try_from(moli_core::now_ms())
                .map_err(|_| EnergyError::Invalid("energy time overflow".into()))?,
            count,
        ),
    )?;
    tx.execute(
        "UPDATE energy_settings SET timezone=?1,repairing=0 WHERE id=1",
        (name,),
    )?;
    tx.commit()?;
    tracing::info!(rows = count, "energy totals rebuilt from recorded hours");
    Ok(())
}
fn collect(conn: &Connection, timezone: &TimeZone) -> Result<Totals, EnergyError> {
    let mut totals = Totals::new();
    let mut current = None;
    let mut starts = [0, 0];
    conn.query_each(
        "SELECT meter_id,hour,kwh,cost FROM energy_hour ORDER BY id",
        (),
        |r| {
            let meter: i64 = r.get(0)?;
            let hour: i64 = r.get(1)?;
            let kwh: f64 = r.get(2)?;
            let cost: Option<f64> = r.get(3)?;
            let hour = u64::try_from(hour)
                .map_err(|_| StorageError::Invalid("negative energy hour".into()))?;
            if current != Some(hour) {
                for (index, step) in [Step::Day, Step::Month].into_iter().enumerate() {
                    starts[index] = report::floor(hour, step, timezone)
                        .map_err(|e| StorageError::Invalid(e.to_string()))?;
                }
                current = Some(hour);
            }
            for (month, start) in [false, true].into_iter().zip(starts) {
                let amount = totals.entry((month, start, meter)).or_insert((0.0, None));
                amount.0 += kwh;
                if let Some(cost) = cost {
                    *amount.1.get_or_insert(0.0) += cost;
                }
            }
            if totals.len() > MAX_TOTALS {
                return Err(StorageError::Invalid(
                    "energy total repair exceeds its memory bound".into(),
                ));
            }
            Ok(())
        },
    )?;
    Ok(totals)
}
fn write_batch(
    conn: &mut Connection,
    entries: &[((bool, u64, i64), Amount)],
) -> Result<(), EnergyError> {
    let tx = conn.transaction()?;
    for ((month, start, meter), (kwh, cost)) in entries {
        tx.execute(
            "INSERT INTO energy_total(span,start,meter_id,kwh,cost) VALUES(?1,?2,?3,?4,?5)",
            (
                if *month { "month" } else { "day" },
                i64::try_from(*start)
                    .map_err(|_| EnergyError::Invalid("energy date out of range".into()))?,
                *meter,
                *kwh,
                *cost,
            ),
        )?;
    }
    tx.commit()?;
    Ok(())
}
