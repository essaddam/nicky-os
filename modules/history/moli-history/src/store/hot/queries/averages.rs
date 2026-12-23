//! Regression and characterization through both public Store facades.
use crate::{Series, Store};
use moli_core::{PointId, Value};
use moli_storage::{HotStore, Limits};
use std::sync::Arc;

const POINT: &str = "fixture:average/value";

struct Fixture {
    recent: Store,
    sqlite: Store,
    hot: Arc<HotStore>,
    directory: tempfile::TempDir,
}

impl Fixture {
    fn new(values: &[(u64, Value)]) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let hot =
            HotStore::open(&directory.path().join("moli.db"), "UTC", Limits::default()).unwrap();
        let recent = Store::open_hot(Arc::clone(&hot)).unwrap();
        let sqlite = Store::open(&directory.path().join("history.db")).unwrap();
        let rows: Vec<_> = values
            .iter()
            .map(|(ts, value)| (PointId::from(POINT), value.clone(), *ts))
            .collect();
        recent.insert(&rows, false).unwrap();
        sqlite.insert(&rows, false).unwrap();
        Self {
            recent,
            sqlite,
            hot,
            directory,
        }
    }

    fn floats(numbers: &[f64]) -> Self {
        Self::new(
            &numbers
                .iter()
                .copied()
                .enumerate()
                .map(|(index, value)| (u64::try_from(index).unwrap(), Value::Float(value)))
                .collect::<Vec<_>>(),
        )
    }

    fn compare(&self, from: u64, to: u64, max: usize) -> (Series, Series) {
        let expected = self.sqlite.series(POINT, from, to, max).unwrap();
        let actual = self.recent.series(POINT, from, to, max).unwrap();
        compare(&expected, &actual);
        (expected, actual)
    }
}

fn compare(expected: &Series, actual: &Series) {
    assert_eq!(expected.buckets.len(), actual.buckets.len());
    let mut normalized = actual.clone();
    for (reference, bucket) in expected.buckets.iter().zip(&mut normalized.buckets) {
        let equal = (reference.avg.is_infinite()
            && reference.avg.to_bits() == bucket.avg.to_bits())
            || (reference.avg.is_finite()
                && bucket.avg.is_finite()
                && (reference.avg - bucket.avg).abs() <= 1e-9_f64.max(1e-10 * reference.avg.abs()));
        assert!(
            equal,
            "SQLite AVG {}, Turso AVG {}",
            reference.avg, bucket.avg
        );
        bucket.avg = reference.avg;
    }
    // Only AVG has the established tolerance. All other serialized fields,
    // including raw value variants and ts/min/max/count, remain exact.
    assert_eq!(
        serde_json::to_value(expected).unwrap(),
        serde_json::to_value(normalized).unwrap()
    );
}

#[test]
fn c2_avg_cancellation_preserves_a_small_integer_term() {
    let fixture = Fixture::floats(&[1e16, 1.0, -1e16]);
    let reference = fixture.sqlite.series(POINT, 0, 100, 1).unwrap();
    assert_eq!(reference.buckets[0].avg, 1.0 / 3.0);
    fixture.compare(0, 100, 1);
}

#[test]
fn c2_avg_cancellation_preserves_a_small_decimal_term() {
    let fixture = Fixture::floats(&[1e14, 0.1, -1e14]);
    let reference = fixture.sqlite.series(POINT, 0, 100, 1).unwrap();
    assert_eq!(reference.buckets[0].avg, 0.1 / 3.0);
    fixture.compare(0, 100, 1);
}

#[test]
fn c2_avg_ordinary_witness_and_reference_identity() {
    let fixture = Fixture::floats(&[1.0, 2.0, 3.0]);
    let (expected, _) = fixture.compare(0, 100, 1);
    assert_eq!(expected.buckets[0].avg, 2.0);
    let connection =
        rusqlite::Connection::open(fixture.directory.path().join("history.db")).unwrap();
    let identity: (String, String) = connection
        .query_row("SELECT sqlite_version(),sqlite_source_id()", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .unwrap();
    eprintln!("Moli SQLite reference: {identity:?}");
    let storage_class: String = connection
        .query_row("SELECT DISTINCT typeof(num) FROM samples", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(storage_class, "real");
    assert_eq!(
        fixture
            .hot
            .reader()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM samples", (), |row| row
                .get::<_, i64>(0))
            .unwrap(),
        3
    );
}

#[test]
fn c2_avg_signs_and_orders_match_sqlite_for_ill_conditioned_inputs() {
    for numbers in [
        [1e16, 1.0, -1e16],
        [1e14, 0.1, -1e14],
        [1e-300, -1e-300, 1e-310],
    ] {
        for order in [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ] {
            for sign in [1.0, -1.0] {
                let sequence = order.map(|index| numbers[index] * sign);
                let fixture = Fixture::floats(&sequence);
                for maximum in [0, 1, 2, usize::MAX] {
                    fixture.compare(0, 100, maximum);
                }
            }
        }
    }
}

#[test]
fn c2_avg_resets_compensation_at_every_bucket_and_preserves_other_fields() {
    let fixture = Fixture::new(&[
        (0, Value::Text("anchor".into())),
        (10, Value::Float(1e16)),
        (11, Value::Float(1.0)),
        (12, Value::Null),
        (13, Value::Float(-1e16)),
        (14, Value::Text("public".into())),
        (60, Value::Float(1e14)),
        (61, Value::Float(0.1)),
        (62, Value::Float(-1e14)),
        (110, Value::Bool(true)),
        (111, Value::Bool(false)),
    ]);
    for maximum in [0, 1, 2, 3, usize::MAX] {
        for (from, to) in [
            (10, 109),
            (10, 110),
            (10, 111),
            (11, 62),
            (60, 62),
            (62, 60),
            (0, 0),
        ] {
            fixture.compare(from, to, maximum);
        }
    }
    let (expected, actual) = fixture.compare(10, 110, 2);
    assert_eq!(actual.before, Some((0, Value::Text("anchor".into()))));
    assert_eq!(actual.total, 9);
    assert_eq!(
        actual
            .buckets
            .iter()
            .map(|bucket| bucket.count)
            .sum::<u64>(),
        7
    );
    assert_eq!(expected.buckets.len(), 3);
}

#[test]
fn c2_avg_large_integer_values_use_the_same_real_storage_contract() {
    let fixture = Fixture::new(&[
        (0, Value::Int(i64::MAX)),
        (1, Value::Int(1)),
        (2, Value::Int(-i64::MAX)),
    ]);
    fixture.compare(0, 100, 1);
    fixture.compare(0, 100, usize::MAX);
    let connection =
        rusqlite::Connection::open(fixture.directory.path().join("history.db")).unwrap();
    let nonreal: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM samples WHERE typeof(num)<>'real'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(nonreal, 0);
}

#[test]
fn c2_avg_characterizes_real_subnormals_signed_zero_and_finite_overflow() {
    // Erratum: the old 1e-300 witness was normal, not subnormal.
    let subnormal = f64::from_bits(1);
    assert!(subnormal > 0.0 && subnormal < f64::MIN_POSITIVE);
    for numbers in [
        vec![subnormal, subnormal, -subnormal],
        vec![1e-310, -1e-310, subnormal],
        vec![-0.0, 0.0, -0.0],
        vec![f64::MAX, f64::MAX],
        vec![-f64::MAX, -f64::MAX],
        vec![f64::MAX, f64::MAX, -f64::MAX],
        vec![f64::MAX, -f64::MAX, 1.0],
    ] {
        let fixture = Fixture::floats(&numbers);
        fixture.compare(0, 100, 1);
        fixture.compare(0, 100, usize::MAX);
    }
}

#[test]
fn c2_avg_reader_errors_remain_errors_and_the_same_facades_recover() {
    let fixture = Fixture::floats(&[1e16, 1.0, -1e16]);
    let sqlite = rusqlite::Connection::open(fixture.directory.path().join("history.db")).unwrap();
    sqlite
        .execute_batch("ALTER TABLE samples RENAME TO failed_samples")
        .unwrap();
    fixture
        .hot
        .writer()
        .lock()
        .unwrap()
        .execute_batch("ALTER TABLE samples RENAME TO failed_samples")
        .unwrap();
    assert!(fixture.sqlite.series(POINT, 0, 100, 1).is_err());
    assert!(fixture.recent.series(POINT, 0, 100, 1).is_err());
    sqlite
        .execute_batch("ALTER TABLE failed_samples RENAME TO samples")
        .unwrap();
    fixture
        .hot
        .writer()
        .lock()
        .unwrap()
        .execute_batch("ALTER TABLE failed_samples RENAME TO samples")
        .unwrap();
    fixture.compare(0, 100, 1);
    fixture.compare(0, 100, usize::MAX);
    assert_eq!(fixture.recent.points().unwrap().len(), 1);
}
