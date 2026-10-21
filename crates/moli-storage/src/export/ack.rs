use super::{ArchiveStatus, Journal, budget};
use crate::{StorageError, sql::Connection};
use std::sync::PoisonError;
const CHUNK: i64 = 500;
const WINDOW: u64 = 7 * 86_400_000;
fn invalid() -> StorageError {
    StorageError::Invalid("invalid_archive_acknowledgement".into())
}

impl Journal {
    pub fn acknowledge(&self, status: ArchiveStatus, at: u64) -> Result<(), StorageError> {
        let _one = self
            .hot
            .archive_updates
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.resume()?;
        {
            let writer = self.hot.writer();
            let mut conn = writer.lock().unwrap_or_else(PoisonError::into_inner);
            begin(&mut conn, status, at)?;
        }
        self.resume()
    }
    fn resume(&self) -> Result<(), StorageError> {
        loop {
            let writer = self.hot.writer();
            let mut conn = writer.lock().unwrap_or_else(PoisonError::into_inner);
            if !sweep(&mut conn)? {
                return Ok(());
            }
        }
    }
    pub fn prune_published(&self, at: u64, limit: usize) -> Result<usize, StorageError> {
        if !(1..=10_000).contains(&limit) {
            return Err(invalid());
        }
        let _one = self
            .hot
            .archive_updates
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.resume()?;
        let writer = self.hot.writer();
        let mut conn = writer.lock().unwrap_or_else(PoisonError::into_inner);
        let tx = conn.transaction()?;
        let (published, floor): (i64, i64) = tx.query_row(
            "SELECT published_upto,replay_floor FROM archive_ack WHERE id=1",
            (),
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let mut end = floor;
        tx.query_while(
            "SELECT seq,published_at FROM export_journal WHERE seq>?1 ORDER BY seq LIMIT ?2",
            (floor, i64::try_from(limit).map_err(|_| invalid())?),
            |r| {
                let seq: i64 = r.get(0)?;
                let published_at: Option<i64> = r.get(1)?;
                if seq != end + 1 {
                    return Err(StorageError::Invalid("archive_journal_gap".into()));
                }
                let Some(time) = published_at.and_then(|value| u64::try_from(value).ok()) else {
                    return Ok(false);
                };
                if seq > published || at.checked_sub(time).is_none_or(|age| age < WINDOW) {
                    return Ok(false);
                }
                end = seq;
                Ok(true)
            },
        )?;
        let removed = tx.execute(
            "DELETE FROM export_journal WHERE seq>?1 AND seq<=?2",
            (floor, end),
        )?;
        tx.execute("UPDATE archive_ack SET replay_floor=?1 WHERE id=1", (end,))?;
        tx.commit()?;
        Ok(removed)
    }
}
fn begin(conn: &mut Connection, status: ArchiveStatus, at: u64) -> Result<(), StorageError> {
    let tx = conn.transaction()?;
    let (old_durable,old_published,generation,floor,last):(i64,i64,i64,i64,i64)=tx.query_row("SELECT a.durable_upto,a.published_upto,a.generation,a.replay_floor,m.next_seq-1 FROM archive_ack a,meta m WHERE a.id=1 AND m.id=1",(),|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?;
    if status.generation <= 0
        || status.published_upto < 0
        || status.published_upto > status.durable_upto
        || status.durable_upto < floor
        || status.durable_upto > last
        || (status.generation == generation
            && (status.durable_upto < old_durable || status.published_upto < old_published))
    {
        return Err(invalid());
    }
    let at = i64::try_from(at).map_err(|_| invalid())?;
    tx.execute(
        "UPDATE archive_ack SET durable_upto=?1,published_upto=?2,generation=?3,at=?4 WHERE id=1",
        (
            status.durable_upto,
            status.published_upto,
            status.generation,
            at,
        ),
    )?;
    budget::recount(&tx, status.published_upto)?;
    tx.execute("INSERT INTO archive_pending(id,phase,cursor,published,last_seq,at) VALUES(1,?1,?2,?3,?4,?5)",(i64::from(generation==status.generation),if generation==status.generation{floor}else{status.published_upto},status.published_upto,last,at))?;
    tx.commit()?;
    Ok(())
}
fn sweep(conn: &mut Connection) -> Result<bool, StorageError> {
    let tx = conn.transaction()?;
    let pending = tx.query_row(
        "SELECT phase,cursor,published,last_seq,at FROM archive_pending WHERE id=1",
        (),
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
            ))
        },
    );
    let (phase, cursor, published, last, at) = match pending {
        Ok(row) => row,
        Err(StorageError::NoRows) => return Ok(false),
        Err(e) => return Err(e),
    };
    match phase {
        0 | 1 => {
            let upper = if phase == 0 { last } else { published };
            let end:Option<i64>=tx.query_row("SELECT MAX(seq) FROM (SELECT seq FROM export_journal WHERE seq>?1 AND seq<=?2 ORDER BY seq LIMIT ?3)",(cursor,upper,CHUNK),|r|r.get(0))?;
            if let Some(end) = end {
                if phase == 0 {
                    tx.execute(
                        "UPDATE export_journal SET published_at=NULL WHERE seq>?1 AND seq<=?2",
                        (cursor, end),
                    )?;
                } else {
                    tx.execute("UPDATE export_journal SET published_at=?3 WHERE seq>?1 AND seq<=?2 AND published_at IS NULL",(cursor,end,at))?;
                }
                tx.execute("UPDATE archive_pending SET cursor=?1 WHERE id=1", (end,))?;
            } else {
                let next = phase + 1;
                tx.execute(
                    "UPDATE archive_pending SET phase=?1,cursor=0 WHERE id=1",
                    (next,),
                )?;
            }
        }
        2 => {
            let end: Option<i64> = tx.query_row(
                "SELECT MAX(seq) FROM (SELECT seq FROM outbox WHERE seq<=?1 ORDER BY seq LIMIT ?2)",
                (published, CHUNK),
                |r| r.get(0),
            )?;
            if let Some(end) = end {
                tx.execute("DELETE FROM outbox WHERE seq<=?1", (end,))?;
            } else {
                tx.execute("UPDATE archive_pending SET phase=3,cursor=0 WHERE id=1", ())?;
            }
        }
        3 => {
            let durable: i64 =
                tx.query_row("SELECT durable_upto FROM archive_ack WHERE id=1", (), |r| {
                    r.get(0)
                })?;
            let end:Option<i64>=tx.query_row("SELECT MAX(seq) FROM (SELECT seq FROM redactions WHERE alerted=0 AND seq<=?1 ORDER BY seq LIMIT ?2)",(durable,CHUNK),|r|r.get(0))?;
            if let Some(end) = end {
                tx.execute(
                    "UPDATE redactions SET alerted=1 WHERE alerted=0 AND seq<=?1",
                    (end,),
                )?;
            } else {
                tx.execute("DELETE FROM archive_pending WHERE id=1", ())?;
            }
        }
        _ => return Err(invalid()),
    }
    tx.commit()?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HotStore, Limits, journal};
    #[test]
    fn a_partially_swept_acknowledgement_is_resumed_from_its_durable_marker() {
        let dir = std::env::temp_dir().join(format!("moli-ack-recovery-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let hot = HotStore::open(&dir.join("moli.db"), "UTC", Limits::default()).unwrap();
        {
            let writer = hot.writer();
            let mut conn = writer.lock().unwrap();
            let tx = conn.transaction().unwrap();
            for at in 1..=1200 {
                let seq = journal::next_sequence(&tx).unwrap();
                journal::append_sample(
                    &tx,
                    seq,
                    at,
                    journal::Sample {
                        point: "fixture:sensor/state",
                        ts: u64::try_from(at).unwrap(),
                        kind: "b",
                        num: Some(1.0),
                        txt: None,
                    },
                )
                .unwrap();
            }
            tx.commit().unwrap();
            begin(
                &mut conn,
                ArchiveStatus {
                    generation: 1,
                    durable_upto: 1200,
                    published_upto: 1200,
                },
                1,
            )
            .unwrap();
            assert!(sweep(&mut conn).unwrap()); // Reset phase ends.
            assert!(sweep(&mut conn).unwrap()); // First 500 publication markers.
            let marked: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM export_journal WHERE published_at IS NOT NULL",
                    (),
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(marked, 500);
        }
        let journal = Journal::new(hot.clone());
        assert!(journal.stats().unwrap().updating);
        assert!(
            journal
                .batch(0, crate::journal::BatchLimits::default())
                .is_err()
        );
        drop(journal);
        drop(hot);
        let hot = HotStore::open(&dir.join("moli.db"), "UTC", Limits::default()).unwrap();
        let journal = Journal::new(hot.clone());
        journal
            .acknowledge(
                ArchiveStatus {
                    generation: 1,
                    durable_upto: 1200,
                    published_upto: 1200,
                },
                2,
            )
            .unwrap();
        assert!(!journal.stats().unwrap().updating);
        assert_eq!(
            hot.reader()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM outbox", (), |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert_eq!(
            hot.reader()
                .unwrap()
                .query_row(
                    "SELECT COUNT(*) FROM export_journal WHERE published_at=1",
                    (),
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            1200
        );
        drop(journal);
        drop(hot);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
