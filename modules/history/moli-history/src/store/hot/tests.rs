//! B1 recovery boundaries on the actual engine, without experimental triggers.
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use moli_storage::Limits;

use super::*;
use crate::store::{Cut, Observed};

type CatalogRow = (i64, String, String, Option<String>, Option<i64>);

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Directory(PathBuf);

impl Drop for Directory {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

struct Fixture {
    store: Store,
    hot: Arc<HotStore>,
    directory: Directory,
}

impl Fixture {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "moli-hot-b1-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let hot = HotStore::open(&dir.join("moli.db"), "UTC", Limits::default()).unwrap();
        let store = Store::open(Arc::clone(&hot)).unwrap();
        store.set_up_floors(30, 1).unwrap();
        Self {
            store,
            hot,
            directory: Directory(dir),
        }
    }

    fn rows(&self, days: u32) -> i64 {
        self.store
            .record(
                &(0..=20)
                    .map(|at| (point(), Value::Int(1), at))
                    .collect::<Vec<_>>(),
                false,
                Some(&|_| Floors {
                    first: days,
                    certain: days,
                }),
            )
            .unwrap();
        let id = self.store.points().unwrap()[0].0;
        self.hot.writer().lock().unwrap().execute_batch(
            "UPDATE archive_ack SET durable_upto=(SELECT next_seq-1 FROM meta),published_upto=(SELECT next_seq-1 FROM meta)",
        ).unwrap();
        id
    }

    fn cut(&self, id: i64, floor: u32) -> Cut {
        Cut {
            id,
            oldest: 0,
            anchor: 20,
            max: 20,
            floor,
            generation: self.store.guard().unwrap().generation,
        }
    }

    fn floor_constraint(&self, forbidden: u32) {
        let writer = self.hot.writer();
        let mut writer = writer.lock().unwrap();
        let tx = writer.transaction().unwrap();
        let rows: Vec<(i64, u32)> = tx
            .query_many("SELECT point_id,days FROM retention", (), |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        tx.execute_batch(&format!(
            "DROP TABLE retention; CREATE TABLE retention(point_id INTEGER PRIMARY KEY,days INTEGER NOT NULL CHECK(days<>{forbidden})) STRICT",
        )).unwrap();
        for row in rows {
            tx.execute("INSERT INTO retention VALUES (?1,?2)", row)
                .unwrap();
        }
        tx.commit().unwrap();
    }
}

fn point() -> PointId {
    "fixture:sensor/value".into()
}

#[test]
fn a_failed_floor_write_suspends_before_another_purge_can_run() {
    // Removing protect_write's suspension would allow the old cut to delete rows.
    let fixture = Fixture::new();
    let id = fixture.rows(30);
    let cut = fixture.cut(id, 30);
    fixture.floor_constraint(90);
    assert!(
        fixture
            .store
            .record(
                &[(point(), Value::Int(2), 100)],
                false,
                Some(&|_| Floors {
                    first: 90,
                    certain: 90
                })
            )
            .is_err()
    );
    assert_eq!(fixture.store.prune(&[cut], 5, || {}).unwrap(), 0);
    assert!(fixture.store.suspended().unwrap());
    assert_eq!(
        fixture
            .store
            .series(point().as_str(), 0, 200, 100)
            .unwrap()
            .total,
        21
    );
}

#[test]
fn a_second_sql_failure_keeps_the_memory_gate_and_dirty_marker_closed() {
    // A failed suspension must not clear the fallback flag or mark a run clean.
    let fixture = Fixture::new();
    fixture.store.open_run().unwrap();
    let id = fixture.rows(30);
    let cut = fixture.cut(id, 30);
    fixture.floor_constraint(90);
    fixture
        .hot
        .writer()
        .lock()
        .unwrap()
        .execute_batch("DROP TABLE retention_log")
        .unwrap();
    assert!(fixture.store.raise_floors(&[(id, 90)]).is_err());
    let persisted: bool = fixture
        .hot
        .reader()
        .unwrap()
        .query_row("SELECT suspended FROM retention_guard", (), |r| r.get(0))
        .unwrap();
    assert!(
        !persisted,
        "the fixture must fail the suspension transaction too"
    );
    assert!(
        fixture.store.suspended().unwrap(),
        "the memory fallback was lost"
    );
    assert_eq!(fixture.store.prune(&[cut], 5, || {}).unwrap(), 0);
    assert!(
        fixture
            .store
            .validate_floors(&[], 2, None, 0, fixture.store.guard().unwrap())
            .is_err()
    );
    assert!(fixture.store.close_run().is_err());
    let clean: bool = fixture
        .hot
        .reader()
        .unwrap()
        .query_row("SELECT clean FROM retention_guard", (), |r| r.get(0))
        .unwrap();
    assert!(!clean);
}

#[test]
fn a_rolled_back_point_never_lends_its_id_or_export_sequence() {
    // Publishing the ID cache before COMMIT would attach the later rows to another point.
    let fixture = Fixture::new();
    fixture.floor_constraint(13);
    let floors = |point: &str| Floors {
        first: match point {
            "fixture:sensor/a" => 30,
            "fixture:sensor/b" => 13,
            _ => 1,
        },
        certain: 1,
    };
    assert!(
        fixture
            .store
            .record(
                &[
                    ("fixture:sensor/a".into(), Value::Int(1), 111),
                    ("fixture:sensor/b".into(), Value::Int(1), 222)
                ],
                false,
                Some(&floors)
            )
            .is_err()
    );
    let reader = fixture.hot.reader().unwrap();
    for table in [
        "catalog",
        "samples",
        "outbox",
        "export_journal",
        "retention",
    ] {
        let count: i64 = reader
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), (), |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0, "rolled back rows survived in {table}");
    }
    let next: i64 = reader
        .query_row("SELECT next_seq FROM meta", (), |r| r.get(0))
        .unwrap();
    assert_eq!(next, 1);
    fixture
        .store
        .record(
            &[("fixture:sensor/c".into(), Value::Int(1), 333)],
            false,
            Some(&floors),
        )
        .unwrap();
    fixture
        .store
        .record(
            &[("fixture:sensor/a".into(), Value::Int(2), 444)],
            false,
            Some(&floors),
        )
        .unwrap();
    assert_eq!(
        fixture
            .store
            .series("fixture:sensor/a", 0, 1_000, 10)
            .unwrap()
            .raw,
        [(444, Value::Int(2))]
    );
    assert_eq!(
        fixture
            .store
            .series("fixture:sensor/c", 0, 1_000, 10)
            .unwrap()
            .raw,
        [(333, Value::Int(1))]
    );
    assert_eq!(
        fixture
            .store
            .series("fixture:sensor/b", 0, 1_000, 10)
            .unwrap()
            .total,
        0
    );
    let next: i64 = reader
        .query_row("SELECT next_seq FROM meta", (), |r| r.get(0))
        .unwrap();
    assert_eq!(next, 3);
}

#[test]
fn an_admitted_observation_blocks_deletion_before_its_floor_is_persisted() {
    // Ignoring the shared observation gate opens a gap before the writer catches up.
    let fixture = Fixture::new();
    let id = fixture.rows(30);
    let cut = fixture.cut(id, 30);
    let observed = Observed {
        days: 90,
        generation: 0,
    };
    let observations = fixture.store.observations();
    lock(&observations).insert(point().as_str().to_owned(), observed);
    assert_eq!(fixture.store.floors().unwrap().unwrap()[&id], 30);
    assert_eq!(fixture.store.prune(&[cut], 5, || {}).unwrap(), 0);
    fixture
        .store
        .raise_named_floors(&[(point().as_str().to_owned(), observed)], &|_| 30)
        .unwrap();
    lock(&observations).clear();
    assert_eq!(fixture.store.floors().unwrap().unwrap()[&id], 90);
    assert_eq!(fixture.store.prune(&[cut], 5, || {}).unwrap(), 0);
}

#[test]
fn consent_orders_old_observations_but_accepts_a_new_certain_increase() {
    // Reapplying an observation from before consent would silently undo the reduction.
    let fixture = Fixture::new();
    let id = fixture.rows(90);
    let guard = fixture.store.guard().unwrap();
    let consents = fixture
        .store
        .validate_floors(&[(id, 90, 30)], 2, None, 20, guard)
        .unwrap()
        .unwrap();
    assert_eq!(consents[point().as_str()], 1);
    fixture
        .store
        .raise_named_floors(
            &[(
                point().as_str().to_owned(),
                Observed {
                    days: 90,
                    generation: 0,
                },
            )],
            &|_| 30,
        )
        .unwrap();
    assert_eq!(fixture.store.floors().unwrap().unwrap()[&id], 30);
    fixture
        .store
        .raise_named_floors(
            &[(
                point().as_str().to_owned(),
                Observed {
                    days: 90,
                    generation: 1,
                },
            )],
            &|_| 30,
        )
        .unwrap();
    assert_eq!(fixture.store.floors().unwrap().unwrap()[&id], 90);
}

#[test]
fn resuming_cannot_revive_an_old_cut_or_validate_an_old_guard() {
    // Keeping a guard generation across suspension lets an old cut resume deleting.
    let fixture = Fixture::new();
    let id = fixture.rows(30);
    let cut = fixture.cut(id, 30);
    let removed = fixture
        .store
        .prune(&[cut], 5, || {
            fixture.store.suspend(2, 1).unwrap();
            let old = fixture.store.guard().unwrap();
            fixture.store.suspend(3, 1).unwrap();
            assert!(
                fixture
                    .store
                    .validate_floors(&[(id, 30, 3)], 4, None, 0, old)
                    .unwrap()
                    .is_none()
            );
            assert_eq!(fixture.store.floors().unwrap().unwrap()[&id], 30);
            assert!(fixture.store.suspended().unwrap());
            assert!(
                fixture
                    .store
                    .validate_floors(&[], 5, None, 0, fixture.store.guard().unwrap())
                    .unwrap()
                    .is_some()
            );
        })
        .unwrap();
    assert_eq!(removed, 5);
    assert!(!fixture.store.suspended().unwrap());
    assert_eq!(fixture.store.prune(&[cut], 5, || {}).unwrap(), 0);
}

#[test]
fn reopening_an_unfinalized_run_suspends_before_new_deletions() {
    // Marking an interrupted writer clean would lose the restart guard.
    let Fixture {
        store,
        hot,
        directory,
    } = Fixture::new();
    store.open_run().unwrap();
    store.insert(&[(point(), Value::Int(1), 1)], false).unwrap();
    drop(store);
    drop(hot);
    let hot = HotStore::open(&directory.0.join("moli.db"), "UTC", Limits::default()).unwrap();
    let store = Store::open(Arc::clone(&hot)).unwrap();
    store.open_run().unwrap();
    assert!(store.suspended().unwrap());
    assert_eq!(store.guard().unwrap().generation, 1);
    assert_eq!(
        store.series(point().as_str(), 0, 10, 10).unwrap().raw,
        [(1, Value::Int(1))]
    );
}

fn metadata_for(fixture: &Fixture, point: &str) -> (String, Option<String>) {
    fixture
        .hot
        .reader()
        .unwrap()
        .query_row(
            "SELECT family,unit FROM catalog WHERE point=?1",
            (point,),
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap()
}

fn table_size(fixture: &Fixture, table: &str) -> i64 {
    fixture
        .hot
        .reader()
        .unwrap()
        .query_row(&format!("SELECT COUNT(*) FROM {table}"), (), |row| {
            row.get(0)
        })
        .unwrap()
}

fn reject_metadata_unit(fixture: &Fixture) {
    let writer = fixture.hot.writer();
    let mut conn = writer.lock().unwrap();
    let tx = conn.transaction().unwrap();
    let catalog: Vec<CatalogRow> = tx
        .query_many(
            "SELECT id,point,family,unit,hot_days FROM catalog",
            (),
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .unwrap();
    tx.execute_batch(
        "DROP TABLE catalog; CREATE TABLE catalog(\
         id INTEGER PRIMARY KEY CHECK(id BETWEEN 0 AND 524287),\
         point TEXT NOT NULL UNIQUE,family TEXT NOT NULL,\
         unit TEXT CHECK(unit IS NULL OR unit<>'rejected-unit'),hot_days INTEGER) STRICT",
    )
    .unwrap();
    for (id, point, family, unit, days) in catalog {
        tx.execute(
            "INSERT INTO catalog(id,point,family,unit,hot_days) VALUES (?1,?2,?3,?4,?5)",
            (id, point.as_str(), family.as_str(), unit.as_deref(), days),
        )
        .unwrap();
    }
    tx.commit().unwrap();
}

#[test]
fn described_rows_filter_private_points_and_values_before_metadata() {
    use std::cell::Cell;

    let fixture = Fixture::new();
    let calls = Cell::new(0);
    let floors = Cell::new(0);
    let public = "fixture:panel/contact";
    fixture
        .store
        .record_described(
            &[
                ("fixture:panel/pin_code".into(), Value::Null, 1),
                (
                    "fixture:panel/message".into(),
                    Value::Text(r#"{"settings.pin":null}"#.into()),
                    2,
                ),
                (public.into(), Value::Bool(true), 3),
            ],
            false,
            Some(&|point| {
                assert_eq!(point, public, "a private row reached the floor resolver");
                floors.set(floors.get() + 1);
                Floors {
                    first: 30,
                    certain: 30,
                }
            }),
            &|point| {
                assert_eq!(point, public, "a private row reached metadata resolution");
                calls.set(calls.get() + 1);
                Some(PointMetadata {
                    family: crate::policy::Family::States,
                    unit: None,
                })
            },
        )
        .unwrap();
    assert_eq!(calls.get(), 1);
    assert_eq!(floors.get(), 1);
    assert_eq!(fixture.store.points().unwrap(), [(1, public.to_owned())]);
    assert_eq!(metadata_for(&fixture, public), ("states".into(), None));
    for table in [
        "catalog",
        "samples",
        "retention",
        "outbox",
        "export_journal",
    ] {
        assert_eq!(
            table_size(&fixture, table),
            1,
            "private row reached {table}"
        );
    }
    let next: i64 = fixture
        .hot
        .reader()
        .unwrap()
        .query_row("SELECT next_seq FROM meta", (), |row| row.get(0))
        .unwrap();
    assert_eq!(next, 2, "a private row consumed an export sequence");
    assert_eq!(
        fixture.store.series(public, 0, 10, 10).unwrap().raw,
        [(3, Value::Bool(true))]
    );
    assert!(!fixture.store.suspended().unwrap());
}

#[test]
fn an_absent_description_never_erases_known_catalog_metadata() {
    let fixture = Fixture::new();
    fixture
        .store
        .record_described(&[(point(), Value::Int(1), 1)], false, None, &|_| None)
        .unwrap();
    assert_eq!(
        metadata_for(&fixture, point().as_str()),
        ("unknown".into(), None)
    );
    fixture
        .store
        .record_described(&[(point(), Value::Int(2), 2)], false, None, &|_| {
            Some(PointMetadata {
                family: crate::policy::Family::Climate,
                unit: Some("°C".into()),
            })
        })
        .unwrap();
    assert_eq!(
        metadata_for(&fixture, point().as_str()),
        ("climate".into(), Some("°C".into()))
    );
    fixture
        .store
        .record_described(&[(point(), Value::Int(3), 3)], false, None, &|_| None)
        .unwrap();
    assert_eq!(
        metadata_for(&fixture, point().as_str()),
        ("climate".into(), Some("°C".into()))
    );
    assert_eq!(
        fixture
            .store
            .series(point().as_str(), 0, 10, 10)
            .unwrap()
            .raw,
        [(1, Value::Int(1)), (2, Value::Int(2)), (3, Value::Int(3))]
    );
}

#[test]
fn a_known_description_without_a_unit_clears_the_previous_unit() {
    let fixture = Fixture::new();
    fixture
        .store
        .record_described(&[(point(), Value::Int(1), 1)], false, None, &|_| {
            Some(PointMetadata {
                family: crate::policy::Family::Climate,
                unit: Some("°C".into()),
            })
        })
        .unwrap();
    assert_eq!(
        metadata_for(&fixture, point().as_str()),
        ("climate".into(), Some("°C".into()))
    );
    fixture
        .store
        .record_described(&[(point(), Value::Bool(true), 2)], false, None, &|_| {
            Some(PointMetadata {
                family: crate::policy::Family::States,
                unit: None,
            })
        })
        .unwrap();
    assert_eq!(
        metadata_for(&fixture, point().as_str()),
        ("states".into(), None)
    );
    assert_eq!(
        fixture
            .store
            .series(point().as_str(), 0, 10, 10)
            .unwrap()
            .raw,
        [(1, Value::Int(1)), (2, Value::Bool(true))]
    );
}

#[test]
fn a_refusal_that_lasts_is_logged_once_and_still_outdates_every_plan() {
    let fixture = Fixture::new();
    let logged = || -> i64 {
        fixture
            .hot
            .reader()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM retention_log WHERE kind='suspended'",
                (),
                |row| row.get(0),
            )
            .unwrap()
    };
    let before = fixture.store.guard().unwrap();
    // A full export journal refuses one batch after the other.
    for _ in 0..3 {
        let beyond = 1_u64 << 44;
        fixture
            .store
            .insert(&[(point(), Value::Int(1), beyond)], false)
            .unwrap_err();
    }
    let after = fixture.store.guard().unwrap();
    assert!(!before.suspended && after.suspended);
    assert_eq!(after.generation, before.generation + 3);
    assert_eq!(logged(), 1);
}

#[test]
fn a_failed_metadata_update_rolls_back_the_batch_and_suspends_purges() {
    use std::cell::Cell;

    let fixture = Fixture::new();
    let id = fixture.rows(30);
    let cut = fixture.cut(id, 30);
    reject_metadata_unit(&fixture);
    let callbacks = Cell::new(0);
    let floors = Cell::new(0);
    let fresh = "fixture:sensor/new";
    let error = fixture
        .store
        .record_described(
            &[
                (fresh.into(), Value::Int(2), 100),
                (point(), Value::Int(3), 101),
            ],
            false,
            Some(&|name| {
                assert_eq!(name, fresh, "the failing UPDATE reached the floor resolver");
                floors.set(floors.get() + 1);
                Floors {
                    first: 90,
                    certain: 90,
                }
            }),
            &|name| {
                callbacks.set(callbacks.get() + 1);
                let unit = if name == fresh {
                    "°C"
                } else {
                    assert_eq!(name, point().as_str());
                    "rejected-unit"
                };
                Some(PointMetadata {
                    family: crate::policy::Family::Climate,
                    unit: Some(unit.into()),
                })
            },
        )
        .unwrap_err();
    assert!(matches!(error, HistoryError::Hot(_)));
    // The second row reached metadata after its catalog lookup. Its floor
    // callback was not reached: the only fallible operation between them is
    // the real UPDATE rejected by the unit CHECK, not a setup failure.
    assert_eq!(callbacks.get(), 2);
    assert_eq!(floors.get(), 1);
    assert_transaction_closed(&fixture);
    assert_eq!(
        fixture.store.points().unwrap(),
        [(id, point().as_str().to_owned())]
    );
    assert_eq!(
        metadata_for(&fixture, point().as_str()),
        ("unknown".into(), None)
    );
    assert_eq!(fixture.store.floors().unwrap().unwrap()[&id], 30);
    assert_eq!(
        lock(&fixture.store.ids).len(),
        1,
        "rolled back ID leaked into the cache"
    );
    for (table, count) in [
        ("catalog", 1),
        ("samples", 21),
        ("retention", 1),
        ("outbox", 21),
        ("export_journal", 21),
    ] {
        assert_eq!(
            table_size(&fixture, table),
            count,
            "rollback lost in {table}"
        );
    }
    let reader = fixture.hot.reader().unwrap();
    let next: i64 = reader
        .query_row("SELECT next_seq FROM meta", (), |row| row.get(0))
        .unwrap();
    assert_eq!(next, 22);
    let suspended: bool = reader
        .query_row("SELECT suspended FROM retention_guard", (), |row| {
            row.get(0)
        })
        .unwrap();
    assert!(
        suspended,
        "the failure must be suspended durably before returning"
    );
    assert_eq!(fixture.store.prune(&[cut], 5, || {}).unwrap(), 0);
    assert_eq!(
        fixture
            .store
            .series(point().as_str(), 0, 200, 100)
            .unwrap()
            .total,
        21
    );
}

#[test]
fn a_failed_publication_catalog_update_rolls_back_its_floor_and_suspends_purges() {
    let fixture = Fixture::new();
    let id = fixture.rows(30);
    let cut = fixture.cut(id, 30);
    let writer = fixture.hot.writer();
    {
        let mut conn = lock(&writer);
        let tx = conn.transaction().unwrap();
        tx.execute_batch("ALTER TABLE catalog RENAME TO old_catalog;
            CREATE TABLE catalog(id INTEGER PRIMARY KEY,point TEXT NOT NULL UNIQUE,family TEXT NOT NULL CHECK(family<>'climate'),unit TEXT,hot_days INTEGER) STRICT;
            INSERT INTO catalog SELECT * FROM old_catalog;
            DROP TABLE old_catalog;").unwrap();
        tx.commit().unwrap();
    }
    let before: i64 = fixture
        .hot
        .reader()
        .unwrap()
        .query_row("SELECT next_seq FROM meta", (), |r| r.get(0))
        .unwrap();
    let result = fixture.store.raise_described_floors(
        &[(
            point().as_str().to_owned(),
            Observed {
                days: 90,
                generation: 0,
            },
        )],
        &|_| 90,
        &|_| {
            Some(crate::store::PointMetadata {
                family: crate::policy::Family::Climate,
                unit: Some("°C".into()),
            })
        },
    );
    assert!(
        result.is_err(),
        "the real catalog constraint must reject the publication"
    );
    assert_eq!(
        fixture.store.floors().unwrap().unwrap()[&id],
        30,
        "the preceding floor update must roll back"
    );
    assert!(fixture.store.suspended().unwrap());
    assert_eq!(fixture.store.prune(&[cut], 5, || {}).unwrap(), 0);
    let after: i64 = fixture
        .hot
        .reader()
        .unwrap()
        .query_row("SELECT next_seq FROM meta", (), |r| r.get(0))
        .unwrap();
    assert_eq!(before, after);
}

fn assert_transaction_closed(fixture: &Fixture) {
    assert!(
        fixture
            .hot
            .writer()
            .lock()
            .unwrap()
            .is_autocommit()
            .unwrap()
    );
}
