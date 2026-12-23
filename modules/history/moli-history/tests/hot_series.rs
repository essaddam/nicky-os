use std::sync::Arc;

use moli_core::{PointId, Value};
use moli_history::Store;
use moli_storage::{HotStore, Limits};

struct Fixture {
    sqlite: Store,
    turso: Store,
    _directory: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let sqlite = Store::open(&directory.path().join("history.db")).unwrap();
        let hot =
            HotStore::open(&directory.path().join("moli.db"), "UTC", Limits::default()).unwrap();
        let turso = Store::open_hot(Arc::clone(&hot)).unwrap();
        Self {
            sqlite,
            turso,
            _directory: directory,
        }
    }

    fn insert(&self, point: &str, values: &[Value], start: u64, step: u64) {
        let rows = values
            .iter()
            .enumerate()
            .map(|(index, value)| {
                (
                    PointId::from(point),
                    value.clone(),
                    start + u64::try_from(index).unwrap() * step,
                )
            })
            .collect::<Vec<_>>();
        self.sqlite.insert(&rows, false).unwrap();
        self.turso.insert(&rows, false).unwrap();
    }

    fn same_series(&self, point: &str, from: u64, to: u64, max: usize) {
        let expected = self.sqlite.series(point, from, to, max).unwrap();
        let actual = self.turso.series(point, from, to, max).unwrap();
        assert_eq!(
            serde_json::to_value(actual).unwrap(),
            serde_json::to_value(expected).unwrap(),
            "point={point}, range={from}..={to}, max={max}"
        );
    }
}

#[test]
fn complete_series_preserve_types_bounds_and_totals_for_every_null_position() {
    let fixture = Fixture::new();
    let numeric = (0..8)
        .map(|value| Value::Int(value * 3))
        .collect::<Vec<_>>();
    let mut cases = vec![
        numeric.clone(),
        (0..8)
            .map(|value| Value::Float(f64::from(value) / 4.0))
            .collect(),
        (0..8).map(|value| Value::Bool(value % 2 == 0)).collect(),
        (0..8)
            .map(|value| Value::from(format!("event-{value}").as_str()))
            .collect(),
        vec![Value::Null; 8],
    ];
    for index in 0..8 {
        let mut mixed = numeric.clone();
        mixed[index] = Value::Null;
        cases.push(mixed);
        let mut sparse = vec![Value::from("unavailable"); 8];
        sparse[index] = Value::Int(9);
        cases.push(sparse);
    }
    for (index, values) in cases.iter().enumerate() {
        let point = format!("fixture:series-{index}/value");
        fixture.insert(&point, values, 0, 10);
        for (from, to, max) in [
            (0, 70, 3),
            (10, 60, 2),
            (10, 60, 6),
            (10, 60, 5),
            (11, 59, 0),
            (25, 25, 1),
            (80, 90, 3),
            (70, 40, 3),
        ] {
            fixture.same_series(&point, from, to, max);
        }
    }
    fixture.same_series("fixture:absent/value", 0, 100, 2);
}

#[test]
fn numeric_buckets_continue_across_a_null_without_losing_total_or_edges() {
    let fixture = Fixture::new();
    let point = "fixture:mixed/value";
    fixture.insert(
        point,
        &[
            Value::Int(1),
            Value::Int(3),
            Value::Null,
            Value::Int(9),
            Value::Int(11),
        ],
        0,
        10,
    );
    let series = fixture.turso.series(point, 0, 59, 2).unwrap();
    assert_eq!(series.total, 5);
    assert!(series.raw.is_empty());
    assert!(!series.truncated);
    assert_eq!(series.first, Some((0, Value::Int(1))));
    assert_eq!(series.last, Some((40, Value::Int(11))));
    assert_eq!(
        series
            .buckets
            .iter()
            .map(|bucket| (bucket.ts, bucket.avg, bucket.min, bucket.max, bucket.count))
            .collect::<Vec<_>>(),
        [(0, 2.0, 1.0, 3.0, 2), (30, 10.0, 9.0, 11.0, 2)]
    );
    fixture.same_series(point, 0, 59, 2);
}

#[test]
fn a_final_null_at_the_last_supported_timestamp_does_not_create_a_tail() {
    let fixture = Fixture::new();
    let last = (1_u64 << 44) - 1;
    let point = "fixture:last/value";
    fixture.insert(
        point,
        &[Value::Int(1), Value::Int(2), Value::Int(3), Value::Null],
        last - 3,
        1,
    );
    for max in [0, 1, 3, 4, usize::MAX] {
        fixture.same_series(point, last - 4, last, max);
        fixture.same_series(point, last - 4, u64::MAX, max);
    }
}

#[test]
fn enum_codes_stay_categorical_on_both_backends() {
    let fixture = Fixture::new();
    let mode = "fixture:appliance/mode";
    let codes = (0..20).map(Value::EnumCode).collect::<Vec<_>>();
    fixture.insert(mode, &codes, 100, 1);
    let mixed = "fixture:appliance/mixed";
    fixture.insert(
        mixed,
        &[Value::Float(2.0), Value::EnumCode(255), Value::Float(4.0)],
        1,
        1,
    );
    // Both answers serialize a code as a bare number: compare typed values.
    for store in [&fixture.sqlite, &fixture.turso] {
        let categorical = store.series(mode, 101, 1_000, 5).unwrap();
        assert_eq!(categorical.before, Some((100, Value::EnumCode(0))));
        assert_eq!(categorical.first, Some((101, Value::EnumCode(1))));
        assert_eq!(categorical.last, Some((119, Value::EnumCode(19))));
        assert!(categorical.buckets.is_empty());
        assert!(categorical.truncated);
        assert_eq!(
            categorical.raw,
            (15..20)
                .map(|code| (100 + u64::from(code), Value::EnumCode(code)))
                .collect::<Vec<_>>()
        );
        let bucketed = store.series(mixed, 0, 1_000, 1).unwrap();
        assert_eq!(bucketed.total, 3);
        assert_eq!(bucketed.buckets.len(), 1);
        assert_eq!(bucketed.buckets[0].avg, 3.0);
        assert_eq!(bucketed.buckets[0].max, 4.0);
        assert_eq!(bucketed.buckets[0].count, 2);
    }
    for max in [0, 1, 5, 19, 20, 200] {
        fixture.same_series(mode, 0, 1_000, max);
        fixture.same_series(mixed, 0, 1_000, max);
    }
}
