use super::{BatchLimits, ExportBatch, Journal};
use crate::{StorageError, sql::Connection};

fn invalid() -> StorageError {
    StorageError::Invalid("invalid_export_range".into())
}
pub(super) fn read(
    conn: &mut Connection,
    after: i64,
    limits: BatchLimits,
) -> Result<ExportBatch, StorageError> {
    if after < 0
        || !(1..=5000).contains(&limits.operations)
        || !(1..=8 * 1024 * 1024).contains(&limits.bytes)
    {
        return Err(invalid());
    }
    let tx = conn.read_transaction()?;
    let (floor, last): (i64, i64) = tx.query_row(
        "SELECT a.replay_floor,m.next_seq-1 FROM archive_ack a,meta m WHERE a.id=1 AND m.id=1",
        (),
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if after < floor {
        return Err(StorageError::Invalid(
            "archive_restore_outside_replay_window".into(),
        ));
    }
    if after > last {
        return Err(invalid());
    }
    let updating: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM archive_pending)", (), |r| {
        r.get(0)
    })?;
    if updating {
        return Err(StorageError::Invalid(
            "archive_acknowledgement_in_progress".into(),
        ));
    }
    let mut batch = ExportBatch {
        first: after.checked_add(1).ok_or_else(invalid)?,
        last: after,
        body: Vec::new(),
    };
    let mut bounded = false;
    let mut count = 0;
    tx.query_while(
        "SELECT seq,payload FROM export_journal WHERE seq>?1 AND seq<=?2 ORDER BY seq LIMIT ?3",
        (
            after,
            last,
            i64::try_from(limits.operations).map_err(|_| invalid())?,
        ),
        |r| {
            let seq: i64 = r.get(0)?;
            let payload: String = r.get(1)?;
            if seq != batch.last + 1 {
                return Err(StorageError::Invalid("archive_journal_gap".into()));
            }
            if payload.len().saturating_add(1) > limits.bytes.saturating_sub(batch.body.len()) {
                if batch.body.is_empty() {
                    return Err(StorageError::Invalid(
                        "archive_operation_exceeds_batch".into(),
                    ));
                }
                bounded = true;
                return Ok(false);
            }
            batch.body.extend_from_slice(payload.as_bytes());
            batch.body.push(b'\n');
            batch.last = seq;
            count += 1;
            Ok(true)
        },
    )?;
    if !bounded && count < limits.operations && batch.last < last {
        return Err(StorageError::Invalid("archive_journal_gap".into()));
    }
    tx.commit()?;
    Ok(batch)
}
impl Journal {
    pub fn batch(&self, after: i64, limits: BatchLimits) -> Result<ExportBatch, StorageError> {
        read(&mut self.hot.reader()?, after, limits)
    }
}
