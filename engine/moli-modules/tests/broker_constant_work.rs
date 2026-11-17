//! Preparation-only constant-work diagnostic; no product configuration changes.
#[path = "constant_work/controller.rs"]
mod controller;
#[path = "constant_work/reader.rs"]
mod reader;
use anyhow::{Result, anyhow, ensure};
use moli_courtier::{Link, MqttBus, Role};
use std::{
    future::{Future, poll_fn},
    pin::pin,
    task::Poll,
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;

const AUTHORS: usize = 4;
const PER_AUTHOR: usize = 4096;
const TOTAL: usize = AUTHORS * PER_AUTHOR;
const PER_AUTHOR_WINDOW: usize = 4;
const PAYLOAD_BYTES: usize = 256;
const TURNS: usize = 8;
const TURN_LIMIT: Duration = Duration::from_secs(10);
const TAIL_GUARD: Duration = Duration::from_millis(50);
const TOPIC: &str = "moli/v1/val/fixture";

fn cpu_ticks() -> u64 {
    let stat = std::fs::read_to_string("/proc/self/stat").expect("Linux process statistics");
    let fields: Vec<_> = stat
        .rsplit_once(')')
        .expect("comm field")
        .1
        .split_whitespace()
        .collect();
    fields[11].parse::<u64>().unwrap() + fields[12].parse::<u64>().unwrap()
}
async fn drain(
    reader: &mut Link,
    state: &mut reader::Reader,
    writers: &controller::Writers,
    stop: &CancellationToken,
    due: Instant,
) -> Result<()> {
    tokio::time::timeout_at(tokio::time::Instant::from_std(due), async {
        while state.unique() < TOTAL {
            let packet = tokio::select! { biased;
                ()=stop.cancelled()=>return Err(anyhow!("producer cancelled")),
                packet=reader.recv()=>packet?,
            };
            let writer = state.accept(&packet.topic, &packet.body)?;
            writers.received(writer)?;
        }
        Ok(())
    })
    .await
    .map_err(|_| anyhow!("receive deadline"))?
}
// One unconstrained boundary poll prevents a ready packet/error hiding behind a timer.
async fn boundary(reader: &mut Link, state: &mut reader::Reader) -> Result<()> {
    let mut receive = pin!(reader.recv());
    let ready = tokio::task::unconstrained(poll_fn(|cx| {
        Poll::Ready(match receive.as_mut().poll(cx) {
            Poll::Pending => None,
            Poll::Ready(packet) => Some(packet),
        })
    }))
    .await;
    if let Some(packet) = ready {
        packet?;
        state.raw += 1;
        return Err(anyhow!("extra packet at boundary"));
    }
    Ok(())
}
// Both checks use the same real monotonic clock as the turn and writer deadlines.
async fn wait_tail_guard<F, T>(
    receive: F,
    raw: &mut usize,
    guard_due: Instant,
    due: Instant,
) -> Result<()>
where
    F: Future<Output = Result<T>>,
{
    if let Ok(packet) =
        tokio::time::timeout_at(tokio::time::Instant::from_std(guard_due), receive).await
    {
        packet?;
        *raw += 1;
        return Err(anyhow!("extra packet after fixed work"));
    }
    ensure!(Instant::now() < due, "tail-guard global deadline");
    Ok(())
}
async fn finish_tail_boundary<F>(poll_boundary: F, due: Instant) -> Result<()>
where
    F: Future<Output = Result<()>>,
{
    poll_boundary.await?;
    ensure!(Instant::now() < due, "tail-guard global deadline");
    Ok(())
}
async fn tail_guard(reader: &mut Link, state: &mut reader::Reader, due: Instant) -> Result<()> {
    let guard_due = Instant::now() + TAIL_GUARD;
    ensure!(guard_due < due, "insufficient tail-guard deadline");
    wait_tail_guard(reader.recv(), &mut state.raw, guard_due, due).await?;
    finish_tail_boundary(boundary(reader, state), due).await
}
fn writer_counts(reports: &[Option<controller::WriterReport>]) -> serde_json::Value {
    let totals = reports.iter().flatten();
    let attempts: usize = totals.clone().map(|r| r.attempts).sum();
    let admitted: usize = totals.clone().map(|r| r.admitted).sum();
    let refused: usize = totals.clone().map(|r| r.refused).sum();
    let closed: usize = totals.map(|r| r.closed).sum();
    serde_json::json!({"attempts":attempts,"admitted":admitted,"refused":refused,"closed":closed,
        "counts_complete":reports.len()==AUTHORS && reports.iter().all(Option::is_some),"writers":reports})
}
fn complete(reports: &[Option<controller::WriterReport>], state: &reader::Reader) -> bool {
    reports.len() == AUTHORS
        && reports.iter().all(|report| {
            report.as_ref().is_some_and(|r| {
                r.fault.is_none()
                    && r.attempts == PER_AUTHOR
                    && r.admitted == PER_AUTHOR
                    && r.refused == 0
                    && r.closed == 0
                    && r.credits_received == PER_AUTHOR
            })
        })
        && state.raw == TOTAL
        && state.next == [PER_AUTHOR; AUTHORS]
}
async fn run_turn(turn: usize, measured: bool) -> Result<()> {
    let bus = MqttBus::start()?;
    let source = bus.link(Role::Hub)?;
    let mut reader = bus.link(Role::Observer {
        session: "$observer_constant".into(),
        modules: vec!["fixture".into()],
    })?;
    reader.subscribe_ready(TOPIC).await?;
    let cpu_start = measured.then(cpu_ticks);
    let started = Instant::now();
    let due = started + TURN_LIMIT;
    let stop = CancellationToken::new();
    let mut state = reader::Reader::default();
    let mut writers = match controller::Writers::spawn(&source.publisher(), due, stop.clone()) {
        Ok(writers) => writers,
        Err(error) => {
            drop((source, reader));
            let collected = bus.stop();
            eprintln!("CONSTANT_WORK_SETUP_FAILURE {error}; collection={collected:?}");
            return Err(error);
        }
    };
    let received = drain(&mut reader, &mut state, &writers, &stop, due).await;
    let reports = writers.join(received.is_ok());
    drop(writers);
    let work_complete = received.is_ok() && complete(&reports, &state);
    let mut counts = writer_counts(&reports);
    let admitted = counts["admitted"].as_u64().expect("admission counter");
    let unique = u64::try_from(state.unique())?;
    counts["received_packets"] = serde_json::json!(state.raw);
    counts["received_unique"] = serde_json::json!(unique);
    counts["missing_admitted"] = serde_json::json!(admitted.checked_sub(unique));
    counts["receive_error"] = serde_json::json!(received.as_ref().err().map(ToString::to_string));
    counts["turn"] = serde_json::json!(turn);
    counts["kind"] = serde_json::json!(if measured { "diagnostic" } else { "functional" });
    counts["authors"] = serde_json::json!(AUTHORS);
    counts["per_author_window"] = serde_json::json!(PER_AUTHOR_WINDOW);
    counts["expected"] = serde_json::json!(TOTAL);
    counts["payload_bytes"] = serde_json::json!(PAYLOAD_BYTES);
    // Timing ends before the tail guard and final bus collection; fixed-work validation is included.
    if let Some(before) = cpu_start {
        counts["wall_ns"] = serde_json::json!(started.elapsed().as_nanos());
        counts["cpu_ticks"] = serde_json::json!(cpu_ticks() - before);
    }
    let tail = if work_complete {
        tail_guard(&mut reader, &mut state, due).await
    } else {
        Err(anyhow!("incomplete fixed work"))
    };
    counts["received_packets"] = serde_json::json!(state.raw);
    counts["tail_error"] = serde_json::json!(tail.as_ref().err().map(ToString::to_string));
    counts["healthy_before_collection"] = serde_json::json!(bus.healthy());
    drop((source, reader));
    let collected = bus.stop();
    counts["collection_error"] =
        serde_json::json!(collected.as_ref().err().map(ToString::to_string));
    let success = work_complete
        && tail.is_ok()
        && collected.is_ok()
        && counts["healthy_before_collection"] == true;
    counts["turn_complete"] = serde_json::json!(success);
    println!("CONSTANT_WORK_176 {counts}");
    ensure!(success, "constant-work turn inconclusive");
    Ok(())
}
#[test]
fn constant_reader_contract_rejects_duplicate_missing_corrupt_and_unknown_identity() {
    let mut state = reader::Reader::default();
    let records: Vec<_> = (0..16)
        .map(|slot| reader::body(0, if slot == 8 { 7 } else { slot }))
        .collect();
    assert_eq!(records.len(), 16);
    let duplicate = records
        .iter()
        .try_for_each(|bytes| state.accept(TOPIC, bytes).map(|_| ()));
    assert_eq!(
        duplicate.unwrap_err().to_string(),
        "sequence mismatch for writer 0: expected 8, received 7"
    );
    assert_eq!(
        state
            .accept(TOPIC, &reader::body(0, 9))
            .unwrap_err()
            .to_string(),
        "sequence mismatch for writer 0: expected 8, received 9"
    );
    let mut corrupted = reader::body(0, 8);
    corrupted[255] ^= 1;
    assert_eq!(
        state.accept(TOPIC, &corrupted).unwrap_err().to_string(),
        "payload content mismatch"
    );
    assert_eq!(
        state
            .accept(TOPIC, &reader::body(AUTHORS, 0))
            .unwrap_err()
            .to_string(),
        "unknown writer"
    );
    assert_eq!(state.unique(), 8);
}
#[test]
fn constant_reader_contract_accepts_interleaved_per_writer_order() {
    let mut state = reader::Reader::default();
    for writer in [2, 0, 3, 1, 1, 3, 0, 2] {
        let sequence = state.next[writer];
        state
            .accept(TOPIC, &reader::body(writer, sequence))
            .unwrap();
    }
    assert_eq!(state.next, [2; AUTHORS]);
    assert_eq!(state.raw, 8);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
#[ignore = "future explicit authorization required for one bounded functional turn"]
async fn constant_work_functional_validation() {
    run_turn(0, false).await.unwrap();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
#[ignore = "future explicit authorization required for the unique explanatory profile"]
async fn constant_work_diagnostic() {
    for turn in 0..TURNS {
        run_turn(turn, true).await.unwrap();
    }
}

// These are not paused-clock tests: std::Instant is also used by the OS writers.
#[tokio::test]
async fn constant_reader_contract_tail_expiry_during_guard() {
    let start = Instant::now();
    let guard_due = start + Duration::from_millis(1);
    let due = start + Duration::from_millis(2);
    // Deliberately block one poll beyond due to model descheduling during the guard.
    let preempted = poll_fn(|_| {
        std::thread::sleep(
            due.saturating_duration_since(Instant::now()) + Duration::from_millis(1),
        );
        Poll::<Result<()>>::Pending
    });
    let mut raw = 0;
    let error = wait_tail_guard(preempted, &mut raw, guard_due, due)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "tail-guard global deadline");
    assert_eq!(raw, 0);
}
#[tokio::test]
async fn constant_reader_contract_tail_expiry_at_boundary() {
    let due = Instant::now() + Duration::from_millis(2);
    let delayed = async {
        tokio::time::sleep_until(tokio::time::Instant::from_std(
            due + Duration::from_millis(1),
        ))
        .await;
        Ok(())
    };
    let error = finish_tail_boundary(delayed, due).await.unwrap_err();
    assert_eq!(error.to_string(), "tail-guard global deadline");
}
#[tokio::test]
async fn constant_reader_contract_tail_ready_error_or_extra_packet_fails() {
    let guard_due = Instant::now() + TAIL_GUARD;
    let due = guard_due + TURN_LIMIT;
    let mut raw = 0;
    let error = wait_tail_guard(
        std::future::ready(Err::<(), _>(anyhow!("ready input error"))),
        &mut raw,
        guard_due,
        due,
    )
    .await
    .unwrap_err();
    assert_eq!(error.to_string(), "ready input error");
    let error = wait_tail_guard(std::future::ready(Ok(())), &mut raw, guard_due, due)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "extra packet after fixed work");
    assert_eq!(raw, 1);
    let error = finish_tail_boundary(
        std::future::ready(Err(anyhow!("ready boundary error"))),
        due,
    )
    .await
    .unwrap_err();
    assert_eq!(error.to_string(), "ready boundary error");
}
