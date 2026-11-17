//! Storage contract: allocation policy must not change records or cursors.
use super::*;
use serde_json::json;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Record {
    id: u64,
    bytes: usize,
}
impl Storage for Record {
    fn size(&self) -> usize {
        self.bytes
    }
}

// Introspection exists only in this unit-test build, never in the broker API.
impl<T: Storage + Clone> CommitLog<T> {
    pub(crate) fn storage_capacity_176(&self) -> usize {
        self.segments
            .iter()
            .map(|segment| segment.data.capacity())
            .sum()
    }
}

#[test]
fn empty_segments_do_not_reserve_record_storage() {
    let first: Segment<Record> = Segment::new();
    let rotated: Segment<Record> = Segment::with_offset(37);
    assert_eq!(
        first.data.capacity(),
        0,
        "empty initial segment must not reserve records"
    );
    assert_eq!(
        rotated.data.capacity(),
        0,
        "empty rotated segment must not reserve records"
    );
    assert_eq!((first.len(), first.size(), first.next_offset()), (0, 0, 0));
    assert_eq!(
        (rotated.len(), rotated.size(), rotated.next_offset()),
        (0, 0, 37)
    );
}

#[test]
fn records_survive_first_append_and_growth_past_the_old_reserve() {
    for offset in [0, 37] {
        let mut segment = if offset == 0 {
            Segment::new()
        } else {
            Segment::with_offset(offset)
        };
        let mut expected = Vec::new();
        for id in 0..4097u64 {
            let record = Record { id, bytes: 1 };
            expected.push(record.clone());
            segment.push(record);
            if [0, 1, 3, 4, 7, 8, 1023, 1024, 1025, 2047, 2048, 4095, 4096].contains(&id) {
                assert_eq!(segment.len(), id + 1);
                assert_eq!(segment.next_offset(), offset + id + 1);
                assert_eq!(segment.size(), id + 1);
                let mut out = Vec::new();
                let position = segment
                    .readv((9, offset), u64::MAX - offset - 4097, &mut out)
                    .unwrap();
                assert!(matches!(position,SegmentPosition::Done(end) if end==offset+id+1));
                assert_eq!(
                    out.iter().map(|(record, _)| record).collect::<Vec<_>>(),
                    expected.iter().collect::<Vec<_>>()
                );
                assert_eq!(
                    out.iter().map(|(_, cursor)| *cursor).collect::<Vec<_>>(),
                    (offset..=offset + id).map(|n| (9, n)).collect::<Vec<_>>()
                );
                assert_eq!(segment.last().unwrap(), *expected.last().unwrap());
                println!(
                    "STORAGE_176_TRACE {}",
                    json!({"case":"growth","offset":offset,"records":id+1,"next":segment.next_offset(),"size":segment.size(),"last":id})
                );
            }
        }
    }
}

#[test]
fn rotation_overflow_and_eviction_keep_exact_positions_and_contents() {
    let sizes = [400, 700, 1, 1500, 3, 1021, 1, 1024, 1];
    let segments = [0, 0, 1, 1, 2, 2, 3, 3, 4];
    let heads = [0, 0, 0, 0, 1, 1, 2, 2, 3];
    let first = [0, 0, 0, 0, 2, 2, 4, 4, 6];
    let totals = [400, 1100, 1101, 2601, 1504, 2525, 1025, 2049, 1026];
    let mut log = CommitLog::new(1024, 2).unwrap();
    assert_eq!(log.next_offset(), (0, 0));
    assert_eq!(log.last(), None);
    assert_eq!(log.memory_segments_count(), 1);
    let mut expected = Vec::new();
    for (id, bytes) in sizes.into_iter().enumerate() {
        let record = Record {
            id: id as u64,
            bytes,
        };
        expected.push(record.clone());
        let next = log.append(record);
        assert_eq!(next, (segments[id], id as u64 + 1));
        assert_eq!(log._head_and_tail(), (heads[id], segments[id]));
        assert_eq!(log.size(), totals[id]);
        assert_eq!(log.memory_segments_count(), if id < 2 { 1 } else { 2 });
        let mut out = Vec::new();
        let position = log.readv((0, 0), 99, &mut out).unwrap();
        assert_eq!(
            position,
            Position::Done {
                start: (heads[id], first[id] as u64),
                end: next
            }
        );
        assert_eq!(
            out.iter().map(|(r, _)| r).collect::<Vec<_>>(),
            expected[first[id]..].iter().collect::<Vec<_>>()
        );
        assert_eq!(
            out.iter().map(|(_, p)| *p).collect::<Vec<_>>(),
            (first[id]..=id)
                .map(|n| (segments[n], n as u64))
                .collect::<Vec<_>>()
        );
        println!(
            "STORAGE_176_TRACE {}",
            json!({"case":"rotation","append":id,"next":next,"head":heads[id],"size":log.size(),"position":format!("{position:?}"),"ids":out.iter().map(|(r,_)|r.id).collect::<Vec<_>>()})
        );
    }
    for (start, len, end, ids, done) in [
        ((3, 6), 1, (3, 7), vec![6], false),
        ((3, 6), 2, (4, 8), vec![6, 7], false),
        ((3, 7), 1, (4, 8), vec![7], false),
        ((3, 7), 9, (4, 9), vec![7, 8], true),
        ((4, 8), 1, (4, 9), vec![8], true),
        ((4, 9), 1, (4, 9), vec![], true),
        ((99, 123), 9, (99, 123), vec![], true),
        ((3, 0), 1, (3, 7), vec![6], false),
    ] {
        let mut out = Vec::new();
        let got = log.readv(start, len, &mut out).unwrap();
        let actual_start = if start == (3, 0) { (3, 6) } else { start };
        let wanted = if done {
            Position::Done {
                start: actual_start,
                end,
            }
        } else {
            Position::Next {
                start: actual_start,
                end,
            }
        };
        assert_eq!(got, wanted);
        assert_eq!(out.iter().map(|(r, _)| r.id).collect::<Vec<_>>(), ids);
        println!(
            "STORAGE_176_TRACE {}",
            json!({"case":"boundary","request":start,"len":len,"position":format!("{got:?}"),"ids":ids})
        );
    }
}
