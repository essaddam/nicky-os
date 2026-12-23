use crate::{Limits, StorageError, sql::Connection};

pub(crate) fn configure(
    conn: &Connection,
    limits: Limits,
    repaired: bool,
) -> Result<(), StorageError> {
    if !(1..=1_u64 << 40).contains(&limits.max_pending_bytes) {
        return Err(StorageError::Invalid("invalid_archive_buffer_limit".into()));
    }
    let columns: Vec<String> =
        conn.query_many("PRAGMA table_info(export_journal)", (), |r| r.get(1))?;
    if !columns.iter().any(|column| column == "queued_at") {
        conn.execute_batch(
            "ALTER TABLE export_journal ADD COLUMN queued_at INTEGER NOT NULL DEFAULT 0",
        )?;
    }
    conn.execute_batch("CREATE TABLE IF NOT EXISTS export_budget(id INTEGER PRIMARY KEY CHECK(id=1),max_bytes INTEGER NOT NULL,pending_bytes INTEGER NOT NULL CHECK(pending_bytes>=0)) STRICT;
    CREATE TABLE IF NOT EXISTS archive_pending(id INTEGER PRIMARY KEY CHECK(id=1),phase INTEGER NOT NULL,cursor INTEGER NOT NULL,published INTEGER NOT NULL,last_seq INTEGER NOT NULL,at INTEGER NOT NULL) STRICT;")?;
    let known: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM export_budget WHERE id=1)",
        (),
        |r| r.get(0),
    )?;
    if !known {
        conn.execute("INSERT OR IGNORE INTO export_budget(id,max_bytes,pending_bytes) SELECT 1,?1,COALESCE(SUM(length(CAST(payload AS BLOB))+1),0) FROM export_journal WHERE seq>(SELECT published_upto FROM archive_ack WHERE id=1)",(i64::try_from(limits.max_pending_bytes).map_err(|_|StorageError::Invalid("invalid_archive_buffer_limit".into()))?,))?;
    }
    conn.execute(
        "UPDATE export_budget SET max_bytes=?1 WHERE id=1",
        (i64::try_from(limits.max_pending_bytes)
            .map_err(|_| StorageError::Invalid("invalid_archive_buffer_limit".into()))?,),
    )?;
    if repaired {
        let published: i64 = conn.query_row(
            "SELECT published_upto FROM archive_ack WHERE id=1",
            (),
            |r| r.get(0),
        )?;
        recount(conn, published)?;
    }
    Ok(())
}
pub(crate) fn reserve(conn: &Connection, bytes: usize) -> Result<(), StorageError> {
    let bytes =
        i64::try_from(bytes).map_err(|_| StorageError::Invalid("archive_buffer_full".into()))?;
    if conn.execute("UPDATE export_budget SET pending_bytes=pending_bytes+?1 WHERE id=1 AND pending_bytes<=max_bytes-?1",(bytes,))?!=1{return Err(StorageError::Invalid("archive_buffer_full".into()));}
    Ok(())
}
/// What the rows after `from`, published up to `to`, no longer hold back.
pub(super) fn release(conn: &Connection, from: i64, to: i64) -> Result<(), StorageError> {
    conn.execute("UPDATE export_budget SET pending_bytes=MAX(0,pending_bytes-(SELECT COALESCE(SUM(length(CAST(payload AS BLOB))+1),0) FROM export_journal WHERE seq>?1 AND seq<=?2)) WHERE id=1",(from,to))?;
    Ok(())
}
pub(super) fn recount(conn: &Connection, published: i64) -> Result<(), StorageError> {
    conn.execute("UPDATE export_budget SET pending_bytes=(SELECT COALESCE(SUM(length(CAST(payload AS BLOB))+1),0) FROM export_journal WHERE seq>?1) WHERE id=1",(published,))?;
    Ok(())
}
