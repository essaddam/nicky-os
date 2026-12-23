//! Shared recent storage and its transactional archive journal.

pub mod archive;
mod executor;
mod export;
pub mod journal;
mod lease;
mod privacy;
mod schema;
mod snapshot;
pub mod sql;
#[cfg(not(feature = "turso"))]
#[path = "absent.rs"]
mod turso;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use jiff::tz::TimeZone;
use ring::rand::{SecureRandom as _, SystemRandom};

use executor::run;

/// Whether this build holds the engine: without it, no file can be opened.
pub const ENGINE: bool = cfg!(feature = "turso");

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("storage I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("Turso database: {0}")]
    Turso(#[from] turso::Error),
    #[error("database value: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("{0}")]
    Invalid(String),
    #[error("unsupported recent schema version {0}")]
    UnsupportedSchema(i64),
    #[error("the requested database row is absent")]
    NoRows,
    #[error("the archive holds operations this file never wrote")]
    ArchiveAhead,
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_pending_bytes: u64,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            max_pending_bytes: 512 * 1024 * 1024,
        }
    }
}

#[derive(Debug)]
pub struct HotStore {
    path: PathBuf,
    database: turso::Database,
    writer: Arc<Mutex<sql::Connection>>,
    lease: Arc<std::fs::File>,
    archive_updates: Mutex<()>,
    diagnostic_reader: Mutex<Option<sql::Connection>>,
    archive_wake: std::sync::OnceLock<Arc<tokio::sync::Notify>>,
}

impl HotStore {
    pub fn open(path: &Path, timezone: &str, limits: Limits) -> Result<Arc<Self>, StorageError> {
        if !(1..=1_u64 << 40).contains(&limits.max_pending_bytes) {
            return Err(StorageError::Invalid("invalid_archive_buffer_limit".into()));
        }
        TimeZone::get(timezone).map_err(|e| StorageError::Invalid(e.to_string()))?;
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::create_dir_all(dir.join("tmp"))?;
        let path = if path.exists() {
            std::fs::canonicalize(path)?
        } else {
            let name = path
                .file_name()
                .ok_or_else(|| StorageError::Invalid("invalid_database_filename".into()))?;
            std::fs::canonicalize(dir)?.join(name)
        };
        let lease = Arc::new(lease::acquire(&path)?);
        let filename = path
            .to_str()
            .ok_or_else(|| StorageError::Invalid("database path is not Unicode".into()))?;
        let mut database = run(turso::Builder::new_local(filename).build())?;
        let mut writer = connect(&database, false, &lease)?;
        initialize(&writer)?;
        export::fence(&writer)?;
        let replacement = privacy::prepare(&path, &mut writer)?;
        let repaired = replacement.is_some();
        if let Some(replacement) = replacement {
            drop(writer);
            drop(database);
            privacy::install(&path, &replacement)?;
            database = run(turso::Builder::new_local(filename).build())?;
            writer = connect(&database, false, &lease)?;
            initialize(&writer)?;
        }
        export::configure(&writer, limits, repaired)?;
        Ok(Arc::new(Self {
            path: path.clone(),
            database,
            writer: Arc::new(Mutex::new(writer)),
            lease,
            archive_updates: Mutex::new(()),
            diagnostic_reader: Mutex::new(None),
            archive_wake: std::sync::OnceLock::new(),
        }))
    }

    pub fn notify_export(&self) {
        if let Some(wake) = self.archive_wake.get() {
            wake.notify_one();
        }
    }
    pub(crate) fn export_wake(&self) -> Arc<tokio::sync::Notify> {
        self.archive_wake
            .get_or_init(|| Arc::new(tokio::sync::Notify::new()))
            .clone()
    }

    pub fn installation(&self) -> Result<String, StorageError> {
        self.reader()?
            .query_row("SELECT installation FROM meta WHERE id = 1", (), |r| {
                r.get(0)
            })
    }

    pub fn reader(&self) -> Result<sql::Connection, StorageError> {
        connect(&self.database, true, &self.lease)
    }

    pub fn writer(&self) -> Arc<Mutex<sql::Connection>> {
        Arc::clone(&self.writer)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

pub fn sample_id(point: u32, at: u64) -> Result<i64, StorageError> {
    if point > schema::POINT_MAX || at > schema::TS_MAX {
        return Err(StorageError::Invalid(
            "sample outside the recent file's key range".into(),
        ));
    }
    i64::try_from((u64::from(point) << 44) + at)
        .map_err(|_| StorageError::Invalid("sample key overflow".into()))
}

pub fn hour_id(meter: u32, at: u64) -> Result<i64, StorageError> {
    if meter > schema::METER_MAX || !at.is_multiple_of(schema::HOUR_MS) || at > i64::MAX as u64 {
        return Err(StorageError::Invalid(
            "energy hour outside the recent file's key range".into(),
        ));
    }
    let key = (at / schema::HOUR_MS)
        .checked_mul(1024)
        .and_then(|v| v.checked_add(u64::from(meter)))
        .ok_or_else(|| StorageError::Invalid("energy key overflow".into()))?;
    i64::try_from(key).map_err(|_| StorageError::Invalid("energy key overflow".into()))
}

fn connect(
    database: &turso::Database,
    read_only: bool,
    lease: &Arc<std::fs::File>,
) -> Result<sql::Connection, StorageError> {
    let raw = database.connect()?;
    run(raw.execute_batch(
        "PRAGMA temp_store = MEMORY; PRAGMA synchronous = FULL; PRAGMA cache_size = -1024;",
    ))?;
    if read_only {
        // Defense for internal readers, not an authorizer for arbitrary agent SQL.
        run(raw.execute_batch("PRAGMA query_only = 1"))?;
    }
    Ok(sql::Connection::new(raw, Arc::clone(lease)))
}

fn initialize(conn: &sql::Connection) -> Result<(), StorageError> {
    let present: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'meta')",
        (),
        |r| r.get(0),
    )?;
    if present {
        let version: i64 =
            conn.query_row("SELECT schema_version FROM meta WHERE id = 1", (), |r| {
                r.get(0)
            })?;
        if version != schema::VERSION {
            return Err(StorageError::UnsupportedSchema(version));
        }
        let (identity, next): (String, i64) = conn.query_row(
            "SELECT installation, next_seq FROM meta WHERE id = 1",
            (),
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if identity.len() != 32
            || !identity
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
            || next < 1
        {
            return Err(StorageError::Invalid(
                "invalid recent storage metadata".into(),
            ));
        }
        // Missing recovery metadata is corruption, never a fresh start.
        let _: i64 = conn.query_row(
            "SELECT replay_floor FROM archive_ack WHERE id = 1",
            (),
            |r| r.get(0),
        )?;
        let _: i64 = conn.query_row("SELECT clean FROM retention_guard WHERE id = 1", (), |r| {
            r.get(0)
        })?;
        return Ok(());
    }
    let tables: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
        (),
        |r| r.get(0),
    )?;
    if tables != 0 {
        return Err(StorageError::Invalid(
            "file does not have the recent storage schema".into(),
        ));
    }
    let mut random = [0_u8; 16];
    SystemRandom::new()
        .fill(&mut random)
        .map_err(|_| StorageError::Invalid("installation entropy unavailable".into()))?;
    let identity = random
        .iter()
        .fold(String::with_capacity(32), |mut text, byte| {
            write!(&mut text, "{byte:02x}").expect("writing an identifier into a String");
            text
        });
    run(conn.inner.execute_batch("BEGIN IMMEDIATE"))?;
    let created = (|| {
        run(conn.inner.execute_batch(schema::CREATE))?;
        run(conn.inner.execute(
            "INSERT INTO meta(id, schema_version, installation, next_seq,privacy_version) VALUES (1, ?1, ?2, 1,?3)",
            (schema::VERSION, identity, moli_core::privacy::VERSION),
        ))?;
        run(conn.inner.execute_batch("INSERT INTO archive_ack VALUES (1, 0, 0, 0, 0, 0); INSERT INTO retention_guard VALUES (1, 0, 0, 1); COMMIT"))?;
        Ok(())
    })();
    if created.is_err() {
        let _ = run(conn.inner.execute_batch("ROLLBACK"));
    }
    created
}
