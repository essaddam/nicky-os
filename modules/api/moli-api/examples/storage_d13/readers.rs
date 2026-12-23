use anyhow::{Result, ensure};
use moli_storage::HotStore;
use std::{
    sync::{Arc, Barrier},
    thread,
    time::Duration,
};

pub(super) fn five(
    hot: &Arc<HotStore>,
    iterations: usize,
    from: u64,
    to: u64,
) -> Result<Vec<usize>> {
    ensure!(
        iterations > 0 && iterations <= 100,
        "reader iterations outside 1..=100"
    );
    let barrier = Arc::new(Barrier::new(5));
    let handles: Vec<_> = (0..5)
        .map(|_| {
            let hot = Arc::clone(hot);
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || -> Result<usize> {
                // Rendezvous before opening: every participant arrives even if
                // one Store::open_hot fails afterwards.
                barrier.wait();
                let store = moli_history::Store::open_hot(hot)?;
                let mut completed = 0;
                for iteration in 0..iterations {
                    let series = store.series(super::producer::POINT, from, to, 300)?;
                    ensure!(
                        series.point == super::producer::POINT
                            && series.from == from
                            && series.to == to,
                        "reader returned another window"
                    );
                    completed += 1;
                    if iteration + 1 < iterations {
                        thread::sleep(Duration::from_millis(50));
                    }
                }
                Ok(completed)
            })
        })
        .collect();
    // Join every child, including after another child failed.
    let results: Vec<_> = handles
        .into_iter()
        .map(|handle| {
            handle
                .join()
                .map_err(|_| anyhow::anyhow!("reader panicked"))
                .and_then(|result| result)
        })
        .collect();
    results.into_iter().collect()
}
