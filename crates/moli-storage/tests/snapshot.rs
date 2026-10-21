use moli_storage::{HotStore, Limits};
use std::sync::atomic::{AtomicU64, Ordering};
static NEXT: AtomicU64 = AtomicU64::new(0);

#[test]
fn a_live_snapshot_contains_a_complete_identity_and_business_state_without_overwriting() {
    let dir = std::env::temp_dir().join(format!(
        "moli-recent-snapshot-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let hot = HotStore::open(&dir.join("moli.db"), "UTC", Limits::default()).unwrap();
    let writer = hot.writer();
    writer
        .lock()
        .unwrap()
        .execute(
            "INSERT INTO catalog(id,point,family) VALUES(1,'fixture:sensor/reading','climate')",
            (),
        )
        .unwrap();
    let target = dir.join("backup.db");
    hot.snapshot(&target).unwrap();
    writer
        .lock()
        .unwrap()
        .execute(
            "INSERT INTO catalog(id,point,family) VALUES(2,'fixture:second/reading','climate')",
            (),
        )
        .unwrap();
    let snapshot =
        rusqlite::Connection::open_with_flags(&target, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    let identity: String = snapshot
        .query_row("SELECT installation FROM meta WHERE id=1", [], |row| {
            row.get(0)
        })
        .unwrap();
    let count: i64 = snapshot
        .query_row("SELECT COUNT(*) FROM catalog", [], |row| row.get(0))
        .unwrap();
    assert_eq!(identity, hot.installation().unwrap());
    assert_eq!(count, 1);
    assert!(hot.snapshot(&target).is_err());
    assert_eq!(
        snapshot
            .query_row::<i64, _, _>("SELECT COUNT(*) FROM catalog", [], |row| row.get(0))
            .unwrap(),
        1
    );
    drop(snapshot);
    drop(writer);
    drop(hot);
    std::fs::remove_dir_all(dir).unwrap();
}
