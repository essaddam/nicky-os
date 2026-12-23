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
/// The client always asks where the archive stands before it sends anything.
fn answered(hot: &Arc<HotStore>) -> Journal {
    let journal = Journal::new(hot.clone());
    journal.acknowledge(status(1, 0, 0), 0).unwrap();
    journal
}
fn reopen(dir: &Directory) -> Arc<HotStore> {
    HotStore::open(&dir.0.join("moli.db"), "UTC", Limits::default()).unwrap()
}
#[test]
fn received_is_not_published_and_replay_expiry_is_explicit() {
    let (_dir, hot) = fixture();
    append(&hot, 3).unwrap();
    let journal = answered(&hot);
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
/// Nothing was acknowledged: everything is still owed to the archive.
fn assert_nothing_acknowledged(hot: &Arc<HotStore>, operations: i64) {
    assert_eq!(count(hot, "outbox"), operations);
    let kept: i64 = hot
        .reader()
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM export_journal WHERE published_at IS NULL",
            (),
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(kept, operations);
    let stats = Journal::new(hot.clone()).stats().unwrap();
    assert_eq!(stats.status, status(1, 0, 0));
}
#[test]
fn a_copy_put_back_never_takes_its_archives_later_operations_for_its_own() {
    let (dir, hot) = fixture();
    append(&hot, 2).unwrap();
    drop(answered(&hot));
    drop(hot);
    // This file comes back from a backup, or with the snapshot of a volume,
    // while the archive went on to 4 with the one it replaces. The house
    // records on, and even restarts, before it reaches that archive.
    for _ in 0..2 {
        append(&reopen(&dir), 2).unwrap();
    }
    let hot = reopen(&dir);
    let journal = Journal::new(hot.clone());
    for at in 1..=2 {
        assert!(matches!(
            journal.acknowledge(status(1, 4, 4), at),
            Err(StorageError::ArchiveAhead)
        ));
    }
    assert_nothing_acknowledged(&hot, 6);
    // Restored too, the archive stops where this copy did: the export resumes.
    journal.acknowledge(status(2, 2, 2), 4).unwrap();
    assert_eq!(count(&hot, "outbox"), 4);
    let next = journal.batch(2, BatchLimits::default()).unwrap();
    assert_eq!((next.first, next.last), (3, 6));
    journal.acknowledge(status(2, 6, 6), 5).unwrap();
    assert_eq!(count(&hot, "outbox"), 0);
}
#[test]
fn an_archive_fed_by_another_copy_stays_refused_after_this_one_catches_up() {
    let (_dir, hot) = fixture();
    append(&hot, 2).unwrap();
    let journal = answered(&hot);
    assert!(matches!(
        journal.acknowledge(status(1, 4, 4), 1),
        Err(StorageError::ArchiveAhead)
    ));
    append(&hot, 4).unwrap();
    assert!(matches!(
        journal.acknowledge(status(1, 4, 4), 2),
        Err(StorageError::ArchiveAhead)
    ));
    assert_nothing_acknowledged(&hot, 6);
}
#[test]
fn a_new_archive_gets_everything_however_long_the_export_was_stopped() {
    let (_dir, hot) = fixture();
    append(&hot, 2).unwrap();
    let journal = answered(&hot);
    journal.acknowledge(status(1, 2, 2), 1).unwrap();
    assert!(matches!(
        journal.acknowledge(status(1, 4, 4), 2),
        Err(StorageError::ArchiveAhead)
    ));
    // Moli ran on for weeks, and purged nothing on the word of that archive.
    journal.keep_time(30 * DAY).unwrap();
    assert_eq!(journal.stats().unwrap().replay_floor, 0);
    journal.acknowledge(status(9, 0, 0), 30 * DAY).unwrap();
    assert_eq!(journal.prune_published(30 * DAY, 500).unwrap(), 0);
    let again = journal.batch(0, BatchLimits::default()).unwrap();
    assert_eq!((again.first, again.last), (1, 2));
}
#[test]
fn what_the_archive_received_before_a_power_cut_is_still_this_files_own() {
    let (dir, hot) = fixture();
    append(&hot, 3).unwrap();
    // Sent, received, and the reply lost with the power.
    drop(answered(&hot));
    drop(hot);
    let hot = reopen(&dir);
    append(&hot, 2).unwrap();
    let journal = Journal::new(hot.clone());
    journal.acknowledge(status(1, 3, 3), 2).unwrap();
    journal.acknowledge(status(1, 5, 5), 3).unwrap();
    assert_eq!(count(&hot, "outbox"), 0);
}
#[test]
fn an_answer_costs_what_it_adds_and_the_same_answer_costs_nothing() {
    let (_dir, hot) = fixture();
    let journal = answered(&hot);
    append(&hot, 6).unwrap();
    let left = |after: i64| -> u64 {
        let bytes = journal.batch(after, BatchLimits::default()).unwrap().body;
        bytes.len() as u64
    };
    let whole = journal.stats().unwrap().pending_bytes;
    assert_eq!(whole, left(0), "the quota counts the very bytes sent");
    for (published, at) in [(2, 10), (3, 20), (5, 30)] {
        journal.acknowledge(status(1, 6, published), at).unwrap();
        assert_eq!(journal.stats().unwrap().pending_bytes, left(published));
    }
    // Rows are dated by the answer that published them, never by a later one.
    let dated: Vec<Option<i64>> = hot
        .reader()
        .unwrap()
        .query_many(
            "SELECT published_at FROM export_journal ORDER BY seq",
            (),
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        dated,
        [Some(10), Some(10), Some(20), Some(30), Some(30), None]
    );
    let answered_at = || -> i64 {
        hot.reader()
            .unwrap()
            .query_row("SELECT at FROM archive_ack", (), |r| r.get(0))
            .unwrap()
    };
    journal.acknowledge(status(1, 6, 5), 40).unwrap();
    assert_eq!(answered_at(), 30, "the same answer writes nothing");
    // Another archive starts over: everything still here is owed to it.
    journal.acknowledge(status(2, 1, 0), 50).unwrap();
    assert_eq!(journal.stats().unwrap().pending_bytes, whole);
}
#[test]
fn a_row_dated_in_the_future_is_never_purged_on_the_word_of_the_next_ones() {
    let (_dir, hot) = fixture();
    let journal = answered(&hot);
    append(&hot, 5).unwrap();
    journal.acknowledge(status(1, 2, 2), 100 * DAY).unwrap();
    journal.acknowledge(status(1, 5, 5), DAY).unwrap();
    assert_eq!(journal.prune_published(60 * DAY, 500).unwrap(), 0);
    assert_eq!(journal.prune_published(106 * DAY, 500).unwrap(), 0);
    assert_eq!(journal.prune_published(107 * DAY, 500).unwrap(), 5);
    assert_eq!(journal.stats().unwrap().replay_floor, 5);
}
#[test]
fn a_new_generation_replays_immutable_bytes_after_business_purge_and_renews_retention() {
    let (_dir, hot) = fixture();
    append(&hot, 2).unwrap();
    let journal = answered(&hot);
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
    let journal = answered(&hot);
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
    let (dir, hot) = fixture();
    append(&hot, 2).unwrap();
    // As the privacy repair does while the file opens.
    let redact = |hot: &HotStore, seq: i64| {
        hot.writer()
            .lock()
            .unwrap()
            .execute(
                "INSERT INTO redactions(seq,point,ts,uncertain,alerted) VALUES(?1,'fixture:sensor/state',1,1,0)",
                (seq,),
            )
            .unwrap();
    };
    redact(&hot, 1);
    let journal = answered(&hot);
    assert_eq!(journal.stats().unwrap().redactions, 0);
    journal.acknowledge(status(1, 2, 0), 1).unwrap();
    assert_eq!(journal.stats().unwrap().redactions, 1);
    assert_eq!(journal.stats().unwrap().uncertain_redactions, 1);
    drop(journal);
    drop(hot);
    // Found at a later opening, in what the archive holds already: its first
    // answer alerts, though it is the same as before.
    let hot = reopen(&dir);
    redact(&hot, 2);
    let journal = Journal::new(hot);
    assert_eq!(journal.stats().unwrap().redactions, 1);
    journal.acknowledge(status(1, 2, 0), 2).unwrap();
    assert_eq!(journal.stats().unwrap().redactions, 2);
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

/// The text itself is checked: how exactly a reader takes `n.0` depends on
/// how it was built, an integer without a decimal part does not.
#[test]
fn a_whole_number_keeps_every_digit_in_the_journal() {
    let (_dir, hot) = fixture();
    let numbers: [(&str, f64, &str); 7] = [
        ("i", 1_801_439_850_948_199.0, "1801439850948199"),
        ("i", -9_007_199_254_740_991.0, "-9007199254740991"),
        ("i", 1_152_921_504_606_846_976.0, "1152921504606846976"),
        ("i", 0.0, "0"),
        // `i64::MAX` in the scalar column: past the integers, still whole.
        ("i", 9_223_372_036_854_775_808.0, "9.223372036854776e+18"),
        ("f", 7.0, "7.0"),
        ("e", 7.0, "7.0"),
    ];
    let writer = hot.writer();
    let mut conn = writer.lock().unwrap();
    for (at, (kind, value, _)) in (1..).zip(numbers) {
        let tx = conn.transaction().unwrap();
        let seq = journal::next_sequence(&tx).unwrap();
        journal::append_sample(
            &tx,
            seq,
            at,
            journal::Sample {
                point: "fixture:meter/index",
                ts: 1,
                kind,
                num: Some(value),
                txt: None,
            },
        )
        .unwrap();
        tx.commit().unwrap();
    }
    drop(conn);
    let batch = answered(&hot).batch(0, BatchLimits::default()).unwrap();
    let body = String::from_utf8(batch.body).unwrap();
    assert_eq!(body.lines().count(), numbers.len());
    for (line, (kind, _, digits)) in body.lines().zip(numbers) {
        assert!(
            line.contains(&format!("\"kind\":\"{kind}\",\"num\":{digits},")),
            "{line}"
        );
    }
}

#[test]
fn an_enum_code_is_one_exported_byte_and_anything_else_rolls_back() {
    let (_dir, hot) = fixture();
    let export = |num: Option<f64>, txt: Option<&str>| -> Result<(), StorageError> {
        let writer = hot.writer();
        let mut conn = writer.lock().unwrap();
        let tx = conn.transaction()?;
        let seq = journal::next_sequence(&tx)?;
        journal::append_sample(
            &tx,
            seq,
            seq,
            journal::Sample {
                point: "fixture:appliance/mode",
                ts: 1,
                kind: "e",
                num,
                txt,
            },
        )?;
        tx.commit()?;
        Ok(())
    };
    for code in [0.0, 7.0, 255.0] {
        export(Some(code), None).unwrap();
    }
    for (num, txt) in [
        (Some(-1.0), None),
        (Some(256.0), None),
        (Some(1.5), None),
        (None, None),
        (None, Some("7")),
        (Some(7.0), Some("7")),
    ] {
        assert!(export(num, txt).is_err(), "{num:?} {txt:?}");
    }
    let body = Journal::new(hot.clone())
        .batch(0, BatchLimits::default())
        .unwrap()
        .body;
    let sent: Vec<serde_json::Value> = body
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| serde_json::from_slice(line).unwrap())
        .collect();
    assert_eq!(
        sent.iter()
            .map(|operation| (operation["seq"].as_i64(), operation["num"].as_f64()))
            .collect::<Vec<_>>(),
        [
            (Some(1), Some(0.0)),
            (Some(2), Some(7.0)),
            (Some(3), Some(255.0))
        ]
    );
    assert!(sent.iter().all(|operation| operation["kind"] == "e"));
}
