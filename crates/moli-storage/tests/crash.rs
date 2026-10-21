#![cfg(unix)]
#[path = "support/crash.rs"]
mod support;
use moli_storage::{
    HotStore, Limits,
    journal::{self, BatchLimits, Journal},
    sql::Connection,
};

fn sample(tx: &Connection) {
    tx.execute(
        "INSERT INTO catalog(id,point,family) VALUES(1,'fixture:sensor/value','climate')",
        (),
    )
    .unwrap();
    let seq = journal::next_sequence(tx).unwrap();
    let id = moli_storage::sample_id(1, 1000).unwrap();
    tx.execute(
        "INSERT INTO samples(id,point_id,ts,seq,kind,num) VALUES(?1,1,1000,?2,'f',1.25)",
        (id, seq),
    )
    .unwrap();
    journal::append_sample(
        tx,
        seq,
        id,
        journal::Sample {
            point: "fixture:sensor/value",
            ts: 1000,
            kind: "f",
            num: Some(1.25),
            txt: None,
        },
    )
    .unwrap();
}
fn energy(tx: &Connection) {
    tx.execute("INSERT INTO meter_state(id,meter,last_kwh,last_ts,first_ts) VALUES(1,'general',1.5,3600000,0)",()).unwrap();
    let seq = journal::next_sequence(tx).unwrap();
    let id = moli_storage::hour_id(1, 3_600_000).unwrap();
    tx.execute(
        "INSERT INTO energy_hour(id,meter_id,hour,kwh,cost,seq) VALUES(?1,1,3600000,1.5,0.3,?2)",
        (id, seq),
    )
    .unwrap();
    tx.execute("INSERT INTO energy_total(span,start,meter_id,kwh,cost) VALUES('day',0,1,1.5,0.3),('month',0,1,1.5,0.3)",()).unwrap();
    journal::append_energy_hour(tx, seq, id, "general", 3_600_000, 1.5, Some(0.3)).unwrap();
}
#[test]
fn crash_worker() {
    let Some((phase, directory)) = support::phase() else {
        return;
    };
    let hot = HotStore::open(&directory.join("moli.db"), "UTC", Limits::default()).unwrap();
    let writer = hot.writer();
    let mut conn = writer.lock().unwrap();
    let tx = conn.transaction().unwrap();
    if phase.starts_with("sample") {
        sample(&tx);
    } else {
        energy(&tx);
    }
    if phase.ends_with("after") {
        tx.commit().unwrap();
    }
    support::barrier(&directory);
}
#[test]
fn abrupt_process_death_keeps_business_journal_and_sequences_atomic() {
    for phase in [
        "sample_before",
        "sample_after",
        "energy_before",
        "energy_after",
    ] {
        let directory = support::Directory::new();
        let mut worker = support::Worker::start(phase, &directory.0);
        worker.kill();
        let hot = HotStore::open(&directory.0.join("moli.db"), "UTC", Limits::default()).unwrap();
        let reader = hot.reader().unwrap();
        let committed = i64::from(phase.ends_with("after"));
        let tables = if phase.starts_with("sample") {
            vec!["catalog", "samples", "outbox", "export_journal"]
        } else {
            vec!["meter_state", "energy_hour", "outbox", "export_journal"]
        };
        for table in tables {
            let count: i64 = reader
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), (), |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(count, committed, "{phase}: {table}");
        }
        let next: i64 = reader
            .query_row("SELECT next_seq FROM meta WHERE id=1", (), |row| row.get(0))
            .unwrap();
        assert_eq!(next, committed + 1, "{phase}");
        let batch = Journal::new(hot.clone())
            .batch(0, BatchLimits::default())
            .unwrap();
        let lines = std::str::from_utf8(&batch.body)
            .unwrap()
            .lines()
            .collect::<Vec<_>>();
        assert_eq!(lines.len(), usize::try_from(committed).unwrap());
        if committed == 1 {
            let operation: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
            assert_eq!(operation["seq"], 1);
        }
        if phase.starts_with("energy") {
            let totals: i64 = reader
                .query_row("SELECT COUNT(*) FROM energy_total", (), |row| row.get(0))
                .unwrap();
            assert_eq!(totals, committed * 2);
        }
        drop(reader);
        drop(hot);
        drop(worker);
    }
}
