//! The recent file format (ADR D13). Every table has a rowid.

pub(crate) const VERSION: i64 = 1;
pub(crate) const TS_MAX: u64 = (1_u64 << 44) - 1;
pub(crate) const POINT_MAX: u32 = 524_287;
pub(crate) const METER_MAX: u32 = 1_023;
pub(crate) const HOUR_MS: u64 = 3_600_000;

/// Holds a row from each opening until the archive proves this file is not a
/// copy older than itself.
pub(crate) const FENCE: &str = "CREATE TABLE IF NOT EXISTS archive_fence(id INTEGER PRIMARY KEY CHECK(id=1),last_seq INTEGER NOT NULL CHECK(last_seq>=0)) STRICT;";

pub(crate) const CREATE: &str = "
CREATE TABLE IF NOT EXISTS meta (
    id                INTEGER PRIMARY KEY CHECK (id = 1),
    schema_version    INTEGER NOT NULL,
    installation      TEXT NOT NULL,
    next_seq          INTEGER NOT NULL,
    first_energy_hour INTEGER,
    privacy_version   INTEGER NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS catalog (
    id       INTEGER PRIMARY KEY CHECK (id BETWEEN 0 AND 524287),
    point    TEXT NOT NULL UNIQUE,
    family   TEXT NOT NULL,
    unit     TEXT,
    hot_days INTEGER
) STRICT;
CREATE TABLE IF NOT EXISTS samples (
    id       INTEGER PRIMARY KEY CHECK (id = (point_id << 44) + ts),
    point_id INTEGER NOT NULL CHECK (point_id BETWEEN 0 AND 524287),
    ts       INTEGER NOT NULL CHECK (ts BETWEEN 0 AND 17592186044415),
    seq      INTEGER NOT NULL,
    kind     TEXT NOT NULL,
    num      REAL,
    txt      TEXT
) STRICT;
CREATE TABLE IF NOT EXISTS meter_state (
    id             INTEGER PRIMARY KEY CHECK (id BETWEEN 0 AND 1023),
    meter          TEXT NOT NULL UNIQUE,
    last_kwh       REAL,
    last_ts        INTEGER,
    first_ts       INTEGER,
    imported_until INTEGER
) STRICT;
CREATE TABLE IF NOT EXISTS energy_hour (
    id       INTEGER PRIMARY KEY CHECK (id = (hour / 3600000) * 1024 + meter_id),
    meter_id INTEGER NOT NULL,
    hour     INTEGER NOT NULL CHECK (hour % 3600000 = 0),
    kwh      REAL NOT NULL,
    cost     REAL,
    seq      INTEGER NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS energy_total (
    id       INTEGER PRIMARY KEY,
    span     TEXT NOT NULL CHECK (span IN ('day', 'month')),
    start    INTEGER NOT NULL,
    meter_id INTEGER NOT NULL,
    kwh      REAL NOT NULL,
    cost     REAL
) STRICT;
CREATE UNIQUE INDEX IF NOT EXISTS energy_total_key ON energy_total(span, start, meter_id);
CREATE TABLE IF NOT EXISTS outbox (
    seq  INTEGER PRIMARY KEY,
    kind INTEGER NOT NULL,
    ref  INTEGER NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS export_journal (
    seq          INTEGER PRIMARY KEY,
    payload      TEXT NOT NULL,
    published_at INTEGER,
    queued_at    INTEGER NOT NULL DEFAULT 0,
    truncated    INTEGER NOT NULL DEFAULT 0 CHECK (truncated IN (0, 1))
) STRICT;
CREATE TABLE IF NOT EXISTS redactions (
    seq       INTEGER PRIMARY KEY,
    point     TEXT NOT NULL,
    ts        INTEGER NOT NULL,
    uncertain INTEGER NOT NULL CHECK (uncertain IN (0, 1)),
    alerted   INTEGER NOT NULL DEFAULT 0 CHECK (alerted IN (0, 1))
) STRICT;
CREATE TABLE IF NOT EXISTS archive_ack (
    id             INTEGER PRIMARY KEY CHECK (id = 1),
    durable_upto   INTEGER NOT NULL,
    published_upto INTEGER NOT NULL,
    generation     INTEGER NOT NULL,
    at             INTEGER NOT NULL,
    replay_floor   INTEGER NOT NULL DEFAULT 0 CHECK (replay_floor >= 0)
) STRICT;
CREATE TABLE IF NOT EXISTS retention (
    point_id INTEGER PRIMARY KEY,
    days     INTEGER NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS retention_log (
    at     INTEGER NOT NULL,
    kind   TEXT NOT NULL,
    who    TEXT,
    points INTEGER NOT NULL,
    rows   INTEGER NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS retention_guard (
    id         INTEGER PRIMARY KEY CHECK (id = 1),
    generation INTEGER NOT NULL,
    suspended  INTEGER NOT NULL,
    clean      INTEGER NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS retention_consent (
    point_id   INTEGER PRIMARY KEY,
    generation INTEGER NOT NULL
) STRICT;
CREATE VIEW IF NOT EXISTS points AS SELECT id, point FROM catalog;
";
