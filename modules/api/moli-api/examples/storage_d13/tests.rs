use super::{
    producer::{METER, POINT, Producer},
    readers,
};
use moli_storage::{HotStore, Limits};
use std::sync::Arc;

fn store(directory: &tempfile::TempDir) -> Arc<HotStore> {
    HotStore::open(
        &directory.path().join("moli.db"),
        "Europe/Paris",
        Limits::default(),
    )
    .unwrap()
}

#[tokio::test]
async fn real_facades_commit_the_nine_to_one_mix_and_durable_envelope() {
    let directory = tempfile::tempdir().unwrap();
    let hot = store(&directory);
    let mut producer = Producer::new(Arc::clone(&hot)).await.unwrap();
    for _ in 0..20 {
        producer.step().await.unwrap();
    }
    let history = moli_history::Store::open_hot(Arc::clone(&hot)).unwrap();
    assert_eq!(
        history
            .series(POINT, producer.started_ms, producer.started_ms + 21, 300)
            .unwrap()
            .total,
        18
    );
    let reader = hot.reader().unwrap();
    let last: f64 = reader
        .query_row(
            "SELECT last_kwh FROM meter_state WHERE meter=?1",
            (METER,),
            |r| r.get(0),
        )
        .unwrap();
    assert!((last - 0.002).abs() < 1e-12);
    let totals: Vec<(String, f64)> = reader
        .query_many(
            "SELECT span,SUM(kwh) FROM energy_total GROUP BY span ORDER BY span",
            (),
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(totals.len(), 2);
    assert!(
        totals
            .iter()
            .all(|(_, value)| (value - 0.002).abs() < 1e-12)
    );
    let hours: Vec<(i64, f64, f64)> = reader
        .query_many(
            "SELECT hour,kwh,cost FROM energy_hour ORDER BY hour",
            (),
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert!((hours.iter().map(|(_, kwh, _)| kwh).sum::<f64>() - 0.002).abs() < 1e-12);
    assert!((hours.iter().map(|(_, _, cost)| cost).sum::<f64>() - 0.0004).abs() < 1e-12);
    let from = u64::try_from(hours.first().unwrap().0).unwrap();
    let to = u64::try_from(hours.last().unwrap().0).unwrap() + 3_600_000;
    let report = producer
        .energy
        .report(from, to, moli_energy::Step::Hour)
        .await
        .unwrap();
    assert_eq!((report.from, report.to), (from, to));
    assert!(report.buckets.iter().any(|bucket| {
        bucket
            .meters
            .get(METER)
            .is_some_and(|amount| amount.kwh > 0.0)
    }));
    let journal = moli_storage::journal::Journal::new(Arc::clone(&hot));
    let batch = journal
        .batch(0, moli_storage::journal::BatchLimits::default())
        .unwrap();
    let again = journal
        .batch(0, moli_storage::journal::BatchLimits::default())
        .unwrap();
    assert_eq!(batch.body, again.body);
    let operations: Vec<serde_json::Value> = String::from_utf8(batch.body)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(
        operations
            .iter()
            .filter(|op| op["type"] == "sample")
            .count(),
        18
    );
    let energy: Vec<_> = operations
        .iter()
        .filter(|op| op["type"] == "energy_hour")
        .collect();
    assert!(energy.len() >= 2); // A real hour boundary may split one reading.
    assert!(energy.iter().all(|op| op["meter"] == METER));
    for (index, op) in operations.iter().enumerate() {
        assert_eq!(op["seq"].as_u64(), Some(u64::try_from(index + 1).unwrap()));
    }
    let (sequence, outbox, persisted): (i64,i64,i64) = reader.query_row("SELECT next_seq,(SELECT COUNT(*) FROM outbox),(SELECT COUNT(*) FROM export_journal) FROM meta WHERE id=1", (), |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
    assert_eq!(usize::try_from(persisted).unwrap(), operations.len());
    assert_eq!((sequence, outbox), (persisted + 1, persisted));
    producer.stop().await.unwrap();
}

#[tokio::test]
async fn all_five_readers_use_the_shared_hotstore_facade() {
    let directory = tempfile::tempdir().unwrap();
    let hot = store(&directory);
    let mut producer = Producer::new(Arc::clone(&hot)).await.unwrap();
    producer.step().await.unwrap();
    let counts = readers::five(&hot, 2, producer.started_ms, moli_core::now_ms()).unwrap();
    assert_eq!(counts, vec![2; 5]);
    producer.stop().await.unwrap();
}

#[tokio::test]
async fn facade_failure_does_not_advance_the_logical_intent_or_envelope() {
    let directory = tempfile::tempdir().unwrap();
    let hot = store(&directory);
    let mut producer = Producer::new(Arc::clone(&hot)).await.unwrap();
    hot.writer()
        .lock()
        .unwrap()
        .execute_batch("ALTER TABLE samples RENAME TO injected_failure")
        .unwrap();
    assert!(producer.step().await.is_err());
    assert_eq!(producer.next, 0);
    let next: i64 = hot
        .reader()
        .unwrap()
        .query_row("SELECT next_seq FROM meta WHERE id=1", (), |row| row.get(0))
        .unwrap();
    assert_eq!(next, 1);
    assert_eq!(
        moli_storage::journal::Journal::new(hot)
            .stats()
            .unwrap()
            .pending_operations,
        0
    );
    producer.stop().await.unwrap();
}

#[tokio::test]
async fn producer_and_five_actual_readers_can_progress_together() {
    let directory = tempfile::tempdir().unwrap();
    let hot = store(&directory);
    let mut producer = Producer::new(Arc::clone(&hot)).await.unwrap();
    let (from, to) = (producer.started_ms, producer.started_ms + 41);
    let read_hot = Arc::clone(&hot);
    let readers = tokio::task::spawn_blocking(move || readers::five(&read_hot, 2, from, to));
    for _ in 0..40 {
        producer.step().await.unwrap();
    }
    assert_eq!(readers.await.unwrap().unwrap(), vec![2; 5]);
    assert_eq!(
        moli_history::Store::open_hot(hot)
            .unwrap()
            .series(POINT, from, to, 300)
            .unwrap()
            .total,
        36
    );
    producer.stop().await.unwrap();
}
