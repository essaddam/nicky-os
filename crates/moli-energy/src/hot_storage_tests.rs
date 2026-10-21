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
    let dir = Directory(std::env::temp_dir().join(format!(
        "moli-hot-energy-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )));
    let hot = HotStore::open(&dir.0.join("moli.db"), "Europe/Paris", Limits::default()).unwrap();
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
