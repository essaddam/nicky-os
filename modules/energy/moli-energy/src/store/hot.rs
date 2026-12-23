//! Energy hours, civil totals and immutable export share one transaction.
use super::{EnergyError, HourRow};
use crate::meter::{HOUR_MS, Reading};
use crate::report::{self, Step};
use jiff::tz::TimeZone;
use moli_storage::{HotStore, StorageError, hour_id, journal, sql::Connection};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

const WRITE_MAX: usize = 745;
const IMPORT_MAX: usize = 500;
#[derive(Debug)]
pub(super) struct Store {
    hot: Arc<HotStore>,
    reader: Mutex<Connection>,
    timezone: TimeZone,
}
fn ms(value: u64) -> Result<i64, EnergyError> {
    i64::try_from(value).map_err(|_| EnergyError::Invalid("energy date out of range".into()))
}
fn optional<T>(result: Result<T, StorageError>) -> Result<Option<T>, EnergyError> {
    match result {
        Ok(v) => Ok(Some(v)),
        Err(StorageError::NoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}
fn meter_id(conn: &Connection, meter: &str) -> Result<i64, EnergyError> {
    if meter.is_empty()
        || meter.len() > journal::MAX_IDENTIFIER_BYTES
        || meter.chars().any(char::is_control)
    {
        return Err(EnergyError::Invalid(
            "invalid energy meter identifier".into(),
        ));
    }
    if let Some(id) = optional(conn.query_row(
        "SELECT id FROM meter_state WHERE meter=?1",
        (meter,),
        |r| r.get(0),
    ))? {
        return Ok(id);
    }
    Ok(conn.query_row("INSERT INTO meter_state(id,meter) VALUES ((SELECT COALESCE(MAX(id),-1)+1 FROM meter_state),?1) RETURNING id",(meter,),|r|r.get(0))?)
}
impl Store {
    pub(super) fn open(hot: Arc<HotStore>, timezone: &str) -> Result<Self, EnergyError> {
        let name = timezone.to_owned();
        let timezone = TimeZone::get(timezone).map_err(|e| EnergyError::Invalid(e.to_string()))?;
        let store = Self {
            reader: Mutex::new(hot.reader()?),
            hot,
            timezone,
        };
        super::totals::verify(&store.hot, &store.timezone, &name)?;
        Ok(store)
    }
    pub(super) fn last_readings(&self) -> Result<HashMap<String, Reading>, EnergyError> {
        let rows=self.reader.lock().unwrap_or_else(PoisonError::into_inner).query_many("SELECT meter,last_kwh,last_ts FROM meter_state WHERE last_kwh IS NOT NULL AND last_ts IS NOT NULL",(),|r|{
      let ts:i64=r.get(2)?;let ts=u64::try_from(ts).map_err(|_|StorageError::Invalid("negative energy date".into()))?;
      Ok((r.get(0)?,Reading{kwh:r.get(1)?,ts}))
    })?;
        Ok(rows.into_iter().collect())
    }
    pub(super) fn record(
        &self,
        meter: &str,
        last: Reading,
        slices: &[HourRow],
    ) -> Result<(), EnergyError> {
        if slices.len() > WRITE_MAX
            || !last.kwh.is_finite()
            || slices.iter().any(|r| r.meter != meter)
        {
            return Err(EnergyError::Invalid("invalid energy reading".into()));
        }
        let writer = self.hot.writer();
        let mut writer = writer.lock().unwrap_or_else(PoisonError::into_inner);
        let tx = writer.transaction()?;
        let meter_id = meter_id(&tx, meter)?;
        for row in slices {
            let before = Self::hour(&tx, meter_id, row.hour)?;
            let kwh = before.as_ref().map_or(row.kwh, |old| old.kwh + row.kwh);
            let cost = match (before.as_ref().and_then(|old| old.cost), row.cost) {
                (Some(a), Some(b)) => Some(a + b),
                (a, b) => a.or(b),
            };
            self.replace_hour(
                &tx,
                meter_id,
                &HourRow {
                    meter: meter.into(),
                    hour: row.hour,
                    kwh,
                    cost,
                },
                before.as_ref(),
            )?;
        }
        tx.execute("UPDATE meter_state SET first_ts=COALESCE(first_ts,?2),last_ts=?2,last_kwh=?3 WHERE id=?1",(meter_id,ms(last.ts)?,last.kwh))?;
        tx.commit()?;
        self.hot.notify_export();
        Ok(())
    }
    fn hour(conn: &Connection, meter: i64, hour: u64) -> Result<Option<HourRow>, EnergyError> {
        let key = hour_id(
            u32::try_from(meter)
                .map_err(|_| EnergyError::Invalid("invalid meter number".into()))?,
            hour,
        )?;
        optional(conn.query_row("SELECT m.meter,h.hour,h.kwh,h.cost FROM energy_hour h JOIN meter_state m ON m.id=h.meter_id WHERE h.id=?1",(key,),decode))
    }
    fn replace_hour(
        &self,
        conn: &Connection,
        meter: i64,
        row: &HourRow,
        before: Option<&HourRow>,
    ) -> Result<(), EnergyError> {
        if !row.kwh.is_finite() || row.cost.is_some_and(|v| !v.is_finite()) {
            return Err(EnergyError::Invalid("non-finite energy amount".into()));
        }
        let key = hour_id(
            u32::try_from(meter)
                .map_err(|_| EnergyError::Invalid("invalid meter number".into()))?,
            row.hour,
        )?;
        let seq = journal::next_sequence(conn)?;
        conn.execute("INSERT INTO energy_hour(id,meter_id,hour,kwh,cost,seq) VALUES (?1,?2,?3,?4,?5,?6) ON CONFLICT(id) DO UPDATE SET kwh=excluded.kwh,cost=excluded.cost,seq=excluded.seq",(key,meter,ms(row.hour)?,row.kwh,row.cost,seq))?;
        let delta = row.kwh - before.map_or(0.0, |old| old.kwh);
        let cost_delta = row
            .cost
            .map(|cost| cost - before.and_then(|old| old.cost).unwrap_or(0.0));
        for (span, step) in [("day", Step::Day), ("month", Step::Month)] {
            let start = report::floor(row.hour, step, &self.timezone)?;
            conn.execute("INSERT INTO energy_total(span,start,meter_id,kwh,cost) VALUES (?1,?2,?3,?4,?5) ON CONFLICT(span,start,meter_id) DO UPDATE SET kwh=kwh+excluded.kwh,cost=CASE WHEN excluded.cost IS NULL THEN cost ELSE COALESCE(cost,0)+excluded.cost END",(span,ms(start)?,meter,delta,cost_delta))?;
        }
        conn.execute("UPDATE meta SET first_energy_hour=CASE WHEN first_energy_hour IS NULL OR first_energy_hour>?1 THEN ?1 ELSE first_energy_hour END WHERE id=1",(ms(row.hour)?,))?;
        journal::append_energy_hour(conn, seq, key, &row.meter, row.hour, row.kwh, row.cost)?;
        Ok(())
    }
    pub(super) fn import(&self, rows: &[HourRow]) -> Result<(usize, usize, usize), EnergyError> {
        let mut counts = (0, 0, 0);
        for chunk in rows.chunks(IMPORT_MAX) {
            let writer = self.hot.writer();
            let mut writer = writer.lock().unwrap_or_else(PoisonError::into_inner);
            let tx = writer.transaction()?;
            let mut batch = (0, 0, 0);
            for row in chunk {
                let meter = meter_id(&tx, &row.meter)?;
                let first: Option<i64> = tx.query_row(
                    "SELECT first_ts FROM meter_state WHERE id=?1",
                    (meter,),
                    |r| r.get(0),
                )?;
                let end = row
                    .hour
                    .checked_add(HOUR_MS)
                    .ok_or_else(|| EnergyError::Invalid("energy hour overflow".into()))?;
                if first.is_some_and(|start| ms(end).map_or(true, |end| end > start)) {
                    batch.2 += 1;
                    continue;
                }
                let before = Self::hour(&tx, meter, row.hour)?;
                let changed = match &before {
                    None => {
                        self.replace_hour(&tx, meter, row, None)?;
                        batch.0 += 1;
                        true
                    }
                    Some(old) if old.cost.is_none() && row.cost.is_some() => {
                        self.replace_hour(
                            &tx,
                            meter,
                            &HourRow {
                                cost: row.cost,
                                ..old.clone()
                            },
                            Some(old),
                        )?;
                        batch.1 += 1;
                        true
                    }
                    Some(_) => {
                        batch.2 += 1;
                        false
                    }
                };
                if changed {
                    tx.execute("UPDATE meter_state SET imported_until=CASE WHEN imported_until IS NULL OR imported_until<?2 THEN ?2 ELSE imported_until END WHERE id=?1",(meter,ms(row.hour)?))?;
                }
            }
            tx.commit()?;
            if batch.0 + batch.1 > 0 {
                self.hot.notify_export();
            }
            counts.0 += batch.0;
            counts.1 += batch.1;
            counts.2 += batch.2;
        }
        Ok(counts)
    }
    pub(super) fn hours(&self, from: u64, to: u64) -> Result<Vec<HourRow>, EnergyError> {
        let (start, end) = hour_range(from, to);
        Ok(self.reader.lock().unwrap_or_else(PoisonError::into_inner).query_many("SELECT m.meter,h.hour,h.kwh,h.cost FROM energy_hour h JOIN meter_state m ON m.id=h.meter_id WHERE h.id>=?1 AND h.id<?2 AND h.hour>=?3 AND h.hour<?4 ORDER BY h.id",(start,end,ms(from)?,ms(to)?),decode)?)
    }
    pub(super) fn rows_for(
        &self,
        from: u64,
        to: u64,
        step: Step,
    ) -> Result<Vec<HourRow>, EnergyError> {
        let span = match step {
            Step::Hour => return self.hours(from, to),
            Step::Day => "day",
            Step::Month => "month",
        };
        if report::floor(from, step, &self.timezone)? != from
            || report::floor(to, step, &self.timezone)? != to
        {
            return self.hours(from, to);
        }
        Ok(self.reader.lock().unwrap_or_else(PoisonError::into_inner).query_many(
            "SELECT m.meter,t.start,t.kwh,t.cost FROM energy_total t JOIN meter_state m ON m.id=t.meter_id WHERE t.span=?1 AND t.start>=?2 AND t.start<?3 ORDER BY t.start,t.meter_id",
            (span,ms(from)?,ms(to)?),decode,
        )?)
    }
    pub(super) fn rows_since(&self, from: u64) -> Result<u64, EnergyError> {
        let (start, _) = hour_range(from, from);
        let count: i64 = self
            .reader
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .query_row(
                "SELECT COUNT(*) FROM energy_hour WHERE id>=?1 AND hour>=?2",
                (start, ms(from)?),
                |r| r.get(0),
            )?;
        u64::try_from(count).map_err(|_| EnergyError::Internal("negative hour count".into()))
    }
    pub(super) fn first_hour(&self) -> Result<Option<u64>, EnergyError> {
        let value: Option<i64> = self
            .reader
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .query_row("SELECT first_energy_hour FROM meta WHERE id=1", (), |r| {
                r.get(0)
            })?;
        value
            .map(|v| {
                u64::try_from(v)
                    .map_err(|_| EnergyError::Internal("negative first energy hour".into()))
            })
            .transpose()
    }
}
fn hour_range(from: u64, to: u64) -> (i64, i64) {
    let key = |at: u64| i64::try_from((at / HOUR_MS).saturating_mul(1024)).unwrap_or(i64::MAX);
    (key(from), key(to.saturating_add(HOUR_MS - 1)))
}
fn decode(row: &moli_storage::sql::Row) -> Result<HourRow, StorageError> {
    let hour: i64 = row.get(1)?;
    Ok(HourRow {
        meter: row.get(0)?,
        hour: u64::try_from(hour)
            .map_err(|_| StorageError::Invalid("negative energy hour".into()))?,
        kwh: row.get(2)?,
        cost: row.get(3)?,
    })
}
