use std::fs::OpenOptions;
use std::sync::atomic::{AtomicU64, Ordering};

use moli_storage::{HotStore, Limits};
use rustix::fs::{FlockOperation, flock};

static NEXT: AtomicU64 = AtomicU64::new(0);

#[test]
fn escaped_connections_keep_the_process_lease_until_their_last_drop() {
    // Releasing the lease with HotStore while a caller still owns a connection
    // could let a replacement race that caller's old database handle.
    let dir = std::env::temp_dir().join(format!(
        "moli-hot-lifetime-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let hot = HotStore::open(&dir.join("moli.db"), "UTC", Limits::default()).unwrap();
    let writer = hot.writer();
    let reader = hot.reader().unwrap();
    let probe = OpenOptions::new()
        .read(true)
        .write(true)
        .open(dir.join("moli.db.moli-writer-lease"))
        .unwrap();
    let held = || flock(&probe, FlockOperation::NonBlockingLockExclusive).is_err();
    assert!(held());
    drop(hot);
    assert!(held(), "writer and reader outlived their process lease");
    drop(writer);
    assert!(held(), "reader outlived its process lease");
    drop(reader);
    flock(&probe, FlockOperation::NonBlockingLockExclusive).unwrap();
    drop(probe);
    std::fs::remove_dir_all(dir).unwrap();
}
