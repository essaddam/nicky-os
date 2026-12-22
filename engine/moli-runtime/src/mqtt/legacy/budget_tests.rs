//! § 3 and § 4 of the admission model: atomic local and global check,
//! two refusal causes, release at the real drop.
use super::*;

#[test]
fn a_reservation_pays_the_source_and_the_installation_and_its_drop_releases_both() {
    let book = BudgetBook::new(1_000, &[600, 600]);
    let charge = book.reserve(Payer::Source(0), 400).unwrap();
    assert_eq!(book.used(0), (400, 400));
    let moved = charge; // a move keeps the charge (§ 4)
    assert_eq!(book.used(0), (400, 400));
    drop(moved);
    assert_eq!(book.used(0), (0, 0));
}

#[test]
fn the_two_causes_are_distinct_and_a_refusal_changes_nothing() {
    let book = BudgetBook::new(1_000, &[600, 600]);
    let _a = book.reserve(Payer::Source(0), 500).unwrap();
    let local = book.reserve(Payer::Source(0), 200).unwrap_err();
    assert_eq!(local.cause, Cause::LocalCeiling);
    assert_eq!(
        (local.cost, local.local_free, local.global_free),
        (200, 100, 500)
    );
    let _b = book.reserve(Payer::Source(1), 450).unwrap();
    let common = book.reserve(Payer::Source(1), 100).unwrap_err();
    assert_eq!(common.cause, Cause::CommonCeiling);
    assert_eq!((common.local_free, common.global_free), (150, 50));
    // Neither refusal left a partial increment behind.
    assert_eq!(book.used(0), (950, 500));
    assert_eq!(book.used(1), (950, 450));
}

#[test]
fn a_common_charge_pays_only_the_installation() {
    let book = BudgetBook::new(100, &[10]);
    let common = book.reserve(Payer::Common, 60).unwrap();
    assert_eq!(book.used(0), (60, 0));
    assert_eq!(
        book.reserve(Payer::Common, 41).unwrap_err().cause,
        Cause::CommonCeiling
    );
    drop(common);
    assert_eq!(book.used(0), (0, 0));
}

#[test]
fn containers_grow_by_reservation_and_shrink_by_release() {
    let book = BudgetBook::new(1_000, &[300]);
    let mut container = book.reserve(Payer::Source(0), 100).unwrap();
    container.grow(150).unwrap();
    assert_eq!(container.amount(), 250);
    let refused = container.grow(100).unwrap_err();
    assert_eq!(refused.cause, Cause::LocalCeiling);
    assert_eq!(container.amount(), 250, "refused growth leaves the charge");
    container.shrink(200);
    assert_eq!(book.used(0), (50, 50));
    container.set(280).unwrap();
    container.set(10).unwrap();
    assert_eq!(book.used(0), (10, 10));
    container.shrink(u64::MAX);
    assert_eq!(container.amount(), 0);
}

#[test]
fn arithmetic_overflow_and_unknown_sources_are_refused_without_rounding() {
    let book = BudgetBook::unbounded();
    let _big = book.reserve(Payer::Source(0), u64::MAX - 1).unwrap();
    assert_eq!(
        book.reserve(Payer::Source(1), 2).unwrap_err().cause,
        Cause::Arithmetic
    );
    assert_eq!(
        book.reserve(Payer::Source(MAX_SOURCES), 1)
            .unwrap_err()
            .cause,
        Cause::UnknownSource
    );
    let unconfigured = BudgetBook::new(1_000, &[100]);
    assert_eq!(
        unconfigured.reserve(Payer::Source(1), 1).unwrap_err().cause,
        Cause::LocalCeiling,
        "a source without a local account has no room"
    );
}

#[test]
fn concurrent_reservations_never_exceed_either_ceiling() {
    let book = BudgetBook::new(10_000, &[4_000; 4]);
    let peak = Arc::new(std::sync::atomic::AtomicU64::new(0));
    std::thread::scope(|scope| {
        for source in 0..4 {
            let (book, peak) = (book.clone(), peak.clone());
            scope.spawn(move || {
                let mut held = Vec::new();
                for round in 0..2_000_u64 {
                    if let Ok(charge) = book.reserve(Payer::Source(source), 1 + round % 97) {
                        held.push(charge);
                    }
                    let (global, local) = book.used(source);
                    assert!(global <= 10_000 && local <= 4_000);
                    peak.fetch_max(global, std::sync::atomic::Ordering::Relaxed);
                    if held.len() > 40 {
                        held.drain(..20);
                    }
                }
            });
        }
    });
    assert_eq!(book.used(0), (0, 0));
    assert!(peak.load(std::sync::atomic::Ordering::Relaxed) > 0);
}
