use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use moli_core::{PointId, Value};
use moli_history::Store;
use moli_storage::{HotStore, Limits};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "moli-hot-history-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn hot(&self) -> Arc<HotStore> {
        HotStore::open(&self.0.join("moli.db"), "UTC", Limits::default()).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

fn value_and_collision_contract(store: &Store) {
    let long_text = "é".repeat(5_000);
    let rows = [
        ("fixture:sensor/enabled".into(), Value::Bool(true), 1_000),
        ("fixture:sensor/reading".into(), Value::Float(0.25), 1_000),
        (
            "fixture:sensor/description".into(),
            Value::from(long_text.as_str()),
            1_000,
        ),
        ("fixture:sensor/missing".into(), Value::Null, 1_000),
        ("fixture:appliance/mode".into(), Value::EnumCode(0), 1_000),
        (
            "fixture:appliance/program".into(),
            Value::EnumCode(255),
            1_000,
        ),
    ];
    store.insert(&rows, false).unwrap();
    for (point, value, at) in rows {
        let series = store.series(point.as_str(), 0, 2_000, 100).unwrap();
        assert_eq!(series.total, 1);
        assert_eq!(series.raw, vec![(at, value)]);
    }

    let point = PointId::from("fixture:remote/button");
    let press = (point.clone(), Value::from("pressed"), 1_000);
    store.insert(&vec![press; 17], false).unwrap();
    // Restatements skip a collision even when the value differs.
    store
        .insert(&[(point.clone(), Value::from("released"), 1_000)], true)
        .unwrap();
    let series = store.series(point.as_str(), 0, 2_000, 100).unwrap();
    assert_eq!(series.total, 16);
    assert_eq!(
        series.raw,
        (1_000..1_016)
            .map(|at| (at, Value::from("pressed")))
            .collect::<Vec<_>>()
    );
}

#[test]
fn sqlite_control_keeps_values_and_same_millisecond_changes() {
    let fixture = Fixture::new();
    let store = Store::open(&fixture.0.join("history.db")).unwrap();
    value_and_collision_contract(&store);
}

#[test]
fn turso_keeps_the_same_values_and_collision_contract() {
    let fixture = Fixture::new();
    let hot = fixture.hot();
    let store = Store::open_hot(Arc::clone(&hot)).unwrap();
    value_and_collision_contract(&store);
    let reader = hot.reader().unwrap();
    for table in ["samples", "outbox", "export_journal"] {
        let count: i64 = reader
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), (), |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(
            count, 22,
            "a skipped collision consumed an export operation"
        );
    }
    let next: i64 = reader
        .query_row("SELECT next_seq FROM meta WHERE id=1", (), |row| row.get(0))
        .unwrap();
    assert_eq!(next, 23);
    let payload: String = reader
        .query_row(
            "SELECT payload FROM export_journal WHERE seq=3",
            (),
            |row| row.get(0),
        )
        .unwrap();
    let payload: serde_json::Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(payload["txt"], "é".repeat(moli_core::MAX_TEXT));
}

#[test]
fn a_value_that_can_never_be_exported_is_skipped_alone() {
    let fixture = Fixture::new();
    let hot = fixture.hot();
    let store = Store::open_hot(Arc::clone(&hot)).unwrap();
    let kept = PointId::from("fixture:sensor/reading");
    let odd = PointId::from("fixture:sensor/ratio");
    let endless = PointId::from(format!("fixture:sensor/{}", "x".repeat(300)));
    let rows = [
        (kept.clone(), Value::Float(0.25), 1_000),
        (odd.clone(), Value::Float(f64::NAN), 1_000),
        (odd, Value::Float(f64::INFINITY), 1_001),
        (endless, Value::Bool(true), 1_002),
        (kept.clone(), Value::Float(0.5), 2_000),
    ];
    store.insert(&rows, false).unwrap();
    let series = store.series(kept.as_str(), 0, 3_000, 100).unwrap();
    assert_eq!(
        series.raw,
        [(1_000, Value::Float(0.25)), (2_000, Value::Float(0.5))]
    );
    assert_eq!(store.points().unwrap().len(), 1, "nothing is left of them");
    assert!(
        !store.suspended().unwrap(),
        "nor is the retention suspended"
    );
    let exported: i64 = hot
        .reader()
        .unwrap()
        .query_row("SELECT COUNT(*) FROM export_journal", (), |row| row.get(0))
        .unwrap();
    assert_eq!(exported, 2);
}

#[test]
fn a_sample_and_its_export_are_committed_together_or_not_at_all() {
    let fixture = Fixture::new();
    let hot = fixture.hot();
    let store = Store::open_hot(Arc::clone(&hot)).unwrap();
    let point = PointId::from("fixture:sensor/reading");
    assert!(
        store
            .insert(
                &[
                    (point.clone(), Value::Float(0.25), 1_000),
                    (point.clone(), Value::Float(0.5), 1_u64 << 44),
                ],
                false,
            )
            .is_err(),
        "an invalid row must roll back the whole history batch"
    );
    assert_eq!(
        store.series(point.as_str(), 0, 2_000, 100).unwrap().total,
        0
    );
    let reader = hot.reader().unwrap();
    for table in ["catalog", "samples", "outbox", "export_journal"] {
        let count: i64 = reader
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), (), |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 0, "failed history batch left rows in {table}");
    }
    let next: i64 = reader
        .query_row("SELECT next_seq FROM meta WHERE id = 1", (), |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(next, 1);

    store
        .insert(&[(point.clone(), Value::Float(0.25), 1_000)], false)
        .unwrap();
    let payload: String = reader
        .query_row(
            "SELECT payload FROM export_journal WHERE seq = 1",
            (),
            |row| row.get(0),
        )
        .unwrap();
    let payload: serde_json::Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(payload["type"], "sample");
    assert_eq!(payload["seq"], 1);
    assert_eq!(payload["point"], point.as_str());
    assert_eq!(payload["ts"], 1_000);
    assert_eq!(payload["num"], 0.25);
    let pending: i64 = reader
        .query_row("SELECT COUNT(*) FROM outbox WHERE seq = 1", (), |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(pending, 1);
    assert_eq!(
        store.series(point.as_str(), 0, 2_000, 100).unwrap().total,
        1
    );
}

#[test]
fn private_keypad_values_never_enter_turso_or_its_export_journal() {
    let fixture = Fixture::new();
    let hot = fixture.hot();
    let store = Store::open_hot(Arc::clone(&hot)).unwrap();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let code = format!("0{stamp}");
    store
        .insert(
            &[
                (
                    "fixture:panel/action_code".into(),
                    Value::from(code.as_str()),
                    1_000,
                ),
                (
                    "fixture:panel/settings.pin".into(),
                    Value::from(code.as_str()),
                    1_000,
                ),
                (
                    "fixture:panel/action".into(),
                    Value::from(format!(r#"{{"pin":"{code}","tail":}}"#).as_str()),
                    1_000,
                ),
                ("fixture:panel/battery".into(), Value::Int(81), 1_000),
            ],
            false,
        )
        .unwrap();
    let reader = hot.reader().unwrap();
    for table in ["catalog", "samples", "outbox", "export_journal"] {
        let count: i64 = reader
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), (), |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 1, "private input reached a public storage table");
    }
    let text: String = reader
        .query_row("SELECT payload FROM export_journal", (), |row| row.get(0))
        .unwrap();
    assert!(
        !text.contains(&code),
        "private input reached the export payload"
    );
    assert_eq!(
        store
            .series("fixture:panel/battery", 0, 2_000, 10)
            .unwrap()
            .raw,
        vec![(1_000, Value::Int(81))]
    );
}

#[test]
fn streamed_buckets_keep_mixed_values_and_non_numeric_truncation_equal_to_sqlite() {
    let directory = Fixture::new();
    let sqlite = Store::open(&directory.0.join("history.db")).unwrap();
    let hot = directory.hot();
    let turso = Store::open_hot(hot).unwrap();
    for text_only in [false, true] {
        let point = if text_only {
            "fixture:mixed/text"
        } else {
            "fixture:mixed/value"
        };
        let rows = (0..600)
            .map(|index| {
                let value = if text_only {
                    Value::from("state")
                } else {
                    match index % 4 {
                        0 => Value::Null,
                        1 => Value::Bool(true),
                        2 => Value::Float(f64::from(index) / 10.0),
                        _ => Value::from("state"),
                    }
                };
                (
                    PointId::from(point),
                    value,
                    u64::try_from(index).unwrap() + 1,
                )
            })
            .collect::<Vec<_>>();
        for chunk in rows.chunks(500) {
            sqlite.insert(chunk, false).unwrap();
            turso.insert(chunk, false).unwrap();
        }
        let a = sqlite.series(point, 123, 487, 37).unwrap();
        let b = turso.series(point, 123, 487, 37).unwrap();
        assert_eq!(
            (a.total, a.before, a.first, a.last, a.raw, a.truncated),
            (b.total, b.before, b.first, b.last, b.raw, b.truncated)
        );
        assert_eq!(a.buckets.len(), b.buckets.len());
        for (a, b) in a.buckets.iter().zip(&b.buckets) {
            assert_eq!((a.ts, a.min, a.max, a.count), (b.ts, b.min, b.max, b.count));
            assert!((a.avg - b.avg).abs() < 1e-10);
        }
    }
}
