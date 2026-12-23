//! B1 floors, consent generations and purge gates on the shared writer.
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering::SeqCst;

use moli_storage::sql::Connection;

use super::{Store, TS_MAX, key, optional};
use crate::store::{
    Consents, Cut, Guard, HistoryError, Observations, Observed, Validation, lock, sqlite,
};

fn read_guard(conn: &Connection) -> Result<Guard, HistoryError> {
    Ok(conn.query_row(
        "SELECT generation,suspended FROM retention_guard WHERE id=1",
        (),
        |row| {
            Ok(Guard {
                generation: row.get(0)?,
                suspended: row.get(1)?,
            })
        },
    )?)
}

pub(super) fn mark_suspended(
    conn: &mut Connection,
    at: u64,
    points: usize,
) -> Result<(), HistoryError> {
    let tx = conn.transaction()?;
    let already = read_guard(&tx)?.suspended;
    // Every failure outdates the plans drawn before it. The log keeps the
    // first one: a full export journal refuses several batches a second.
    tx.execute(
        "UPDATE retention_guard SET suspended=1,generation=generation+1 WHERE id=1",
        (),
    )?;
    if !already {
        tx.execute(
            "INSERT INTO retention_log(at,kind,points,rows) VALUES (?1,'suspended',?2,0)",
            (sqlite::ts(at), i64::try_from(points).unwrap_or(i64::MAX)),
        )?;
    }
    tx.commit()?;
    Ok(())
}

impl Store {
    pub(crate) fn observations(&self) -> Observations {
        Arc::clone(&self.observations)
    }

    pub(crate) fn floors(&self) -> Result<Option<HashMap<i64, u32>>, HistoryError> {
        let conn = lock(&self.reader);
        let present: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM retention_log WHERE kind='baseline')",
            (),
            |row| row.get(0),
        )?;
        if !present {
            return Ok(None);
        }
        let rows = conn.query_many("SELECT point_id,days FROM retention", (), |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
        Ok(Some(rows.into_iter().collect()))
    }

    pub(crate) fn set_up_floors(&self, days: u32, at: u64) -> Result<(), HistoryError> {
        let writer = self.hot.writer();
        let mut conn = lock(&writer);
        let tx = conn.transaction()?;
        let count = tx.execute(
            "INSERT OR IGNORE INTO retention(point_id,days) SELECT id,?1 FROM catalog",
            (days,),
        )?;
        tx.execute(
            "INSERT INTO retention_log(at,kind,points,rows) VALUES (?1,'baseline',?2,0)",
            (sqlite::ts(at), i64::try_from(count).unwrap_or(i64::MAX)),
        )?;
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn raise_floors(&self, floors: &[(i64, u32)]) -> Result<(), HistoryError> {
        self.protect_write(|conn| {
            let tx = conn.transaction()?;
            for (point, days) in floors {
                tx.execute("INSERT INTO retention(point_id,days) VALUES (?1,?2) ON CONFLICT(point_id) DO UPDATE SET days=excluded.days WHERE excluded.days>retention.days", (*point, *days))?;
            }
            tx.commit()?;
            Ok(())
        })
    }

    #[cfg(test)]
    pub(crate) fn raise_named_floors(
        &self,
        points: &[(String, Observed)],
        days: &dyn Fn(&str) -> u32,
    ) -> Result<(), HistoryError> {
        self.raise_described_floors(points, days, &|_| None)
    }

    pub(crate) fn raise_described_floors(
        &self,
        points: &[(String, Observed)],
        days: &dyn Fn(&str) -> u32,
        metadata: &dyn Fn(&str) -> Option<crate::store::PointMetadata>,
    ) -> Result<(), HistoryError> {
        self.protect_write(|conn| {
            let tx = conn.transaction()?;
            for (point, observed) in points {
                if moli_core::privacy::code_point(point) {
                    continue;
                }
                let generation: i64 = tx.query_row(
                    "SELECT COALESCE((SELECT generation FROM retention_consent WHERE point_id=(SELECT id FROM catalog WHERE point=?1)),0)",
                    (point.as_str(),), |row| row.get(0),
                )?;
                let current = days(point);
                let keep = if generation == observed.generation { current.max(observed.days) } else { current };
                tx.execute(
                    "UPDATE retention SET days=?2 WHERE point_id=(SELECT id FROM catalog WHERE point=?1) AND days<?2",
                    (point.as_str(), keep),
                )?;
                // Only describe an already admitted point. A publication alone
                // must not create data, a sequence or an export operation.
                if let Some(metadata) = metadata(point) {
                    tx.execute(
                        "UPDATE catalog SET family=?2,unit=?3 WHERE point=?1",
                        (point.as_str(), metadata.family.name(), metadata.unit.as_deref()),
                    )?;
                }
            }
            tx.commit()?;
            Ok(())
        })
    }

    fn check_suspension_write(&self) -> Result<(), HistoryError> {
        if self.suspension_failed.load(SeqCst) {
            return Err(HistoryError::Internal(moli_i18n::tr!(
                "serveur.historique.reprise_redemarrage"
            )));
        }
        Ok(())
    }

    pub(crate) fn open_run(&self) -> Result<(), HistoryError> {
        let writer = self.hot.writer();
        let mut conn = lock(&writer);
        let tx = conn.transaction()?;
        let clean: bool =
            tx.query_row("SELECT clean FROM retention_guard WHERE id=1", (), |row| {
                row.get(0)
            })?;
        if !clean {
            tx.execute(
                "UPDATE retention_guard SET suspended=1,generation=generation+1 WHERE id=1",
                (),
            )?;
            tx.execute(
                "INSERT INTO retention_log(at,kind,points,rows) VALUES (?1,'suspended',0,0)",
                (sqlite::ts(moli_core::now_ms()),),
            )?;
        }
        tx.execute("UPDATE retention_guard SET clean=0 WHERE id=1", ())?;
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn close_run(&self) -> Result<(), HistoryError> {
        let writer = self.hot.writer();
        let conn = lock(&writer);
        self.check_suspension_write()?;
        conn.execute("UPDATE retention_guard SET clean=1 WHERE id=1", ())?;
        Ok(())
    }

    pub(crate) fn guard(&self) -> Result<Guard, HistoryError> {
        let mut guard = read_guard(&lock(&self.reader))?;
        guard.suspended |= self.suspension_failed.load(SeqCst);
        Ok(guard)
    }

    pub(crate) fn consents(&self) -> Result<Consents, HistoryError> {
        Ok(lock(&self.reader).query_many(
            "SELECT p.point,c.generation FROM retention_consent c JOIN catalog p ON p.id=c.point_id",
            (), |row| Ok((row.get(0)?, row.get(1)?)),
        )?.into_iter().collect())
    }

    pub(crate) fn suspend(&self, at: u64, points: usize) -> Result<(), HistoryError> {
        let writer = self.hot.writer();
        let mut conn = lock(&writer);
        self.suspension_failed.store(true, SeqCst);
        mark_suspended(&mut conn, at, points)?;
        self.suspension_failed.store(false, SeqCst);
        Ok(())
    }

    pub(crate) fn suspended(&self) -> Result<bool, HistoryError> {
        Ok(self.guard()?.suspended)
    }

    pub(crate) fn validate_floors(
        &self,
        floors: &[(i64, u32, u32)],
        at: u64,
        who: Option<&str>,
        rows: u64,
        guard: Guard,
    ) -> Result<Option<Consents>, HistoryError> {
        let writer = self.hot.writer();
        let mut conn = lock(&writer);
        self.check_suspension_write()?;
        let tx = conn.transaction()?;
        if read_guard(&tx)? != guard {
            return Ok(None);
        }
        let mut consents = Consents::new();
        for (id, from, to) in floors {
            if tx.execute(
                "UPDATE retention SET days=?3 WHERE point_id=?1 AND days=?2",
                (*id, *from, *to),
            )? != 1
            {
                return Ok(None);
            }
            if guard.suspended || to < from {
                tx.execute("INSERT INTO retention_consent(point_id,generation) VALUES (?1,1) ON CONFLICT(point_id) DO UPDATE SET generation=retention_consent.generation+1", (*id,))?;
                let (point, generation) = tx.query_row(
                    "SELECT p.point,c.generation FROM catalog p JOIN retention_consent c ON c.point_id=p.id WHERE p.id=?1",
                    (*id,), |row| Ok((row.get(0)?, row.get(1)?)),
                )?;
                consents.insert(point, generation);
            }
        }
        tx.execute(
            "INSERT INTO retention_log(at,kind,who,points,rows) VALUES (?1,'validated',?2,?3,?4)",
            (
                sqlite::ts(at),
                who,
                i64::try_from(floors.len()).unwrap_or(i64::MAX),
                i64::try_from(rows).unwrap_or(i64::MAX),
            ),
        )?;
        if guard.suspended {
            tx.execute("UPDATE retention_guard SET suspended=0 WHERE id=1", ())?;
            tx.execute(
                "INSERT INTO retention_log(at,kind,who,points,rows) VALUES (?1,'resumed',?2,0,0)",
                (sqlite::ts(at), who),
            )?;
        }
        tx.commit()?;
        Ok(Some(consents))
    }

    pub(crate) fn last_validation(&self) -> Result<Option<Validation>, HistoryError> {
        optional(lock(&self.reader).query_row(
            "SELECT at,who,points,rows FROM retention_log WHERE kind='validated' ORDER BY at DESC LIMIT 1", (),
            |row| Ok(Validation { at: sqlite::ms(row.get(0)?), by: row.get(1)?,
                points: u64::try_from(row.get::<_, i64>(2)?).unwrap_or(0),
                rows: u64::try_from(row.get::<_, i64>(3)?).unwrap_or(0) }),
        ))
    }

    pub(crate) fn prune(
        &self,
        cuts: &[Cut],
        lot: usize,
        mut between: impl FnMut(),
    ) -> Result<usize, HistoryError> {
        let lot = u64::try_from(lot.max(1)).unwrap_or(u64::MAX);
        let mut removed = 0;
        for cut in cuts {
            if cut.anchor == 0 || cut.oldest >= cut.anchor || cut.oldest > TS_MAX {
                continue;
            }
            let Some(point) = optional(lock(&self.reader).query_row(
                "SELECT point FROM catalog WHERE id=?1",
                (cut.id,),
                |row| row.get::<_, String>(0),
            ))?
            else {
                continue;
            };
            let low = key(cut.id, cut.oldest)?;
            let high = key(cut.id, (cut.anchor - 1).min(TS_MAX))?;
            let mut left = cut.max;
            while left > 0 {
                let limit = lot.min(left);
                let writer = self.hot.writer();
                let conn = lock(&writer);
                let observed = lock(&self.observations);
                if self.suspension_failed.load(SeqCst) {
                    break;
                }
                if let Some(pending) = observed.get(&point) {
                    let consent: i64 = conn.query_row(
                        "SELECT COALESCE((SELECT generation FROM retention_consent WHERE point_id=?1),0)",
                        (cut.id,), |row| row.get(0),
                    )?;
                    if pending.generation == consent && pending.days > cut.floor {
                        break;
                    }
                }
                let count = conn.execute(
                    "DELETE FROM samples WHERE id IN (SELECT id FROM samples WHERE id BETWEEN ?1 AND ?2 AND COALESCE((SELECT days FROM retention WHERE point_id=?4),0)<=?5 AND (SELECT suspended FROM retention_guard WHERE id=1)=0 AND (SELECT generation FROM retention_guard WHERE id=1)=?6 AND seq<=(SELECT published_upto FROM archive_ack WHERE id=1) ORDER BY id LIMIT ?3)",
                    (low, high, i64::try_from(limit).unwrap_or(i64::MAX), cut.id, cut.floor, cut.generation),
                )?;
                drop(observed);
                drop(conn);
                removed += count;
                left = left.saturating_sub(u64::try_from(count).unwrap_or(u64::MAX));
                if u64::try_from(count).unwrap_or(u64::MAX) < limit {
                    break;
                }
                if left > 0 {
                    between();
                }
            }
        }
        Ok(removed)
    }
}
