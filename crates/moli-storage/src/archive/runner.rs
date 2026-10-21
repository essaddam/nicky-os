use super::{ArchiveClient, SyncResult, blocking};
use crate::journal::{ExportStats, Journal};
use ring::rand::SecureRandom as _;
use serde::Serialize;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
#[derive(Clone, Debug, Default, Serialize)]
pub struct HealthView {
    pub last_success: Option<u64>,
    pub last_error: Option<String>,
}
#[derive(Clone, Debug, Default)]
pub struct ArchiveHealth(Arc<Mutex<HealthView>>);
impl ArchiveHealth {
    pub fn snapshot(&self) -> HealthView {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}
fn retry_delay(attempt: u32, jitter: u64) -> Duration {
    let base = (1000_u64.saturating_mul(1_u64 << attempt.min(9))).min(300_000);
    Duration::from_millis(base.saturating_add(jitter % (base / 5 + 1)).min(300_000))
}
fn queue_deadline(
    stats: &ExportStats,
    current: &mut Option<(i64, Instant)>,
    now_ms: u64,
    now: Instant,
) -> Option<Instant> {
    if stats.pending_operations == 0 {
        *current = None;
        return None;
    }
    let next = stats.status.durable_upto + 1;
    if current.is_none_or(|(seq, _)| seq != next) {
        let age = now_ms.saturating_sub(stats.oldest_enqueue_ms.unwrap_or(0));
        *current = Some((
            next,
            now + Duration::from_millis(300_000_u64.saturating_sub(age)),
        ));
    }
    current.map(|(_, deadline)| deadline)
}
impl ArchiveClient {
    pub fn start(self, cancel: CancellationToken) -> (ArchiveHealth, tokio::task::JoinHandle<()>) {
        let health = ArchiveHealth::default();
        let shared = health.clone();
        let task = tokio::spawn(self.run(shared, cancel));
        (health, task)
    }
    async fn run(mut self, health: ArchiveHealth, cancel: CancellationToken) {
        let wake = self.hot.export_wake();
        let mut first = true;
        let mut poll_at = Instant::now();
        let mut queue = None;
        let mut failures = 0;
        loop {
            let notified = wake.notified();
            let hot = self.hot.clone();
            let snapshot = tokio::select! {biased;()=cancel.cancelled()=>return,result=blocking(move ||Journal::new(hot).stats())=>result};
            let mut until = None;
            let cycle = match snapshot {
                Ok(counters) => {
                    let now = Instant::now();
                    let due = queue_deadline(&counters, &mut queue, moli_core::now_ms(), now);
                    let ready = counters.pending_operations >= 5000
                        || due.is_some_and(|deadline| deadline <= now);
                    let unpublished = counters.status.durable_upto > counters.status.published_upto;
                    if first || ready || (unpublished && now >= poll_at) {
                        let action = async {
                            if ready {
                                self.sync_once().await
                            } else {
                                let status = self.status().await?;
                                Ok(SyncResult {
                                    status,
                                    sent: 0,
                                    sha256: None,
                                })
                            }
                        };
                        Some(
                            tokio::select! {biased;()=cancel.cancelled()=>return,result=action=>result},
                        )
                    } else {
                        until = due;
                        if unpublished {
                            until = Some(until.map_or(poll_at, |deadline| deadline.min(poll_at)));
                        }
                        None
                    }
                }
                Err(error) => Some(Err(error)),
            };
            if let Some(result) = cycle {
                {
                    let mut state = health.0.lock().unwrap_or_else(PoisonError::into_inner);
                    match &result {
                        Ok(_) => {
                            state.last_success = Some(moli_core::now_ms());
                            state.last_error = None;
                        }
                        Err(error) => state.last_error = Some(error.to_string()),
                    }
                }
                if result.is_ok() {
                    failures = 0;
                    first = false;
                    poll_at = Instant::now() + Duration::from_secs(30);
                    continue;
                }
                first = true;
                let mut bytes = [0_u8; 8];
                // Jitter is optional when entropy is unavailable; retry bounds remain intact.
                let jitter = ring::rand::SystemRandom::new()
                    .fill(&mut bytes)
                    .map_or(0, |()| u64::from_ne_bytes(bytes));
                let delay = retry_delay(failures, jitter);
                failures = failures.saturating_add(1);
                tokio::select! {biased;()=cancel.cancelled()=>return,()=tokio::time::sleep(delay)=>{}}
                continue;
            }
            if let Some(deadline) = until {
                tokio::select! {
                    biased;
                    () = cancel.cancelled() => return,
                    () = notified => {},
                    () = tokio::time::sleep_until(deadline) => {},
                }
            } else {
                tokio::select! {
                    biased;
                    () = cancel.cancelled() => return,
                    () = notified => {},
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exponential_retry_and_jitter_stay_between_one_second_and_five_minutes() {
        for attempt in 0..32 {
            for jitter in [0, 1, u64::MAX] {
                let delay = retry_delay(attempt, jitter);
                assert!(delay >= Duration::from_secs(1));
                assert!(delay <= Duration::from_secs(300));
            }
        }
    }
}
