use super::*;
use crate::periodic::{Basis, Change, Cycle, Definition, Input, Rejected, Source, Tariff};
use rusqlite::params;

const H: u64 = crate::meter::HOUR_MS;

fn definition(source: Source) -> Definition {
    Definition {
        id: "synthetic".into(),
        cycle: Cycle::Day,
        timezone: "Europe/Paris".into(),
        source,
        basis: Basis::Measured,
    }
}

fn at(text: &str) -> u64 {
    u64::try_from(text.parse::<jiff::Timestamp>().unwrap().as_millisecond()).unwrap()
}

fn input(sequence: u64, ts: u64, change: Change) -> Input {
    Input {
        sequence,
        ts,
        change,
    }
}

fn sample(sequence: u64, ts: u64, kwh: f64) -> Input {
    input(sequence, ts, Change::Sample { kwh })
}

fn tariff(sequence: u64, ts: u64, name: &str, price: f64) -> Input {
    input(
        sequence,
        ts,
        Change::Tariff(Tariff {
            name: Some(name.into()),
            price_per_kwh: Some(price),
        }),
    )
}

fn rows(store: &Store, def: &Definition) -> Vec<crate::periodic::Balance> {
    store.periodic_balances(def, 0, i64::MAX as u64).unwrap()
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-9, "{actual} != {expected}");
}

#[test]
fn periodic_cumulative_splits_at_local_cycle_and_tariff_boundaries() {
    let store = Store::memory();
    let def = definition(Source::Cumulative);
    let start = at("2026-01-01T22:00:00Z");
    store
        .periodic_apply(&def, &tariff(1, start, "off_peak", 0.1))
        .unwrap();
    store.periodic_apply(&def, &sample(2, start, 10.0)).unwrap();
    store
        .periodic_apply(&def, &tariff(3, start + H / 2, "peak", 0.2))
        .unwrap();
    let receipt = store
        .periodic_apply(&def, &sample(4, start + 2 * H, 14.0))
        .unwrap();
    let balances = rows(&store, &def);
    assert_eq!(balances.len(), 3);
    let first = at("2025-12-31T23:00:00Z");
    let second = start + H;
    let off = balances
        .iter()
        .find(|b| b.tariff.as_deref() == Some("off_peak"))
        .unwrap();
    assert_eq!(off.cycle_start, first);
    close(off.consumed_kwh, 1.0);
    close(off.cost.unwrap(), 0.1);
    let peak: Vec<_> = balances
        .iter()
        .filter(|b| b.tariff.as_deref() == Some("peak"))
        .collect();
    close(peak[0].consumed_kwh, 1.0);
    close(peak[1].consumed_kwh, 2.0);
    close(peak.iter().map(|b| b.cost.unwrap()).sum(), 0.6);
    assert_eq!(receipt.state.cycle_start, second);
    assert!(balances.iter().all(|b| b.allocation_estimated));
}

#[test]
fn periodic_days_follow_both_dst_changes_without_extra_consumption() {
    for (start, boundary, end, hours) in [
        (
            "2026-03-28T23:00:00Z",
            "2026-03-29T22:00:00Z",
            "2026-03-29T23:00:00Z",
            23.0,
        ),
        (
            "2026-10-24T22:00:00Z",
            "2026-10-25T23:00:00Z",
            "2026-10-26T00:00:00Z",
            25.0,
        ),
    ] {
        let store = Store::memory();
        let def = definition(Source::Cumulative);
        store
            .periodic_apply(&def, &sample(1, at(start), 0.0))
            .unwrap();
        store
            .periodic_apply(&def, &sample(2, at(end), hours + 1.0))
            .unwrap();
        let balances = rows(&store, &def);
        assert_eq!(balances.len(), 2);
        close(balances[0].consumed_kwh, hours);
        close(balances[1].consumed_kwh, 1.0);
        assert_eq!(balances[1].cycle_start, at(boundary));
    }
}

#[test]
fn periodic_month_boundary_delta_belongs_to_the_new_cycle() {
    let store = Store::memory();
    let mut def = definition(Source::Delta);
    def.cycle = Cycle::Month;
    let boundary = at("2026-02-28T23:00:00Z");
    store
        .periodic_apply(&def, &sample(1, boundary - 1, 2.0))
        .unwrap();
    store
        .periodic_apply(&def, &sample(2, boundary, 3.0))
        .unwrap();
    let balances = rows(&store, &def);
    assert_eq!(balances.len(), 2);
    assert_eq!(balances[1].cycle_start, boundary);
    close(balances[1].consumed_kwh, 3.0);
}

#[test]
fn periodic_retries_conflicts_disorder_and_missing_sequences_do_not_consume_twice() {
    let store = Store::memory();
    let def = definition(Source::Delta);
    let event = sample(1, 2 * H, 2.0);
    assert!(!store.periodic_apply(&def, &event).unwrap().duplicate);
    assert!(store.periodic_apply(&def, &event).unwrap().duplicate);
    for invalid in [
        sample(1, 2 * H, 3.0),
        sample(3, 3 * H, 1.0),
        sample(2, H, 1.0),
    ] {
        assert!(store.periodic_apply(&def, &invalid).is_err());
    }
    // Two intentional, equal deltas at one instant have distinct sequences.
    store.periodic_apply(&def, &sample(2, 2 * H, 2.0)).unwrap();
    assert!(store.periodic_apply(&def, &event).is_err());
    close(rows(&store, &def)[0].consumed_kwh, 4.0);
    assert_eq!(store.periodic_state(&def).unwrap().unwrap().sequence, 2);
}

#[test]
fn periodic_source_decrease_requires_an_explicit_reset() {
    let store = Store::memory();
    let def = definition(Source::Cumulative);
    store.periodic_apply(&def, &sample(1, H, 100.0)).unwrap();
    assert!(matches!(
        store.periodic_apply(&def, &sample(2, 2 * H, 1.0)),
        Err(EnergyError::Periodic(Rejected::SourceDecrease))
    ));
    store
        .periodic_apply(&def, &input(2, 2 * H, Change::Reset { kwh: 1.0 }))
        .unwrap();
    store.periodic_apply(&def, &sample(3, 3 * H, 3.0)).unwrap();
    close(rows(&store, &def)[0].consumed_kwh, 2.0);
    assert_eq!(store.periodic_state(&def).unwrap().unwrap().resets, 1);
}

#[test]
fn periodic_signed_correction_targets_old_cycle_without_moving_the_source_anchor() {
    let store = Store::memory();
    let def = definition(Source::Cumulative);
    let start = at("2026-01-01T21:00:00Z");
    store
        .periodic_apply(&def, &tariff(1, start, "base", 0.2))
        .unwrap();
    store.periodic_apply(&def, &sample(2, start, 10.0)).unwrap();
    store
        .periodic_apply(&def, &sample(3, start + H, 12.0))
        .unwrap();
    let cycle_start = rows(&store, &def)[0].cycle_start;
    store
        .periodic_apply(
            &def,
            &input(
                4,
                start + 3 * H,
                Change::Correction {
                    cycle_start,
                    tariff: Some("base".into()),
                    kwh: -0.5,
                    cost: Some(-0.1),
                },
            ),
        )
        .unwrap();
    let source = store.periodic_state(&def).unwrap().unwrap();
    assert_eq!(source.source_kwh, Some(12.0));
    store
        .periodic_apply(&def, &sample(5, start + 4 * H, 13.0))
        .unwrap();
    let balances = rows(&store, &def);
    close(balances.iter().map(|b| b.consumed_kwh).sum(), 3.0);
    close(balances.iter().map(|b| b.correction_kwh).sum(), -0.5);
    close(balances.iter().map(|b| b.cost.unwrap()).sum(), 0.5);
}

#[test]
fn periodic_unknown_tariff_and_missing_telemetry_are_not_zero_measurements() {
    let store = Store::memory();
    let def = definition(Source::Cumulative);
    store.periodic_apply(&def, &sample(1, H, 5.0)).unwrap();
    assert!(
        rows(&store, &def).is_empty(),
        "an anchor is not a zero interval"
    );
    store
        .periodic_apply(&def, &input(2, 2 * H, Change::Gap))
        .unwrap();
    assert!(!store.periodic_state(&def).unwrap().unwrap().available);
    assert!(rows(&store, &def).is_empty());
    store
        .periodic_apply(&def, &tariff(3, 3 * H, "base", 0.2))
        .unwrap();
    store.periodic_apply(&def, &sample(4, 5 * H, 9.0)).unwrap();
    let balances = rows(&store, &def);
    let unknown = balances.iter().find(|b| b.tariff.is_none()).unwrap();
    close(unknown.consumed_kwh, 2.0);
    assert_eq!(unknown.cost, None);
    close(balances.iter().map(|b| b.consumed_kwh).sum(), 4.0);
    let state = store.periodic_state(&def).unwrap().unwrap();
    assert!(state.available);
    assert_eq!(state.gaps, 1);
    store.periodic_apply(&def, &sample(5, 6 * H, 9.0)).unwrap();
    assert_eq!(
        store.periodic_state(&def).unwrap().unwrap().source_kwh,
        Some(9.0)
    );
}

#[test]
fn periodic_delta_zero_is_observed_and_estimates_stay_out_of_existing_totals() {
    let store = Store::memory();
    let mut def = definition(Source::Delta);
    def.basis = Basis::Estimated;
    store.periodic_apply(&def, &sample(1, H, 0.0)).unwrap();
    let balances = rows(&store, &def);
    assert_eq!(balances.len(), 1);
    assert_eq!(balances[0].basis, Basis::Estimated);
    assert_eq!(balances[0].cost, Some(0.0));
    store.periodic_apply(&def, &sample(2, 2 * H, 10.0)).unwrap();
    assert!(store.hours(0, 24 * H).unwrap().is_empty());
    assert!(store.last_readings().unwrap().is_empty());
}

#[test]
fn periodic_definition_change_and_non_finite_values_are_rejected_without_mutation() {
    let store = Store::memory();
    let mut def = definition(Source::Delta);
    store.periodic_apply(&def, &sample(1, H, 1.0)).unwrap();
    for kwh in [f64::NAN, f64::INFINITY, -1.0] {
        assert!(store.periodic_apply(&def, &sample(2, 2 * H, kwh)).is_err());
    }
    def.timezone = "UTC".into();
    assert!(store.periodic_apply(&def, &sample(2, 2 * H, 1.0)).is_err());
    def.timezone = "Europe/Paris".into();
    assert_eq!(store.periodic_state(&def).unwrap().unwrap().sequence, 1);
    close(rows(&store, &def)[0].consumed_kwh, 1.0);
}

#[test]
fn periodic_storage_failure_rolls_back_balance_and_receipt_before_retry() {
    let store = Store::memory();
    let def = definition(Source::Delta);
    store.periodic_apply(&def, &sample(1, H, 1.0)).unwrap();
    store.conn().execute_batch("CREATE TRIGGER fail_periodic_state BEFORE UPDATE ON periodic_state BEGIN SELECT RAISE(ABORT, 'synthetic failure'); END;").unwrap();
    let next = sample(2, 2 * H, 2.0);
    assert!(store.periodic_apply(&def, &next).is_err());
    close(rows(&store, &def)[0].consumed_kwh, 1.0);
    assert_eq!(store.periodic_state(&def).unwrap().unwrap().sequence, 1);
    store
        .conn()
        .execute_batch("DROP TRIGGER fail_periodic_state;")
        .unwrap();
    assert!(!store.periodic_apply(&def, &next).unwrap().duplicate);
    assert!(store.periodic_apply(&def, &next).unwrap().duplicate);
    close(rows(&store, &def)[0].consumed_kwh, 3.0);
}

#[test]
fn periodic_file_reopen_restores_pending_tariff_anchor_and_last_receipt() {
    static FILE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "moli-periodic-{}-{}.db",
        std::process::id(),
        FILE.fetch_add(1, Relaxed)
    ));
    let def = definition(Source::Cumulative);
    let next = sample(4, 4 * H, 13.0);
    {
        let store = Store::open(&path).unwrap();
        store
            .periodic_apply(&def, &tariff(1, H, "off_peak", 0.1))
            .unwrap();
        store.periodic_apply(&def, &sample(2, H, 10.0)).unwrap();
        store
            .periodic_apply(&def, &tariff(3, 2 * H, "peak", 0.2))
            .unwrap();
    }
    {
        let store = Store::open(&path).unwrap();
        store.periodic_apply(&def, &next).unwrap();
        close(
            rows(&store, &def).iter().map(|b| b.cost.unwrap()).sum(),
            0.5,
        );
    }
    let store = Store::open(&path).unwrap();
    assert!(store.periodic_apply(&def, &next).unwrap().duplicate);
    close(rows(&store, &def).iter().map(|b| b.consumed_kwh).sum(), 3.0);
    drop(store);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn periodic_concurrent_identical_events_commit_only_once() {
    let store = std::sync::Arc::new(Store::memory());
    let def = definition(Source::Delta);
    let event = sample(1, H, 2.0);
    let results = std::thread::scope(|scope| {
        let a = scope.spawn(|| store.periodic_apply(&def, &event).unwrap());
        let b = scope.spawn(|| store.periodic_apply(&def, &event).unwrap());
        [a.join().unwrap().duplicate, b.join().unwrap().duplicate]
    });
    assert_ne!(results[0], results[1]);
    close(rows(&store, &def)[0].consumed_kwh, 2.0);
}

#[test]
fn periodic_pending_tariffs_are_bounded_without_eviction_or_receipt_advance() {
    let store = Store::memory();
    let def = definition(Source::Cumulative);
    store.periodic_apply(&def, &sample(1, H, 0.0)).unwrap();
    for i in 1..crate::periodic::MAX_TARIFF_CHANGES {
        let i = u64::try_from(i).unwrap();
        store
            .periodic_apply(&def, &tariff(i + 1, H + i, &format!("rate_{i}"), 0.1))
            .unwrap();
    }
    let sequence = u64::try_from(crate::periodic::MAX_TARIFF_CHANGES).unwrap();
    assert!(matches!(
        store.periodic_apply(&def, &tariff(sequence + 1, 2 * H, "overflow", 0.1)),
        Err(EnergyError::Periodic(Rejected::Limit))
    ));
    assert_eq!(
        store.periodic_state(&def).unwrap().unwrap().sequence,
        sequence
    );
    assert!(rows(&store, &def).is_empty());
    store
        .periodic_apply(&def, &sample(sequence + 1, 2 * H, 1.0))
        .unwrap();
    close(rows(&store, &def).iter().map(|b| b.consumed_kwh).sum(), 1.0);
}

#[test]
fn periodic_huge_calendar_gap_is_rejected_without_partial_balances() {
    let store = Store::memory();
    let def = definition(Source::Cumulative);
    store
        .periodic_apply(&def, &sample(1, at("2020-01-01T00:00:00Z"), 0.0))
        .unwrap();
    assert!(matches!(
        store.periodic_apply(&def, &sample(2, at("2026-01-01T00:00:00Z"), 100.0)),
        Err(EnergyError::Periodic(Rejected::Limit))
    ));
    assert!(rows(&store, &def).is_empty());
    assert_eq!(store.periodic_state(&def).unwrap().unwrap().sequence, 1);
}

#[test]
fn periodic_unknown_correction_and_overflow_leave_no_receipt() {
    let store = Store::memory();
    let def = definition(Source::Delta);
    store.periodic_apply(&def, &sample(1, H, f64::MAX)).unwrap();
    let state = store.periodic_state(&def).unwrap().unwrap();
    assert!(
        store
            .periodic_apply(
                &def,
                &input(
                    2,
                    2 * H,
                    Change::Correction {
                        cycle_start: state.cycle_start,
                        tariff: Some("absent".into()),
                        kwh: -1.0,
                        cost: None,
                    }
                )
            )
            .is_err()
    );
    assert!(
        store
            .periodic_apply(&def, &sample(2, 2 * H, f64::MAX))
            .is_err()
    );
    assert_eq!(store.periodic_state(&def).unwrap().unwrap(), state);
    close(rows(&store, &def)[0].consumed_kwh, f64::MAX);
}

#[test]
fn periodic_unknown_cost_remains_unknown_after_later_priced_consumption() {
    let store = Store::memory();
    let def = definition(Source::Delta);
    store
        .periodic_apply(
            &def,
            &input(
                1,
                H,
                Change::Tariff(Tariff {
                    name: Some("base".into()),
                    price_per_kwh: None,
                }),
            ),
        )
        .unwrap();
    store.periodic_apply(&def, &sample(2, H, 1.0)).unwrap();
    store
        .periodic_apply(&def, &tariff(3, 2 * H, "base", 0.2))
        .unwrap();
    store.periodic_apply(&def, &sample(4, 2 * H, 2.0)).unwrap();
    close(rows(&store, &def)[0].consumed_kwh, 3.0);
    assert_eq!(rows(&store, &def)[0].cost, None);
}

#[test]
fn periodic_cycle_advance_without_samples_does_not_create_zero_rows() {
    let store = Store::memory();
    let def = definition(Source::Delta);
    let receipt = store
        .periodic_apply(&def, &input(1, at("2026-03-29T22:00:00Z"), Change::Advance))
        .unwrap();
    assert_eq!(receipt.state.cycle_start, at("2026-03-29T22:00:00Z"));
    assert!(!receipt.state.available);
    assert!(rows(&store, &def).is_empty());
    store
        .periodic_apply(&def, &sample(2, receipt.state.ts, 0.0))
        .unwrap();
    assert_eq!(rows(&store, &def).len(), 1);
}

#[test]
fn periodic_meter_limit_and_bounded_work_budget() {
    let store = Store::memory();
    let mut def = definition(Source::Delta);
    let started = std::time::Instant::now();
    for i in 0..crate::periodic::MAX_METERS {
        def.id = format!("synthetic_{i}");
        store.periodic_apply(&def, &sample(1, H, 1.0)).unwrap();
    }
    eprintln!(
        "periodic: {} counters admitted in {:?} (native debug, in-memory SQLite; no fsync or production budget claim)",
        crate::periodic::MAX_METERS,
        started.elapsed()
    );
    def.id = "overflow".into();
    assert!(matches!(
        store.periodic_apply(&def, &sample(1, H, 1.0)),
        Err(EnergyError::Periodic(Rejected::Limit))
    ));
    assert!(store.periodic_state(&def).unwrap().is_none());
    def.id = "synthetic_0".into();
    store.periodic_apply(&def, &sample(2, 2 * H, 2.0)).unwrap();
    close(rows(&store, &def)[0].consumed_kwh, 3.0);
}

#[test]
fn periodic_balance_read_limit_returns_an_error_instead_of_partial_totals() {
    let store = Store::memory();
    let mut def = definition(Source::Delta);
    def.timezone = "UTC".into();
    store.periodic_apply(&def, &sample(1, H, 0.0)).unwrap();
    store
        .conn()
        .execute(
            "WITH RECURSIVE days(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM days WHERE n < ?1)
         INSERT INTO periodic_balance (meter, cycle, tariff, consumed, correction, cost, estimated)
         SELECT ?2, n * 86400000, '', 1.0, 0.0, NULL, 0 FROM days",
            params![
                i64::try_from(crate::periodic::MAX_BALANCES).unwrap(),
                def.id
            ],
        )
        .unwrap();
    assert!(matches!(
        store.periodic_balances(&def, 0, i64::MAX as u64),
        Err(EnergyError::Periodic(Rejected::Limit))
    ));
    assert_eq!(store.periodic_balances(&def, 0, 24 * H).unwrap().len(), 1);
}

#[test]
fn periodic_durability_restores_connection_policy_on_success_and_failure() {
    for policy in ["NORMAL", "FULL"] {
        let store = Store::memory();
        let def = definition(Source::Delta);
        store
            .conn()
            .pragma_update(None, "synchronous", policy)
            .unwrap();
        let mode = || {
            store
                .conn()
                .pragma_query_value(None, "synchronous", |r| r.get::<_, i64>(0))
                .unwrap()
        };
        let before = mode();
        store.periodic_apply(&def, &sample(1, H, 1.0)).unwrap();
        assert_eq!(
            mode(),
            before,
            "periodic writes must preserve the previous connection policy"
        );
        store.conn().execute_batch("CREATE TRIGGER fail_periodic_policy BEFORE UPDATE ON periodic_state BEGIN SELECT RAISE(ABORT, 'synthetic failure'); END;").unwrap();
        assert!(store.periodic_apply(&def, &sample(2, 2 * H, 2.0)).is_err());
        assert_eq!(
            mode(),
            before,
            "failure must also restore the connection policy"
        );
        close(rows(&store, &def)[0].consumed_kwh, 1.0);
        assert_eq!(store.periodic_state(&def).unwrap().unwrap().sequence, 1);
    }
}

#[test]
fn periodic_commit_failure_never_acknowledges_or_advances_the_consumed_input() {
    let store = Store::memory();
    let def = definition(Source::Delta);
    store.periodic_apply(&def, &sample(1, H, 1.0)).unwrap();
    // This constraint is deferred: both balance and state writes succeed,
    // and SQLite rejects COMMIT itself. No mocked storage acknowledgement.
    store
        .conn()
        .execute_batch(
            "PRAGMA foreign_keys = ON;
         CREATE TABLE periodic_commit_parent (id INTEGER PRIMARY KEY);
         CREATE TABLE periodic_commit_child (
            parent INTEGER REFERENCES periodic_commit_parent(id) DEFERRABLE INITIALLY DEFERRED
         );
         CREATE TRIGGER fail_periodic_commit AFTER UPDATE ON periodic_state
         BEGIN INSERT INTO periodic_commit_child VALUES (1); END;",
        )
        .unwrap();
    let next = sample(2, 2 * H, 2.0);
    let error = store.periodic_apply(&def, &next).unwrap_err();
    assert!(
        matches!(error, EnergyError::Sql(rusqlite::Error::SqliteFailure(ref e, _))
        if e.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY)
    );
    close(rows(&store, &def)[0].consumed_kwh, 1.0);
    assert_eq!(store.periodic_state(&def).unwrap().unwrap().sequence, 1);
    let staged: i64 = store
        .conn()
        .query_row("SELECT count(*) FROM periodic_commit_child", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(staged, 0, "failed commit must roll back every staged write");
    store
        .conn()
        .execute_batch("DROP TRIGGER fail_periodic_commit")
        .unwrap();
    assert!(!store.periodic_apply(&def, &next).unwrap().duplicate);
    assert!(store.periodic_apply(&def, &next).unwrap().duplicate);
    close(rows(&store, &def)[0].consumed_kwh, 3.0);
}
