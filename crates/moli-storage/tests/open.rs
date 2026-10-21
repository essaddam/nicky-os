use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use moli_storage::{HotStore, Limits, hour_id, sample_id};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "moli-hot-open-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> PathBuf {
        self.0.join("moli.db")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn installation_identity_is_random_stable_and_separate_from_a_path() {
    let first = Fixture::new();
    let second = Fixture::new();
    let identity = {
        let store = HotStore::open(&first.path(), "UTC", Limits::default()).unwrap();
        let identity = store.installation().unwrap();
        assert_eq!(identity.len(), 32);
        assert!(
            identity
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
        assert_ne!(identity, "00000000000000000000000000000000");
        identity
    };
    let reopened = HotStore::open(&first.path(), "UTC", Limits::default()).unwrap();
    assert_eq!(reopened.installation().unwrap(), identity);
    let other = HotStore::open(&second.path(), "UTC", Limits::default()).unwrap();
    assert_ne!(other.installation().unwrap(), identity);
}

#[test]
fn a_future_schema_is_refused_without_rewriting_its_version() {
    let fixture = Fixture::new();
    let sqlite = rusqlite::Connection::open(fixture.path()).unwrap();
    sqlite
        .execute_batch(
            "CREATE TABLE meta(id INTEGER PRIMARY KEY, schema_version INTEGER,
          installation TEXT, next_seq INTEGER, first_energy_hour INTEGER) STRICT;
         INSERT INTO meta VALUES(1, 999, '00000000000000000000000000000001', 1, NULL);",
        )
        .unwrap();
    drop(sqlite);
    let error = HotStore::open(&fixture.path(), "UTC", Limits::default()).unwrap_err();
    assert!(
        error.to_string().contains("999"),
        "future version must be identified: {error}"
    );
    let sqlite = rusqlite::Connection::open(fixture.path()).unwrap();
    let version: i64 = sqlite
        .query_row("SELECT schema_version FROM meta", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, 999);
}

#[test]
fn calculated_keys_are_exact_and_reject_values_outside_the_file_format() {
    let ts_max = (1_u64 << 44) - 1;
    assert_eq!(sample_id(0, 0).unwrap(), 0);
    assert_eq!(sample_id(1, 7).unwrap(), (1_i64 << 44) + 7);
    assert_eq!(sample_id(524_287, ts_max).unwrap(), i64::MAX);
    assert!(sample_id(524_288, 0).is_err());
    assert!(sample_id(0, ts_max + 1).is_err());
    assert_eq!(hour_id(0, 0).unwrap(), 0);
    assert_eq!(hour_id(1023, 3_600_000).unwrap(), 2047);
    assert!(hour_id(1024, 0).is_err());
    assert!(hour_id(0, 1).is_err());
    assert!(hour_id(0, u64::MAX).is_err());
}

#[test]
fn new_connections_use_memory_for_temporary_tables_and_full_durability() {
    let fixture = Fixture::new();
    let store = HotStore::open(&fixture.path(), "UTC", Limits::default()).unwrap();
    let reader = store.reader().unwrap();
    assert_eq!(
        reader
            .query_row("PRAGMA temp_store", (), |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
    assert_eq!(
        reader
            .query_row("PRAGMA synchronous", (), |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
    assert!(fixture.0.join("tmp").is_dir());
}
