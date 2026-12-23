//! The energy contract on the shared recent file, without a physical meter.
use super::*;
use moli_storage::{HotStore, Limits};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const H: u64 = crate::meter::HOUR_MS;
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Directory(std::path::PathBuf);
impl Drop for Directory {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}
fn fixture() -> (Directory, Arc<HotStore>) {
    limited(Limits::default())
}
fn limited(limits: Limits) -> (Directory, Arc<HotStore>) {
    let dir = Directory(std::env::temp_dir().join(format!(
        "moli-hot-energy-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )));
    let hot = HotStore::open(&dir.0.join("moli.db"), "Europe/Paris", limits).unwrap();
    (dir, hot)
}
fn row(meter: &str, hour: u64, kwh: f64, cost: Option<f64>) -> HourRow {
    HourRow {
        meter: meter.into(),
        hour,
        kwh,
        cost,
    }
}
fn count(conn: &moli_storage::sql::Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), (), |r| r.get(0))
        .unwrap()
}

#[test]
fn hot_energy_is_atomic_and_keeps_each_exported_hour_version() {
    let (_dir, hot) = fixture();
    let store = Store::open_hot(hot.clone(), "Europe/Paris").unwrap();
    let reader = hot.reader().unwrap();
    let first = seed_energy(&store, &reader);
    assert_eq!(
        store.last_readings().unwrap()["general"],
        Reading {
            kwh: 102.0,
            ts: 12 * H
        }
    );
    assert_eq!(
        store.hours(0, 24 * H).unwrap(),
        [row("general", 10 * H, 2.0, Some(0.2))]
    );
    assert_eq!(count(&reader, "export_journal"), 2);
    assert_eq!(
        reader
            .query_row("SELECT payload FROM export_journal WHERE seq=1", (), |r| {
                r.get::<_, String>(0)
            })
            .unwrap(),
        first
    );
    let totals: Vec<(String, f64, Option<f64>)> = reader
        .query_many(
            "SELECT span,kwh,cost FROM energy_total ORDER BY span",
            (),
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        totals,
        [
            ("day".into(), 2.0, Some(0.2)),
            ("month".into(), 2.0, Some(0.2))
        ]
    );
    let latest: serde_json::Value = serde_json::from_str(
        &reader
            .query_row("SELECT payload FROM export_journal WHERE seq=2", (), |r| {
                r.get::<_, String>(0)
            })
            .unwrap(),
    )
    .unwrap();
    assert_eq!(latest["type"], "energy_hour");
    assert_eq!(latest["kwh"], 2.0);
    hot.writer()
        .lock()
        .unwrap()
        .execute_batch("ALTER TABLE export_journal RENAME TO unavailable_journal")
        .unwrap();
    assert!(
        store
            .record(
                "general",
                Reading {
                    kwh: 103.0,
                    ts: 13 * H
                },
                &[row("general", 10 * H, 1.0, Some(0.1))]
            )
            .is_err()
    );
    assert_eq!(
        store.last_readings().unwrap()["general"],
        Reading {
            kwh: 102.0,
            ts: 12 * H
        }
    );
    assert_eq!(
        store.hours(0, 24 * H).unwrap(),
        [row("general", 10 * H, 2.0, Some(0.2))]
    );
    assert_eq!(
        reader
            .query_row("SELECT next_seq FROM meta", (), |r| r.get::<_, i64>(0))
            .unwrap(),
        3
    );
    assert_eq!(count(&reader, "outbox"), 2);
    let after: Vec<(String, f64, Option<f64>)> = reader
        .query_many(
            "SELECT span,kwh,cost FROM energy_total ORDER BY span",
            (),
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(after, totals);
}

#[test]
fn hot_imports_resume_after_a_committed_chunk_and_do_not_duplicate_sequences() {
    let (_dir, hot) = fixture();
    let store = Store::open_hot(hot.clone(), "Europe/Paris").unwrap();
    hot.writer().lock().unwrap().execute_batch("DROP TABLE energy_hour; CREATE TABLE energy_hour(id INTEGER PRIMARY KEY,meter_id INTEGER NOT NULL,hour INTEGER NOT NULL CHECK(hour<>1800000000),kwh REAL NOT NULL,cost REAL,seq INTEGER NOT NULL) STRICT").unwrap();
    let rows: Vec<_> = (0..501)
        .map(|i| row("imported", i * H, 1.0, None))
        .collect();
    assert!(store.import(&rows).is_err());
    let reader = hot.reader().unwrap();
    assert_eq!(count(&reader, "energy_hour"), 500);
    assert_eq!(count(&reader, "export_journal"), 500);
    assert_eq!(
        reader
            .query_row(
                "SELECT imported_until FROM meter_state WHERE meter='imported'",
                (),
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        i64::try_from(499 * H).unwrap()
    );
    {
        let writer = hot.writer();
        let mut writer = writer.lock().unwrap();
        let tx = writer.transaction().unwrap();
        tx.execute_batch("ALTER TABLE energy_hour RENAME TO old_hours;CREATE TABLE energy_hour(id INTEGER PRIMARY KEY,meter_id INTEGER NOT NULL,hour INTEGER NOT NULL,kwh REAL NOT NULL,cost REAL,seq INTEGER NOT NULL) STRICT;INSERT INTO energy_hour SELECT * FROM old_hours;DROP TABLE old_hours").unwrap();
        tx.commit().unwrap();
    }
    assert_eq!(store.import(&rows).unwrap(), (1, 0, 500));
    assert_eq!(store.import(&rows).unwrap(), (0, 0, 501));
    assert_eq!(count(&reader, "export_journal"), 501);
    assert_eq!(count(&reader, "energy_hour"), 501);
    assert_eq!(
        store
            .import(&[row("imported", 0, 99.0, Some(0.5))])
            .unwrap(),
        (0, 1, 0)
    );
    assert_eq!(
        store.hours(0, H).unwrap(),
        [row("imported", 0, 1.0, Some(0.5))]
    );
    assert_eq!(count(&reader, "export_journal"), 502);
    store
        .record(
            "imported",
            Reading {
                kwh: 1.0,
                ts: 502 * H,
            },
            &[],
        )
        .unwrap();
    assert_eq!(
        store
            .import(&[row("imported", 502 * H, 10.0, None)])
            .unwrap(),
        (0, 0, 1)
    );
    assert_eq!(store.first_hour().unwrap(), Some(0));
}

#[test]
fn hot_civil_totals_serve_days_without_loading_hours_and_repair_on_reopen() {
    let (dir, hot) = fixture();
    let store = Store::open_hot(hot.clone(), "Europe/Paris").unwrap();
    let timezone = jiff::tz::TimeZone::get("Europe/Paris").unwrap();
    let start = u64::try_from(
        "2026-10-25T00:00:00+02:00[Europe/Paris]"
            .parse::<jiff::Zoned>()
            .unwrap()
            .timestamp()
            .as_millisecond(),
    )
    .unwrap();
    let end = crate::report::next(start, crate::report::Step::Day, &timezone).unwrap();
    assert_eq!(end - start, 25 * H);
    let rows: Vec<_> = (0..25)
        .map(|i| row("general", start + i * H, 1.0, (i >= 22).then_some(0.2)))
        .collect();
    store
        .record("general", Reading { kwh: 25.0, ts: end }, &rows)
        .unwrap();
    let writer = hot.writer();
    writer
        .lock()
        .unwrap()
        .execute_batch("ALTER TABLE energy_hour RENAME TO hidden_hours")
        .unwrap();
    let totals = store.rows_for(start, end, crate::report::Step::Day);
    writer.lock().unwrap().execute_batch("ALTER TABLE hidden_hours RENAME TO energy_hour; UPDATE energy_total SET kwh=999,cost=999").unwrap();
    drop(writer);
    drop(store);
    drop(hot);
    let hot = HotStore::open(&dir.0.join("moli.db"), "Europe/Paris", Limits::default()).unwrap();
    let store = Store::open_hot(hot.clone(), "Europe/Paris").unwrap();
    let repaired = store
        .rows_for(start, end, crate::report::Step::Day)
        .unwrap();
    let totals = totals.expect("civil period reads must use the persistent totals");
    for values in [totals, repaired] {
        assert_eq!(values.len(), 1);
        assert_eq!(values[0].hour, start);
        assert_eq!(values[0].kwh, 25.0);
        assert!((values[0].cost.unwrap() - 0.6).abs() < 1e-9);
    }
}

fn seed_energy(store: &Store, reader: &moli_storage::sql::Connection) -> String {
    store
        .record(
            "general",
            Reading {
                kwh: 100.0,
                ts: 10 * H,
            },
            &[],
        )
        .unwrap();
    assert_eq!(
        count(reader, "export_journal"),
        0,
        "a reference has no energy hour to export"
    );
    store
        .record(
            "general",
            Reading {
                kwh: 101.0,
                ts: 11 * H,
            },
            &[row("general", 10 * H, 1.0, None)],
        )
        .unwrap();
    let first: String = reader
        .query_row("SELECT payload FROM export_journal WHERE seq=1", (), |r| {
            r.get(0)
        })
        .unwrap();
    store
        .record(
            "general",
            Reading {
                kwh: 102.0,
                ts: 12 * H,
            },
            &[row("general", 10 * H, 1.0, Some(0.2))],
        )
        .unwrap();
    first
}

#[test]
fn every_periodic_entry_is_refused_on_the_recent_writer() {
    use crate::periodic::{Basis, Change, Cycle, Definition, Input, Rejected, Source};
    let (_dir, hot) = fixture();
    let store = Store::open_hot(hot.clone(), "Europe/Paris").unwrap();
    let definition = Definition {
        id: "synthetic".into(),
        cycle: Cycle::Day,
        timezone: "Europe/Paris".into(),
        source: Source::Cumulative,
        basis: Basis::Measured,
    };
    let input = Input {
        sequence: 1,
        ts: H,
        change: Change::Sample { kwh: 1.0 },
    };
    for refused in [
        store.periodic_apply(&definition, &input).unwrap_err(),
        store.periodic_state(&definition).unwrap_err(),
        store.periodic_balances(&definition, 0, 24 * H).unwrap_err(),
    ] {
        assert!(
            matches!(refused, EnergyError::Periodic(Rejected::UnsupportedStorage)),
            "{refused}"
        );
    }
    assert_eq!(count(&hot.reader().unwrap(), "export_journal"), 0);
}

/// A reading without an hour takes no room in the journal: it goes through
/// while the journal is full, and must not bring the warning back.
#[tokio::test]
async fn a_full_journal_is_said_once_until_an_hour_is_written() {
    let hub = moli_runtime::Hub::new(moli_runtime::HubOptions::default()).unwrap();
    let recorder = |hot: &Arc<HotStore>| {
        let store = Arc::new(Store::open_hot(hot.clone(), "Europe/Paris").unwrap());
        let config = serde_json::from_value(serde_json::json!({"meter":[]})).unwrap();
        crate::Recorder::new(hub.clone(), config, HashMap::new(), store)
    };
    let at = |ts| crate::meter::Tracker::new(Reading { kwh: 1.0, ts });
    let hour = || vec![row("general", 10 * H, 1.0, None)];

    let (_full, hot) = limited(Limits {
        max_pending_bytes: 1,
    });
    let mut full = recorder(&hot);
    full.commit("general", at(11 * H), hour()).await;
    assert_eq!(full.refused.as_deref(), Some("archive_buffer_full"));
    assert!(!full.trackers.contains_key("general"));
    full.commit("lamp", at(11 * H), Vec::new()).await;
    assert!(full.trackers.contains_key("lamp"));
    assert_eq!(full.refused.as_deref(), Some("archive_buffer_full"));

    let (_roomy, hot) = fixture();
    let mut roomy = recorder(&hot);
    roomy.refused = Some("archive_buffer_full".into());
    roomy.commit("general", at(11 * H), hour()).await;
    assert_eq!(roomy.refused, None);
}

#[tokio::test]
async fn a_configured_periodic_counter_stops_the_start_instead_of_becoming_a_status() {
    let (dir, hot) = fixture();
    let config: crate::Config = serde_json::from_value(serde_json::json!({
        "meter":[{"id":"index","name":"Index","point":"synthetic:meter/index","role":"total","reset":"never"}],
        "periodic":[{"id":"day","name":"Daily","meter":"index","cycle":"day"}]
    }))
    .unwrap();
    let hub = moli_runtime::Hub::new(moli_runtime::HubOptions::default()).unwrap();
    let cancel = tokio_util::sync::CancellationToken::new();
    let refused = crate::Energy::start_hot(&hub, hot.clone(), config.clone(), cancel.clone())
        .map(|_| ())
        .unwrap_err();
    assert_eq!(refused.to_string(), "periodic.unsupported_storage");
    // The same declaration keeps working on its own file.
    let path = dir.0.join("energy.db");
    let (_energy, metering) = crate::Energy::start(&hub, &path, config, cancel.clone()).unwrap();
    cancel.cancel();
    metering.await.unwrap();
}
