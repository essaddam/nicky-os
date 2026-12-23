//! Deterministic C2 facade workload; throughput execution requires its own allocation.
#[path = "storage_d13/meter.rs"]
mod meter;
#[path = "storage_d13/producer.rs"]
mod producer;
#[path = "storage_d13/readers.rs"]
mod readers;
#[cfg(test)]
#[path = "storage_d13/tests.rs"]
mod tests;

use anyhow::{Result, ensure};
use moli_storage::{HotStore, Limits};
use std::{path::Path, sync::Arc, time::Duration};

/// Functional carrier only. It has no rate or performance admission mode.
#[tokio::main(worker_threads = 2)]
async fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(
        args.len() == 5 && args[1] == "functional",
        "usage: storage_d13 functional NEW_DIRECTORY STEPS READS_PER_READER"
    );
    let steps: u32 = args[3].parse()?;
    let reads: usize = args[4].parse()?;
    ensure!(
        (1..=1000).contains(&steps) && (1..=100).contains(&reads),
        "functional bounds exceeded"
    );
    let root = Path::new(&args[2]);
    std::fs::create_dir(root)?; // Refuse any existing dataset.
    let hot = HotStore::open(&root.join("moli.db"), "Europe/Paris", Limits::default())?;
    let mut producer = producer::Producer::new(Arc::clone(&hot)).await?;
    let from = producer.started_ms;
    let to = from + u64::from(steps) + 1;
    let reader_store = Arc::clone(&hot);
    let readers =
        tokio::task::spawn_blocking(move || readers::five(&reader_store, reads, from, to));
    let write_result = tokio::time::timeout(Duration::from_secs(60), async {
        for _ in 0..steps {
            producer.step().await?;
        }
        Ok::<_, anyhow::Error>(())
    })
    .await;
    // Collect every started participant before propagating any failure.
    let read = readers.await;
    let storage = producer.energy.storage().await;
    let stopped = producer.stop().await;
    write_result??;
    ensure!(
        storage.writes_failed == 0,
        "energy recorder reported a failed write"
    );
    let counts = read??;
    stopped?;
    let journal = moli_storage::journal::Journal::new(hot).stats()?;
    println!(
        "{}",
        serde_json::json!({"scope":"functional; no throughput admission", "logical_intents":steps,"reader_completions":counts,"pending_operations":journal.pending_operations})
    );
    Ok(())
}
