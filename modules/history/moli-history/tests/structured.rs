use moli_core::Value;
use moli_history::{
    Store,
    query::{Operation, Query, Selector},
};
use moli_storage::{HotStore, Limits};
use serde_json::json;

fn with_stores(mut run: impl FnMut(&Store)) {
    let dir = tempfile::tempdir().unwrap();
    let sqlite = Store::open(&dir.path().join("history.db")).unwrap();
    run(&sqlite);
    let hot = HotStore::open(&dir.path().join("moli.db"), "UTC", Limits::default()).unwrap();
    let turso = Store::open_hot(hot).unwrap();
    run(&turso);
}

fn request(operation: Operation) -> Query {
    Query {
        selector: Selector::Pattern("fixture:*/reading".into()),
        from: 1000,
        to: 3000,
        operation,
        max_rows: 200,
    }
}

#[test]
fn closed_operations_have_the_same_exact_results_on_both_backends() {
    with_stores(|store| {
        store
            .insert(
                &[
                    ("fixture:meter/reading".into(), Value::Int(10), 999),
                    ("fixture:meter/reading".into(), Value::Int(2), 1000),
                    ("fixture:meter/reading".into(), Value::Int(4), 1500),
                    ("fixture:meter/reading".into(), Value::Int(2), 2000),
                    ("fixture:meter/state".into(), Value::Bool(true), 1000),
                ],
                false,
            )
            .unwrap();
        let values = store.query(&request(Operation::Values)).unwrap();
        assert_eq!(
            values.rows,
            vec![
                vec![json!("fixture:meter/reading"), json!(1000), json!(2)],
                vec![json!("fixture:meter/reading"), json!(1500), json!(4)],
                vec![json!("fixture:meter/reading"), json!(2000), json!(2)]
            ]
        );
        assert!(!values.truncated);
        let counts = store.query(&request(Operation::Counts)).unwrap();
        assert_eq!(
            counts.rows,
            vec![
                vec![json!("fixture:meter/reading"), json!(2), json!(2)],
                vec![json!("fixture:meter/reading"), json!(4), json!(1)]
            ]
        );
        let edges = store.query(&request(Operation::FirstLast)).unwrap();
        assert_eq!(
            edges.rows,
            vec![vec![
                json!("fixture:meter/reading"),
                json!(1000),
                json!(2),
                json!(2000),
                json!(2)
            ]]
        );
        let buckets = store
            .query(&request(Operation::NumericBuckets { width_ms: 1000 }))
            .unwrap();
        assert_eq!(
            buckets.rows,
            vec![
                vec![
                    json!("fixture:meter/reading"),
                    json!(1000),
                    json!(3.0),
                    json!(2.0),
                    json!(4.0),
                    json!(2)
                ],
                vec![
                    json!("fixture:meter/reading"),
                    json!(2000),
                    json!(2.0),
                    json!(2.0),
                    json!(2.0),
                    json!(1)
                ]
            ]
        );
    });
}

#[test]
fn row_limits_are_explicit_and_oversized_text_is_never_silently_replaced() {
    with_stores(|store| {
        store
            .insert(
                &[
                    ("fixture:meter/reading".into(), Value::from("first"), 1000),
                    ("fixture:meter/reading".into(), Value::from("second"), 2000),
                ],
                false,
            )
            .unwrap();
        let mut query = request(Operation::Values);
        query.max_rows = 1;
        let answer = store.query(&query).unwrap();
        assert_eq!(answer.rows.len(), 1);
        assert!(answer.truncated);
        store
            .insert(
                &[(
                    "fixture:meter/reading".into(),
                    Value::from("x".repeat(65537).as_str()),
                    3000,
                )],
                false,
            )
            .unwrap();
        assert!(store.query(&request(Operation::Counts)).is_err());
        assert_eq!(
            store
                .series("fixture:meter/reading", 3000, 3000, 1)
                .unwrap()
                .total,
            1
        );
        query.max_rows = 201;
        assert!(store.query(&query).is_err());
        query.max_rows = 0;
        assert!(store.query(&query).is_err());
        query = request(Operation::NumericBuckets { width_ms: 0 });
        assert!(store.query(&query).is_err());
        query = request(Operation::Values);
        query.from = 4000;
        assert!(store.query(&query).is_err());
    });
}

#[test]
fn non_finite_legacy_values_are_refused_instead_of_becoming_json_null() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("history.db")).unwrap();
    store
        .insert(
            &[(
                "fixture:meter/reading".into(),
                Value::Float(f64::INFINITY),
                1000,
            )],
            false,
        )
        .unwrap();
    let rows = store
        .series("fixture:meter/reading", 1000, 1000, 1)
        .unwrap();
    assert_eq!(rows.raw[0].1, Value::Float(f64::INFINITY));
    assert!(store.query(&request(Operation::Values)).is_err());
}

#[test]
fn a_code_never_merges_with_the_integer_it_looks_like() {
    with_stores(|store| {
        store
            .insert(
                &[
                    ("fixture:meter/reading".into(), Value::EnumCode(7), 1000),
                    ("fixture:meter/reading".into(), Value::Int(7), 1500),
                    ("fixture:meter/reading".into(), Value::EnumCode(7), 2000),
                ],
                false,
            )
            .unwrap();
        let point = json!("fixture:meter/reading");
        let code = json!("enum_code:7");
        let counts = store.query(&request(Operation::Counts)).unwrap();
        assert_eq!(
            counts.rows,
            vec![
                vec![point.clone(), code.clone(), json!(2)],
                vec![point.clone(), json!(7), json!(1)]
            ]
        );
        let edges = store.query(&request(Operation::FirstLast)).unwrap();
        assert_eq!(
            edges.rows,
            vec![vec![
                point.clone(),
                json!(1000),
                code.clone(),
                json!(2000),
                code
            ]]
        );
        let buckets = store
            .query(&request(Operation::NumericBuckets { width_ms: 5000 }))
            .unwrap();
        assert_eq!(buckets.rows.len(), 1);
        assert_eq!(buckets.rows[0][5], json!(1), "only the integer is a number");
    });
}

#[test]
fn free_form_sql_says_why_recent_storage_does_not_offer_it() {
    let dir = tempfile::tempdir().unwrap();
    let hot = HotStore::open(&dir.path().join("moli.db"), "UTC", Limits::default()).unwrap();
    let error = Store::open_hot(hot)
        .unwrap()
        .query_sql("SELECT COUNT(*) FROM history", 1)
        .unwrap_err();
    assert!(matches!(error, moli_history::HistoryError::SqlUnavailable));
}
