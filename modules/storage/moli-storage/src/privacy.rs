//! Versioned privacy repair. Source markers remain old until atomic replacement.
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use moli_core::privacy;

use crate::journal::Operation;
use crate::sql::Connection;
#[cfg(not(feature = "turso"))]
use crate::turso;
use crate::{StorageError, connect, executor::run, sample_id};

const CHUNK: usize = 128;
const TS_MAX: u64 = (1_u64 << 44) - 1;

fn invalid(code: &str) -> StorageError {
    StorageError::Invalid(code.into())
}

fn columns(conn: &Connection, table: &str) -> Result<Vec<String>, StorageError> {
    conn.query_many(&format!("PRAGMA table_info({table})"), (), |row| row.get(1))
}

fn version(conn: &Connection) -> Result<i64, StorageError> {
    let meta = columns(conn, "meta")?;
    if !meta.iter().any(|name| name == "privacy_version") {
        conn.execute_batch(
            "ALTER TABLE meta ADD COLUMN privacy_version INTEGER NOT NULL DEFAULT 0",
        )?;
    }
    conn.query_row("SELECT privacy_version FROM meta WHERE id=1", (), |row| {
        row.get(0)
    })
}

pub(crate) fn prepare(path: &Path, conn: &mut Connection) -> Result<Option<PathBuf>, StorageError> {
    let previous = version(conn)?;
    if !(0..=privacy::VERSION).contains(&previous) {
        return Err(invalid("unsupported_privacy_revision"));
    }
    if previous == privacy::VERSION {
        // Missing recovery metadata is not a fresh installation.
        conn.query_many(
            "SELECT seq,point,ts,uncertain,alerted FROM redactions LIMIT 0",
            (),
            |_| Ok(()),
        )?;
        conn.query_many("SELECT truncated FROM export_journal LIMIT 0", (), |_| {
            Ok(())
        })?;
        return Ok(None);
    }
    if !columns(conn, "export_journal")?
        .iter()
        .any(|name| name == "truncated")
    {
        // Old metadata cannot prove a long value was complete.
        conn.execute_batch(
            "ALTER TABLE export_journal ADD COLUMN truncated INTEGER NOT NULL DEFAULT 1",
        )?;
    }
    conn.execute_batch("CREATE TABLE IF NOT EXISTS redactions(seq INTEGER PRIMARY KEY,point TEXT NOT NULL,ts INTEGER NOT NULL,uncertain INTEGER NOT NULL,alerted INTEGER NOT NULL DEFAULT 0) STRICT")?;
    let tx = conn.transaction()?;
    remove_private_points(&tx)?;
    remove_private_text(&tx)?;
    redact_journal(&tx)?;
    // Deliberately leave the source's privacy_version unchanged: a crash
    // after this commit must still rebuild the freed pages on the next start.
    tx.commit()?;

    let mut name = path.as_os_str().to_owned();
    name.push(".privacy.tmp");
    let target = PathBuf::from(name);
    discard(&target)?;
    discard_sidecars(&target)?;
    let filename = target
        .to_str()
        .ok_or_else(|| invalid("invalid_database_filename"))?;
    conn.execute_batch(&format!("VACUUM INTO '{}'", filename.replace('\'', "''")))?;
    let database = run(turso::Builder::new_local(filename).build())?;
    let clean = connect(&database, false, &conn.lease)?;
    clean.execute(
        "UPDATE meta SET privacy_version=?1 WHERE id=1",
        (privacy::VERSION,),
    )?;
    checkpoint(&clean)?;
    drop(clean);
    drop(database);
    discard_sidecars(&target)?;
    File::open(&target)?.sync_all()?;
    checkpoint(conn)?;
    Ok(Some(target))
}

pub(crate) fn install(path: &Path, replacement: &Path) -> Result<(), StorageError> {
    // Source checkpoint completed before its final handles were dropped.
    discard_sidecars(path)?;
    fs::rename(replacement, path)?;
    File::open(path.parent().unwrap_or_else(|| Path::new(".")))?.sync_all()?;
    Ok(())
}

fn checkpoint(conn: &Connection) -> Result<(), StorageError> {
    let busy: i64 = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", (), |row| row.get(0))?;
    if busy != 0 {
        return Err(invalid("privacy_checkpoint_busy"));
    }
    Ok(())
}

fn discard(path: &Path) -> Result<(), StorageError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn discard_sidecars(path: &Path) -> Result<(), StorageError> {
    for suffix in ["-wal", "-shm"] {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        discard(Path::new(&name))?;
    }
    Ok(())
}

fn mark(
    conn: &Connection,
    seq: i64,
    point: &str,
    ts: i64,
    uncertain: bool,
) -> Result<(), StorageError> {
    conn.execute("INSERT INTO redactions(seq,point,ts,uncertain,alerted) VALUES (?1,?2,?3,?4,0) ON CONFLICT(seq) DO UPDATE SET uncertain=MIN(redactions.uncertain,excluded.uncertain)",
        (seq, point, ts, i64::from(u8::from(uncertain))))?;
    Ok(())
}

fn remove_private_points(conn: &Connection) -> Result<(), StorageError> {
    let mut next = 0_i64;
    loop {
        let points: Vec<(i64, String)> = conn.query_many(
            "SELECT id,point FROM catalog WHERE id>=?1 ORDER BY id LIMIT ?2",
            (next, i64::try_from(CHUNK).expect("bounded privacy chunk")),
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        if points.is_empty() {
            break;
        }
        for (id, point) in &points {
            if !privacy::code_point(point) {
                continue;
            }
            let point_id = u32::try_from(*id).map_err(|_| invalid("invalid_recent_point_id"))?;
            let mut low = sample_id(point_id, 0)?;
            let high = sample_id(point_id, TS_MAX)?;
            loop {
                let rows: Vec<(i64, i64, i64)> = conn.query_many(
                    "SELECT id,seq,ts FROM samples WHERE id BETWEEN ?1 AND ?2 ORDER BY id LIMIT ?3",
                    (
                        low,
                        high,
                        i64::try_from(CHUNK).expect("bounded privacy chunk"),
                    ),
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )?;
                if rows.is_empty() {
                    break;
                }
                for (key, seq, ts) in &rows {
                    mark(conn, *seq, point, *ts, false)?;
                    conn.execute("DELETE FROM samples WHERE id=?1", (*key,))?;
                }
                let Some(after) = rows.last().unwrap().0.checked_add(1) else {
                    break;
                };
                low = after;
            }
            conn.execute("DELETE FROM retention_consent WHERE point_id=?1", (*id,))?;
            conn.execute("DELETE FROM retention WHERE point_id=?1", (*id,))?;
            conn.execute("DELETE FROM catalog WHERE id=?1", (*id,))?;
        }
        let Some(after) = points.last().unwrap().0.checked_add(1) else {
            break;
        };
        next = after;
    }
    Ok(())
}

fn remove_private_text(conn: &Connection) -> Result<(), StorageError> {
    let mut next = 0_i64;
    loop {
        let rows: Vec<(i64,i64,i64,i64,String)> = conn.query_many(
            "SELECT s.id,s.seq,s.ts,octet_length(s.txt),c.point FROM samples s JOIN catalog c ON c.id=s.point_id WHERE s.kind='t' AND s.id>=?1 ORDER BY s.id LIMIT ?2",
            (next, i64::try_from(CHUNK).expect("bounded privacy chunk")), |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?)),
        )?;
        if rows.is_empty() {
            break;
        }
        for (id, seq, ts, bytes, point) in &rows {
            if *bytes > i64::try_from(privacy::MAX_JSON_TEXT_BYTES).expect("bounded private text") {
                return Err(invalid("privacy_text_too_large"));
            }
            let text: String =
                conn.query_row("SELECT txt FROM samples WHERE id=?1", (*id,), |row| {
                    row.get(0)
                })?;
            if privacy::private_text(&text) {
                mark(conn, *seq, point, *ts, false)?;
                conn.execute("DELETE FROM samples WHERE id=?1", (*id,))?;
            }
        }
        let Some(after) = rows.last().unwrap().0.checked_add(1) else {
            break;
        };
        next = after;
    }
    Ok(())
}

fn source_exists(conn: &Connection, point: &str, ts: i64, seq: i64) -> Result<bool, StorageError> {
    let ids: Vec<i64> =
        conn.query_many("SELECT id FROM catalog WHERE point=?1", (point,), |row| {
            row.get(0)
        })?;
    let Some(id) = ids.first() else {
        return Ok(false);
    };
    let Ok(point_id) = u32::try_from(*id) else {
        return Ok(false);
    };
    let Ok(at) = u64::try_from(ts) else {
        return Ok(false);
    };
    let Ok(key) = sample_id(point_id, at) else {
        return Ok(false);
    };
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM samples WHERE id=?1 AND seq=?2)",
        (key, seq),
        |row| row.get(0),
    )
}

fn redact_journal(conn: &Connection) -> Result<(), StorageError> {
    let mut next = 1_i64;
    loop {
        let rows: Vec<(i64,bool,i64)> = conn.query_many(
            "SELECT seq,truncated,octet_length(payload) FROM export_journal WHERE seq>=?1 ORDER BY seq LIMIT ?2",
            (next, i64::try_from(CHUNK).expect("bounded privacy chunk")), |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?)),
        )?;
        if rows.is_empty() {
            break;
        }
        for (seq, truncated, bytes) in &rows {
            if *bytes > i64::try_from(privacy::MAX_JSON_TEXT_BYTES).expect("bounded private text") {
                return Err(invalid("privacy_operation_too_large"));
            }
            let text: String = conn.query_row(
                "SELECT payload FROM export_journal WHERE seq=?1",
                (*seq,),
                |row| row.get(0),
            )?;
            let mut operation: Operation =
                serde_json::from_str(&text).map_err(|_| invalid("corrupt_export_operation"))?;
            if operation.seq() != *seq {
                return Err(invalid("corrupt_export_sequence"));
            }
            if let Operation::Sample {
                point,
                ts,
                kind,
                num,
                txt,
                ..
            } = &mut operation
            {
                let known: bool = conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM redactions WHERE seq=?1)",
                    (*seq,),
                    |row| row.get(0),
                )?;
                let private = known
                    || privacy::code_point(point)
                    || (!*truncated && txt.as_deref().is_some_and(privacy::private_text));
                let uncertain = !private
                    && *truncated
                    && kind.as_str() == "t"
                    && !source_exists(conn, point, *ts, *seq)?;
                if private || uncertain {
                    mark(conn, *seq, point, *ts, uncertain)?;
                    *kind = "z".into();
                    *num = None;
                    *txt = None;
                    operation.validate()?;
                    let replacement = serde_json::to_string(&operation)
                        .map_err(|_| invalid("redaction_encoding_failed"))?;
                    conn.execute(
                        "UPDATE export_journal SET payload=?2,truncated=0 WHERE seq=?1",
                        (*seq, replacement),
                    )?;
                } else {
                    operation.validate()?;
                }
            } else {
                operation.validate()?;
            }
        }
        let Some(after) = rows.last().unwrap().0.checked_add(1) else {
            break;
        };
        next = after;
    }
    Ok(())
}
