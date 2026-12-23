#![cfg(unix)]
#[path = "../../../storage/moli-storage/tests/support/crash.rs"]
mod support;
use moli_energy::{Config, ImportRow};
use moli_storage::{
    HotStore, Limits,
    journal::{BatchLimits, Journal},
};
const H: u64 = 3_600_000;
fn config() -> Config {
    serde_json::from_value(serde_json::json!({"timezone":"UTC","meter":[{"id":"general","name":"General","point":"fixture:meter/e","role":"total","price":0.2}]})).unwrap()
}
fn rows() -> Vec<ImportRow> {
    (0..501)
        .map(|hour| ImportRow {
            meter: "general".into(),
            hour: hour * H,
            kwh: 1.0,
        })
        .collect()
}
#[test]
fn crash_worker() {
    let Some((_, directory)) = support::phase() else {
        return;
    };
    let hot = HotStore::open(&directory.join("moli.db"), "UTC", Limits::default()).unwrap();
    let report = moli_energy::import_hot(hot, &config(), &rows()[..500]).unwrap();
    assert_eq!(report.inserted, 500);
    support::barrier(&directory);
}
#[test]
fn a_process_killed_after_one_import_chunk_resumes_without_duplicates_or_sequence_holes() {
    let directory = support::Directory::new();
    let mut worker = support::Worker::start("import_after_chunk", &directory.0);
    worker.kill();
    let hot = HotStore::open(&directory.0.join("moli.db"), "UTC", Limits::default()).unwrap();
    let report = moli_energy::import_hot(hot.clone(), &config(), &rows()).unwrap();
    assert_eq!((report.inserted, report.skipped), (1, 500));
    let reader = hot.reader().unwrap();
    for table in ["energy_hour", "outbox", "export_journal"] {
        let count: i64 = reader
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), (), |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 501);
    }
    let progress: i64 = reader
        .query_row(
            "SELECT imported_until FROM meter_state WHERE meter='general'",
            (),
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(progress, 500 * i64::try_from(H).unwrap());
    let next: i64 = reader
        .query_row("SELECT next_seq FROM meta WHERE id=1", (), |row| row.get(0))
        .unwrap();
    assert_eq!(next, 502);
    let batch = Journal::new(hot.clone())
        .batch(0, BatchLimits::default())
        .unwrap();
    for (index, line) in std::str::from_utf8(&batch.body)
        .unwrap()
        .lines()
        .enumerate()
    {
        let value: serde_json::Value = serde_json::from_str(line).unwrap();
        assert_eq!(value["seq"], i64::try_from(index).unwrap() + 1);
    }
    drop(reader);
    drop(hot);
    drop(worker);
}
