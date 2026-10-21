use moli_storage::{
    HotStore, Limits, StorageError,
    journal::{self, ArchiveStatus, BatchLimits, Journal},
};
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
const DAY: u64 = 86_400_000;
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Directory(PathBuf);
impl Drop for Directory {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}
fn fixture() -> (Directory, Arc<HotStore>) {
    let dir = Directory(std::env::temp_dir().join(format!(
        "moli-export-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )));
    let hot = HotStore::open(&dir.0.join("moli.db"), "UTC", Limits::default()).unwrap();
    (dir, hot)
}
fn append(hot: &HotStore, count: i64) -> Result<(), StorageError> {
    let writer = hot.writer();
    let mut conn = writer.lock().unwrap();
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT OR IGNORE INTO catalog(id,point,family) VALUES(1,'fixture:sensor/state','states')",
        (),
    )?;
    for _ in 0..count {
        let seq = journal::next_sequence(&tx)?;
        let key = moli_storage::sample_id(1, u64::try_from(seq).unwrap())?;
        tx.execute(
            "INSERT INTO samples(id,point_id,ts,seq,kind,num,txt) VALUES(?1,1,?2,?2,'b',1,NULL)",
            (key, seq),
        )?;
        journal::append_sample(
            &tx,
            seq,
            key,
            journal::Sample {
                point: "fixture:sensor/state",
                ts: u64::try_from(seq).unwrap(),
                kind: "b",
                num: Some(1.0),
                txt: None,
            },
        )?;
    }
    tx.commit()?;
    Ok(())
}
fn count(hot: &HotStore, table: &str) -> i64 {
    hot.reader()
        .unwrap()
        .query_row(&format!("SELECT COUNT(*) FROM {table}"), (), |r| r.get(0))
        .unwrap()
}
fn status(generation: i64, durable_upto: i64, published_upto: i64) -> ArchiveStatus {
    ArchiveStatus {
        generation,
        durable_upto,
        published_upto,
    }
}
#[test]
fn received_is_not_published_and_replay_expiry_is_explicit() {
    let (_dir, hot) = fixture();
    append(&hot, 3).unwrap();
    let journal = Journal::new(hot.clone());
    let first = journal
        .batch(
            0,
            BatchLimits {
                operations: 2,
                ..BatchLimits::default()
            },
        )
        .unwrap();
    assert_eq!((first.first, first.last), (1, 2));
    assert_eq!(std::str::from_utf8(&first.body).unwrap().lines().count(), 2);
    assert!(first.body.ends_with(b"\n"));
    journal.acknowledge(status(7, 3, 0), 1).unwrap();
    assert_eq!(count(&hot, "outbox"), 3);
    assert_eq!(journal.prune_published(8 * DAY, 500).unwrap(), 0);
    journal.acknowledge(status(7, 3, 3), 100).unwrap();
    assert_eq!(count(&hot, "outbox"), 0);
    assert_eq!(count(&hot, "export_journal"), 3);
    assert_eq!(journal.prune_published(7 * DAY + 99, 500).unwrap(), 0);
    assert_eq!(journal.prune_published(7 * DAY + 100, 500).unwrap(), 3);
    assert!(journal.batch(2, BatchLimits::default()).is_err());
    assert!(journal.acknowledge(status(8, 2, 2), 8 * DAY).is_err());
    assert!(journal.acknowledge(status(7, 2, 2), 8 * DAY).is_err());
    assert!(journal.acknowledge(status(7, 4, 4), 8 * DAY).is_err());
}
#[test]
fn a_new_generation_replays_immutable_bytes_after_business_purge_and_renews_retention() {
    let (_dir, hot) = fixture();
    append(&hot, 2).unwrap();
    let journal = Journal::new(hot.clone());
    let original = journal.batch(0, BatchLimits::default()).unwrap().body;
    journal.acknowledge(status(7, 2, 2), 1).unwrap();
    assert_eq!(count(&hot, "outbox"), 0);
    hot.writer()
        .lock()
        .unwrap()
        .execute_batch("DELETE FROM samples")
        .unwrap();
    journal.acknowledge(status(8, 0, 0), 6 * DAY).unwrap();
    assert_eq!(
        journal.batch(0, BatchLimits::default()).unwrap().body,
        original
    );
    assert_eq!(journal.prune_published(8 * DAY, 500).unwrap(), 0);
    journal.acknowledge(status(8, 2, 2), 8 * DAY).unwrap();
    assert_eq!(journal.prune_published(9 * DAY, 500).unwrap(), 0);
    assert_eq!(journal.prune_published(15 * DAY, 500).unwrap(), 2);
}
#[test]
fn a_gap_blocks_export_instead_of_rebuilding_mutable_business_data() {
    let (_dir, hot) = fixture();
    append(&hot, 3).unwrap();
    hot.writer()
        .lock()
        .unwrap()
        .execute_batch("DELETE FROM export_journal WHERE seq=2")
        .unwrap();
    let journal = Journal::new(hot);
    assert!(journal.batch(0, BatchLimits::default()).is_err());
}

#[test]
fn pending_bytes_are_transactional_and_only_publication_releases_the_quota() {
    let (dir, hot) = fixture();
    drop(hot);
    let hot = HotStore::open(
        &dir.0.join("moli.db"),
        "UTC",
        Limits {
            max_pending_bytes: 256,
        },
    )
    .unwrap();
    let journal = Journal::new(hot.clone());
    append(&hot, 1).unwrap();
    let before = journal.stats().unwrap();
    assert!(before.pending_bytes > 0);
    assert_eq!(before.max_bytes, 256);
    assert!(append(&hot, 100).is_err());
    assert_eq!(count(&hot, "samples"), 1);
    assert_eq!(count(&hot, "export_journal"), 1);
    assert_eq!(journal.stats().unwrap().pending_bytes, before.pending_bytes);
    assert_eq!(
        hot.reader()
            .unwrap()
            .query_row("SELECT next_seq FROM meta", (), |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
    journal.acknowledge(status(1, 1, 0), 1).unwrap();
    assert_eq!(journal.stats().unwrap().pending_bytes, before.pending_bytes);
    journal.acknowledge(status(1, 1, 1), 2).unwrap();
    assert_eq!(journal.stats().unwrap().pending_bytes, 0);
    append(&hot, 1).unwrap();
    assert_eq!(count(&hot, "export_journal"), 2);
}
#[test]
fn only_a_fresh_remote_status_marks_redactions_for_a_persistent_alert() {
    let (_dir, hot) = fixture();
    append(&hot, 2).unwrap();
    let journal = Journal::new(hot.clone());
    hot.writer().lock().unwrap().execute_batch("INSERT INTO redactions(seq,point,ts,uncertain,alerted) VALUES(1,'fixture:sensor/state',1,1,0)").unwrap();
    assert_eq!(journal.stats().unwrap().redactions, 0);
    journal.acknowledge(status(1, 2, 0), 1).unwrap();
    assert_eq!(journal.stats().unwrap().redactions, 1);
    assert_eq!(journal.stats().unwrap().uncertain_redactions, 1);
}

#[test]
fn an_empty_small_buffer_does_not_raise_an_eighty_percent_alert() {
    let (dir, hot) = fixture();
    drop(hot);
    let hot = HotStore::open(
        &dir.0.join("moli.db"),
        "UTC",
        Limits {
            max_pending_bytes: 1,
        },
    )
    .unwrap();
    assert!(!Journal::new(hot).stats().unwrap().warning);
}
#[test]
fn batch_byte_limits_are_enforced_without_poisoning_the_next_read() {
    let (_dir, hot) = fixture();
    append(&hot, 3).unwrap();
    let journal = Journal::new(hot);
    assert!(
        journal
            .batch(
                0,
                BatchLimits {
                    operations: 5000,
                    bytes: 1
                }
            )
            .is_err()
    );
    let first = journal
        .batch(
            0,
            BatchLimits {
                operations: 1,
                bytes: 1024,
            },
        )
        .unwrap();
    let exact = journal
        .batch(
            0,
            BatchLimits {
                operations: 5000,
                bytes: first.body.len(),
            },
        )
        .unwrap();
    assert_eq!(exact.last, 1);
    assert_eq!(exact.body, first.body);
    assert_eq!(journal.batch(1, BatchLimits::default()).unwrap().last, 3);
}
