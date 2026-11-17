//! Requested-layout accounting only; never linked into the production broker.
use super::*;
use bytes::Bytes;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

#[derive(Clone, Copy, Default)]
struct Totals {
    live: usize,
    peak: usize,
    requested: usize,
    reallocations: usize,
    moved: usize,
    overlap_upper: usize,
}
thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    static FORCE_MOVE: Cell<bool> = const { Cell::new(false) };
    static TOTALS: Cell<Totals> = const { Cell::new(Totals {
        live: 0, peak: 0, requested: 0, reallocations: 0, moved: 0, overlap_upper: 0
    }) };
}
fn account(change: impl FnOnce(&mut Totals)) {
    if ENABLED.try_with(Cell::get).unwrap_or(false) {
        TOTALS.with(|cell| {
            let mut totals = cell.get();
            change(&mut totals);
            totals.peak = totals.peak.max(totals.live);
            cell.set(totals);
        });
    }
}
struct ProfileAllocator;
#[global_allocator]
static ALLOCATOR: ProfileAllocator = ProfileAllocator;
// SAFETY: System receives the original layouts; forced moves preserve alignment and bytes.
unsafe impl GlobalAlloc for ProfileAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { System.alloc(layout) };
        if !pointer.is_null() {
            account(|t| {
                t.live += layout.size();
                t.requested += layout.size();
            });
        }
        pointer
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { System.alloc_zeroed(layout) };
        if !pointer.is_null() {
            account(|t| {
                t.live += layout.size();
                t.requested += layout.size();
            });
        }
        pointer
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        account(|t| t.live -= layout.size());
        unsafe { System.dealloc(pointer, layout) };
    }
    unsafe fn realloc(&self, pointer: *mut u8, old: Layout, size: usize) -> *mut u8 {
        let forced = ENABLED.try_with(Cell::get).unwrap_or(false)
            && FORCE_MOVE.try_with(Cell::get).unwrap_or(false);
        let replacement = if forced {
            let layout = Layout::from_size_align(size, old.align()).unwrap();
            let replacement = unsafe { System.alloc(layout) };
            if !replacement.is_null() {
                // The two allocations are simultaneously live here, before copying/freeing.
                account(|t| {
                    t.live += size;
                    t.requested += size;
                });
                unsafe {
                    std::ptr::copy_nonoverlapping(pointer, replacement, old.size().min(size));
                    System.dealloc(pointer, old);
                }
                account(|t| t.live -= old.size());
            }
            replacement
        } else {
            unsafe { System.realloc(pointer, old, size) }
        };
        if !replacement.is_null() {
            account(|t| {
                t.reallocations += 1;
                t.moved += usize::from(replacement != pointer);
                if !forced {
                    // This is an upper bound, not an observation of System's internal peak.
                    t.overlap_upper = t.overlap_upper.max(t.live + size);
                    t.live = t.live - old.size() + size;
                    t.requested += size;
                }
            });
        }
        replacement
    }
}
fn report(case: &str, label: &str, forced: bool, log: Option<&CommitLog<PublishData>>) {
    ENABLED.with(|v| v.set(false));
    let totals = TOTALS.with(Cell::get);
    let capacity = log.map_or(0, CommitLog::storage_capacity_176);
    let logical = log.map_or(0, CommitLog::size);
    let segments = log.map_or(0, CommitLog::len);
    println!("ALLOCATION_176 {{\"case\":\"{case}\",\"step\":\"{label}\",\"forced_move\":{forced},\"record_size\":{},\"capacity\":{capacity},\"logical_bytes\":{logical},\"segments\":{segments},\"live\":{},\"peak_observed\":{},\"requested\":{},\"reallocations\":{},\"moved\":{},\"overlap_upper\":{}}}", std::mem::size_of::<PublishData>(), totals.live, totals.peak, totals.requested, totals.reallocations, totals.moved, totals.overlap_upper);
    ENABLED.with(|v| v.set(true));
}
#[test]
fn loaded_record_storage_reports_retention_and_reallocation_overlap() {
    for (case, topic, payload) in [
        ("tiny_storage_only", &b"x"[..], &b"z"[..]),
        (
            "scoped_small_packet",
            &b"moli/v1/val/fixture"[..],
            &b"z"[..],
        ),
        (
            "scoped_256_packet",
            &b"moli/v1/val/fixture"[..],
            &[0_u8; 256][..],
        ),
    ] {
        for forced in [false, true] {
            profile_case(case, topic, payload, forced);
        }
    }
}
fn profile_case(case: &str, topic: &'static [u8], payload: &'static [u8], forced: bool) {
    TOTALS.with(|v| v.set(Totals::default()));
    FORCE_MOVE.with(|v| v.set(forced));
    ENABLED.with(|v| v.set(true));
    let mut log = CommitLog::<PublishData>::new(16_384, 2).unwrap();
    report(case, "empty", forced, Some(&log));
    for index in 1..=10_000 {
        let record = PublishData {
            publish: Publish::new(
                Bytes::from_static(topic),
                Bytes::from_static(payload),
                false,
            ),
            properties: None,
            timestamp: Instant::now(),
        };
        assert_eq!(record.size(), 4 + topic.len() + payload.len());
        log.append(record);
        if [
            1, 4, 5, 512, 1024, 1025, 2048, 2049, 2731, 2732, 4097, 5463, 8194, 10_000,
        ]
        .contains(&index)
        {
            ENABLED.with(|v| v.set(false));
            let label = index.to_string();
            report(case, &label, forced, Some(&log));
            ENABLED.with(|v| v.set(false));
            drop(label);
            ENABLED.with(|v| v.set(true));
        }
    }
    drop(log);
    ENABLED.with(|v| v.set(false));
    assert_eq!(
        TOTALS.with(Cell::get).live,
        0,
        "all recorded layouts released"
    );
    report(case, "destroyed", forced, None);
    ENABLED.with(|v| v.set(false));
}
