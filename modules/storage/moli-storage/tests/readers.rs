const UPDATE: &str = "UPDATE catalog SET family = ?1 WHERE id = 1 RETURNING family";
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use moli_storage::{HotStore, Limits};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let path = std::env::temp_dir().join(format!(
            "moli-hot-reader-{}-{}",
            std::process::id(),
            stamp.as_nanos()
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn stopped_and_failed_cursors_reset_before_the_connection_is_reused() {
    use moli_storage::StorageError;
    let fixture = Fixture::new();
    let store = HotStore::open(&fixture.0.join("moli.db"), "UTC", Limits::default()).unwrap();
    let writer = store.writer();
    writer.lock().unwrap().execute_batch(
        "INSERT INTO catalog(id,point,family) VALUES (1,'fixture:a/value','climate'),(2,'fixture:b/value','climate'),(3,'fixture:c/value','climate')"
    ).unwrap();
    let reader = store.reader().unwrap();
    let sql = "SELECT id FROM catalog ORDER BY id";
    let mut visited = Vec::<i64>::new();
    reader
        .query_while(sql, (), |row| {
            visited.push(row.get(0)?);
            Ok(false)
        })
        .unwrap();
    assert_eq!(visited, [1]);
    let all = || {
        reader
            .query_many(sql, (), |row| row.get::<_, i64>(0))
            .unwrap()
    };
    assert_eq!(all(), [1, 2, 3]);
    let result = reader.query_each(sql, (), |_| {
        Err(StorageError::Invalid("synthetic reader failure".into()))
    });
    assert!(
        matches!(result, Err(StorageError::Invalid(message)) if message == "synthetic reader failure")
    );
    assert_eq!(all(), [1, 2, 3]);
    writer
        .lock()
        .unwrap()
        .execute("UPDATE catalog SET family='lighting' WHERE id=3", ())
        .unwrap();
    assert_eq!(
        reader
            .query_row("SELECT family FROM catalog WHERE id=3", (), |row| row
                .get::<_, String>(0))
            .unwrap(),
        "lighting"
    );
}

#[test]
fn an_internal_reader_refuses_a_valid_write_without_changing_stored_data() {
    let fixture = Fixture::new();
    let store = HotStore::open(&fixture.0.join("moli.db"), "UTC", Limits::default()).unwrap();
    let writer = store.writer();
    let id: i64 = writer
        .lock()
        .unwrap()
        .query_row(
            "INSERT INTO catalog(id, point, family) VALUES (1, 'fixture:sensor/state', 'climate') RETURNING id",
            (),
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(id, 1);

    let reader = store.reader().unwrap();
    let read = || {
        reader
            .query_row("SELECT family FROM catalog WHERE id = 1", (), |row| {
                row.get::<_, String>(0)
            })
            .unwrap()
    };
    assert_eq!(read(), "climate");

    // Establish that this exact statement works before using its rejection as
    // evidence: a syntax error must not impersonate a read-only connection.
    let value: String = writer
        .lock()
        .unwrap()
        .query_row(UPDATE, ("lighting",), |row| row.get(0))
        .unwrap();
    assert_eq!(value, "lighting");
    assert_eq!(read(), "lighting");

    let attempted = reader.query_row(UPDATE, ("security",), |row| row.get::<_, String>(0));
    assert!(attempted.is_err(), "the internal reader accepted a write");
    assert_eq!(read(), "lighting", "a rejected write changed stored data");
    let count: i64 = reader
        .query_row("SELECT COUNT(*) FROM catalog", (), |row| row.get(0))
        .unwrap();
    assert_eq!(count, 1);

    let value: String = writer
        .lock()
        .unwrap()
        .query_row(UPDATE, ("climate",), |row| row.get(0))
        .unwrap();
    assert_eq!(value, "climate");
    assert_eq!(read(), "climate");
}
