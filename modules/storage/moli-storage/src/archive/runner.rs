use super::{ArchiveClient, ArchiveError, SyncResult, blocking};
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
/// How long an archive may answer that it is at work before it is worth a word.
/// It publishes what it receives, one thing at a time: being told to come back is
/// how a long catch-up goes.
const PATIENCE: Duration = Duration::from_secs(60);
#[derive(Default)]
struct Attempts {
    failures: u32,
    /// Since when the archive has been refusing for that reason and no other.
    at_work: Option<Instant>,
}
impl Attempts {
    /// Takes in the last exchange: true when it is worth a word.
    fn worth_a_word(&mut self, result: &Result<SyncResult, ArchiveError>, now: Instant) -> bool {
        let refused = matches!(result, Err(ArchiveError::Busy));
        if result.is_ok() || (refused && self.at_work.is_none()) {
            // It was reached: the waits of what came before are over.
            self.failures = 0;
        }
        self.at_work = refused.then(|| self.at_work.unwrap_or(now));
        self.at_work
            .is_none_or(|since| now.duration_since(since) >= PATIENCE)
    }
    fn delay(&mut self, jitter: u64) -> Duration {
        let delay = retry_delay(self.failures, jitter);
        self.failures = self.failures.saturating_add(1);
        delay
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
/// An interruption is retried for as long as it lasts, and logged once per cause.
fn log(result: &Result<SyncResult, ArchiveError>, logged: &mut Option<String>) {
    match result {
        Ok(_) => {
            if logged.take().is_some() {
                tracing::info!("archive export resumed");
            }
        }
        Err(error) => {
            let cause = format!("{error:?}");
            if logged.as_ref() != Some(&cause) {
                tracing::warn!(
                    cause,
                    "archive export interrupted; recording goes on while its journal has room"
                );
                *logged = Some(cause);
            }
        }
    }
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
        let mut attempts = Attempts::default();
        let mut logged = None;
        loop {
            let notified = wake.notified();
            tokio::select! {biased;()=cancel.cancelled()=>return,()=self.keep_time()=>{}}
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
                let said = attempts.worth_a_word(&result, Instant::now());
                if said {
                    log(&result, &mut logged);
                }
                {
                    let mut state = health.0.lock().unwrap_or_else(PoisonError::into_inner);
                    // Silent, it answers all the same: what was shown is over.
                    state.last_error = match &result {
                        Err(error) if said => Some(error.to_string()),
                        _ => None,
                    };
                    if result.is_ok() {
                        state.last_success = Some(moli_core::now_ms());
                    }
                }
                if result.is_ok() {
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
                let delay = attempts.delay(jitter);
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
    /// Runs that many exchanges, each after the wait the one before asked for:
    /// is it worth a word, and how many seconds before the next.
    fn exchanges(
        attempts: &mut Attempts,
        now: &mut Instant,
        error: fn() -> ArchiveError,
        times: usize,
    ) -> Vec<(bool, u64)> {
        let one = |_| {
            let said = attempts.worth_a_word(&Err(error()), *now);
            let delay = attempts.delay(0);
            *now += delay;
            (said, delay.as_secs())
        };
        (0..times).map(one).collect()
    }
    #[test]
    fn a_busy_archive_is_only_worth_a_word_once_it_lasts() {
        let (mut attempts, mut now) = (Attempts::default(), Instant::now());
        let mut met = |error, times| exchanges(&mut attempts, &mut now, error, times);
        // Stopped for a minute: said at once, asked less and less often.
        assert_eq!(
            met(|| ArchiveError::Transport, 6),
            [
                (true, 1),
                (true, 2),
                (true, 4),
                (true, 8),
                (true, 16),
                (true, 32)
            ]
        );
        // Back, at work on what it had received: asked again soon, in silence.
        assert_eq!(
            met(|| ArchiveError::Busy, 7),
            [
                (false, 1),
                (false, 2),
                (false, 4),
                (false, 8),
                (false, 16),
                (false, 32),
                (true, 64)
            ]
        );
        // Another cause is said at once, and does not start the waits afresh.
        assert_eq!(met(|| ArchiveError::Transport, 1), [(true, 128)]);
        // The next refusal is a first one again.
        assert_eq!(met(|| ArchiveError::Busy, 1), [(false, 1)]);
    }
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
