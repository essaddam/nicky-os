use super::*;
use moli_core::PointId;
use moli_storage::{HotStore, Limits, StorageError};
use std::sync::{Arc, mpsc};
use std::time::Duration;

const POINT: &str = "fixture:concurrent/value";

struct Fixture {
    store: Store,
    hot: Arc<HotStore>,
    _directory: tempfile::TempDir,
}
impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let hot =
            HotStore::open(&directory.path().join("moli.db"), "UTC", Limits::default()).unwrap();
        let store = Store::open(Arc::clone(&hot)).unwrap();
        let point = PointId::from(POINT);
        store
            .insert(
                &[
                    (point.clone(), Value::Int(10), 10),
                    (point.clone(), Value::Null, 20),
                    (point.clone(), Value::Int(30), 30),
                    (point, Value::Int(40), 40),
                ],
                false,
            )
            .unwrap();
        Self {
            store,
            hot,
            _directory: directory,
        }
    }

    fn read_while_writer_commits(&self, relocate: bool) -> Series {
        let writer = self.hot.writer();
        let (start_tx, start_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            // Timeouts only bound a hung test; channel order defines the cut.
            start_rx.recv_timeout(Duration::from_secs(3)).unwrap();
            let committed = (|| -> Result<(i64, i64), StorageError> {
                let mut conn = lock(&writer);
                let tx = conn.transaction()?;
                let before = tx.query_row("SELECT COUNT(*) FROM samples", (), |row| row.get(0))?;
                if relocate {
                    // This fixture relocates two rows in one real writer
                    // transaction. Both committed states contain four rows.
                    let id: u32 =
                        tx.query_row("SELECT id FROM catalog WHERE point=?1", (POINT,), |row| {
                            row.get(0)
                        })?;
                    for (old, new) in [(10, 50), (20, 60)] {
                        assert_eq!(
                            tx.execute(
                                "UPDATE samples SET id=?1,ts=?2 WHERE id=?3",
                                (
                                    moli_storage::sample_id(id, new)?,
                                    i64::try_from(new).unwrap(),
                                    moli_storage::sample_id(id, old)?
                                )
                            )?,
                            1
                        );
                    }
                }
                let after = tx.query_row("SELECT COUNT(*) FROM samples", (), |row| row.get(0))?;
                tx.commit()?;
                Ok((before, after))
            })();
            done_tx
                .send(committed.map_err(|error| error.to_string()))
                .unwrap();
        });
        let read = self.store.series_after_count(POINT, 0, 100, 1, || {
            // The exact count cursor has been reset. Commit before the
            // reader asks for edges and values, without changing its snapshot.
            start_tx.send(()).unwrap();
            let committed = done_rx
                .recv_timeout(Duration::from_secs(3))
                .map_err(|_| HistoryError::Internal("writer_did_not_commit_during_read".into()))?
                .map_err(HistoryError::Internal)?;
            assert_eq!(committed, (4, 4));
            Ok(())
        });
        worker.join().unwrap();
        let series = read.expect("writer must commit before the reader reads edges and values");
        let current = self.store.series(POINT, 0, 100, 1).unwrap();
        assert_eq!(current.total, 4);
        assert_eq!(
            current.first.as_ref().unwrap().0,
            if relocate { 30 } else { 10 }
        );
        assert_eq!(
            current.last.as_ref().unwrap().0,
            if relocate { 60 } else { 40 }
        );
        eprintln!(
            "relocate={relocate}; committed counts=4/4; reader total={}; current total={}",
            series.total, current.total
        );
        series
    }
}

#[test]
fn c2_series_001_unchanged_writer_control_keeps_four_rows() {
    let fixture = Fixture::new();
    let series = fixture.read_while_writer_commits(false);
    assert_eq!(series.total, 4);
    assert_eq!(series.first, Some((10, Value::Int(10))));
    assert_eq!(series.last, Some((40, Value::Int(40))));
}

#[test]
fn c2_series_001_relocating_writer_never_invents_a_six_row_state() {
    let fixture = Fixture::new();
    let series = fixture.read_while_writer_commits(true);
    assert_eq!(
        series.total, 4,
        "every committed state contains exactly four rows"
    );
    assert_eq!(series.first, Some((10, Value::Int(10))));
    assert_eq!(series.last, Some((40, Value::Int(40))));
    assert_eq!(
        series.buckets,
        vec![Bucket {
            ts: 10,
            avg: 80.0 / 3.0,
            min: 10.0,
            max: 40.0,
            count: 3,
        }]
    );
    assert_eq!(
        series
            .buckets
            .iter()
            .map(|bucket| bucket.count)
            .sum::<u64>(),
        3
    );
}

#[test]
fn c2_series_001_snapshot_closes_on_success_early_return_and_callback_error() {
    let fixture = Fixture::new();
    let autocommit = || lock(&fixture.store.reader).is_autocommit().unwrap();
    for (point, from, to, max) in [
        (POINT, 0, 100, 1),
        (POINT, 0, 100, 100),
        ("fixture:missing/value", 0, 100, 1),
        (POINT, 100, 0, 1),
        (POINT, 1_u64 << 44, u64::MAX, 1),
    ] {
        fixture.store.series(point, from, to, max).unwrap();
        assert!(
            autocommit(),
            "read transaction leaked after {point} {from}..={to}"
        );
    }
    let failed = fixture.store.series_after_count(POINT, 0, 100, 1, || {
        Err(HistoryError::Internal("synthetic_count_failure".into()))
    });
    assert!(
        matches!(failed, Err(HistoryError::Internal(message)) if message == "synthetic_count_failure")
    );
    assert!(autocommit());
    assert_eq!(fixture.store.series(POINT, 0, 100, 1).unwrap().total, 4);
    assert!(autocommit());
}

#[test]
fn c2_series_001_sql_failure_releases_the_reader_snapshot() {
    let fixture = Fixture::new();
    fixture
        .hot
        .writer()
        .lock()
        .unwrap()
        .execute_batch("DROP TABLE samples")
        .unwrap();
    assert!(fixture.store.series(POINT, 0, 100, 1).is_err());
    assert!(lock(&fixture.store.reader).is_autocommit().unwrap());
    assert_eq!(fixture.store.points().unwrap().len(), 1);
    assert_eq!(
        fixture
            .hot
            .writer()
            .lock()
            .unwrap()
            .execute(
                "UPDATE catalog SET family='lighting' WHERE point=?1",
                (POINT,),
            )
            .unwrap(),
        1
    );
}
