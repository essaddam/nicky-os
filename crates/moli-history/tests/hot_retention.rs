//! The same public history/retention contract on both engines.
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use moli_core::{PointId, Value};
use moli_history::{Cut, Floors, Store};
use moli_storage::{HotStore, Limits};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    store: Store,
    hot: Option<Arc<HotStore>>,
    // Declared last: remove only after both database owners have been dropped.
    _directory: Directory,
}

struct Directory(PathBuf);

impl Drop for Directory {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

impl Fixture {
    fn new(turso: bool) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "moli-hot-retention-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let hot =
            turso.then(|| HotStore::open(&dir.join("moli.db"), "UTC", Limits::default()).unwrap());
        let store = hot.as_ref().map_or_else(
            || Store::open(&dir.join("history.db")).unwrap(),
            |hot| Store::open_hot(Arc::clone(hot)).unwrap(),
        );
        Self {
            store,
            hot,
            _directory: Directory(dir),
        }
    }

    fn published(&self, seq: i64) {
        if let Some(hot) = &self.hot {
            hot.writer()
                .lock()
                .unwrap()
                .execute(
                    "UPDATE archive_ack SET durable_upto=?1,published_upto=?1 WHERE id=1",
                    (seq,),
                )
                .unwrap();
        }
    }

    fn cut(&self, point: &str, anchor: u64, floor: u32) -> Cut {
        Cut {
            id: self
                .store
                .points()
                .unwrap()
                .into_iter()
                .find(|(_, p)| p == point)
                .unwrap()
                .0,
            oldest: 0,
            anchor,
            max: u64::MAX,
            floor,
            generation: 0,
        }
    }
}

fn point() -> PointId {
    PointId::from("fixture:sensor/value")
}

#[test]
fn first_row_floors_are_set_once_and_existing_floors_only_rise() {
    for turso in [false, true] {
        let fixture = Fixture::new(turso);
        let store = &fixture.store;
        store.set_up_floors(30, 1).unwrap();
        let floors = |p: &str| Floors {
            first: if p.ends_with("/a") { 7 } else { 90 },
            certain: 1,
        };
        store
            .record(
                &[("fixture:sensor/a".into(), Value::Int(1), 1)],
                false,
                Some(&floors),
            )
            .unwrap();
        store
            .record(
                &[
                    ("fixture:sensor/b".into(), Value::Int(1), 1),
                    ("fixture:sensor/a".into(), Value::Int(2), 2),
                ],
                false,
                Some(&floors),
            )
            .unwrap();
        let mut got: Vec<_> = store.floors().unwrap().unwrap().into_values().collect();
        got.sort_unstable();
        assert_eq!(got, [7, 90]);
    }
}

#[test]
fn anchor_numeric_buckets_and_truncated_text_keep_the_sqlite_result() {
    for turso in [false, true] {
        let fixture = Fixture::new(turso);
        let store = &fixture.store;
        store
            .insert(
                &[
                    (point(), Value::Int(10), 0),
                    (point(), Value::Int(20), 1_000),
                    (point(), Value::Null, 2_000),
                    (point(), Value::Int(40), 3_000),
                ],
                false,
            )
            .unwrap();
        let series = store.series(point().as_str(), 1_000, 4_000, 1).unwrap();
        assert_eq!(series.total, 3);
        assert_eq!(series.before, Some((0, Value::Int(10))));
        assert_eq!(series.buckets.len(), 1);
        let bucket = &series.buckets[0];
        assert_eq!(
            (bucket.ts, bucket.avg, bucket.min, bucket.max, bucket.count),
            (1_000, 30.0, 20.0, 40.0, 2)
        );
        store
            .insert(
                &[
                    ("fixture:sensor/text".into(), Value::from("a"), 0),
                    ("fixture:sensor/text".into(), Value::from("b"), 1),
                    ("fixture:sensor/text".into(), Value::from("c"), 2),
                    ("fixture:sensor/text".into(), Value::from("d"), 3),
                ],
                false,
            )
            .unwrap();
        let series = store.series("fixture:sensor/text", 0, 10, 2).unwrap();
        assert!(series.truncated);
        assert_eq!(series.total, 4);
        assert_eq!(series.raw, [(2, Value::from("c")), (3, Value::from("d"))]);
    }
}

#[test]
fn a_floor_raised_between_lots_stops_the_remaining_deletion() {
    for turso in [false, true] {
        let fixture = Fixture::new(turso);
        let store = &fixture.store;
        store.set_up_floors(30, 1).unwrap();
        let rows: Vec<_> = (0..=20).map(|at| (point(), Value::Int(1), at)).collect();
        store
            .record(
                &rows,
                false,
                Some(&|_| Floors {
                    first: 30,
                    certain: 30,
                }),
            )
            .unwrap();
        fixture.published(21);
        let cut = fixture.cut(point().as_str(), 20, 30);
        let deleted = store
            .prune(&[cut], 5, || store.raise_floors(&[(cut.id, 90)]).unwrap())
            .unwrap();
        assert_eq!(deleted, 5);
        assert_eq!(
            store.series(point().as_str(), 0, 100, 100).unwrap().total,
            16
        );
        assert_eq!(store.prune(&[cut], 5, || {}).unwrap(), 0);
    }
}

#[test]
fn suspension_between_lots_stops_the_remaining_deletion() {
    for turso in [false, true] {
        let fixture = Fixture::new(turso);
        let store = &fixture.store;
        store.set_up_floors(30, 1).unwrap();
        store
            .insert(
                &(0..=20)
                    .map(|at| (point(), Value::Int(1), at))
                    .collect::<Vec<_>>(),
                false,
            )
            .unwrap();
        fixture.published(21);
        let cut = fixture.cut(point().as_str(), 20, 30);
        assert_eq!(
            store
                .prune(&[cut], 5, || store.suspend(1, 1).unwrap())
                .unwrap(),
            5
        );
        assert!(store.suspended().unwrap());
        assert_eq!(
            store.series(point().as_str(), 0, 100, 100).unwrap().total,
            16
        );
    }
}

#[test]
fn an_unpublished_archived_sample_cannot_be_purged() {
    let fixture = Fixture::new(true);
    fixture
        .store
        .insert(
            &[
                (point(), Value::Int(1), 1),
                (point(), Value::Int(2), 2),
                (point(), Value::Int(3), 3),
            ],
            false,
        )
        .unwrap();
    let cut = fixture.cut(point().as_str(), 3, u32::MAX);
    assert_eq!(fixture.store.prune(&[cut], 1, || {}).unwrap(), 0);
    fixture.published(1);
    assert_eq!(fixture.store.prune(&[cut], 1, || {}).unwrap(), 1);
    assert_eq!(
        fixture
            .store
            .series(point().as_str(), 0, 10, 10)
            .unwrap()
            .raw,
        [(2, Value::Int(2)), (3, Value::Int(3))]
    );
}
