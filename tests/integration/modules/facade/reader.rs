//! One-poll pre-Stop availability check. No new reader task or packet queue.
use anyhow::{Result, ensure};
use moli_courtier::Message;
use std::{
    future::{Future, poll_fn},
    pin::pin,
    task::Poll,
    time::Duration,
};
use tokio::time::Instant;

/// Equality belongs outside the receipt window.
pub fn in_window(deadline: Instant, received_at: Instant) -> bool {
    received_at < deadline
}

#[derive(Debug)]
pub enum Availability<T> {
    Pending,
    Ready(T),
}

/// Poll exactly once. Dropping a Pending future is allowed only when its concrete
/// receiver is cancellation-safe (ObserverSession uses broadcast::Receiver::recv).
/// This helper must never wrap ModuleLink::recv or rumqttc EventLoop::poll.
pub async fn ready_once<F, T, E>(future: F) -> std::result::Result<Availability<T>, E>
where
    F: Future<Output = std::result::Result<T, E>>,
{
    let mut future = pin!(tokio::task::unconstrained(future));
    // One poll: an exhausted cooperative budget must not hide a ready error.
    match poll_fn(|cx| Poll::Ready(future.as_mut().poll(cx))).await {
        Poll::Pending => Ok(Availability::Pending),
        Poll::Ready(Ok(value)) => Ok(Availability::Ready(value)),
        Poll::Ready(Err(error)) => Err(error),
    }
}

struct Excluded {
    packet: Message,
    phase: &'static str,
    elapsed: Duration,
}

pub struct Photo {
    pub freeze_wait: Duration,
    pub receipt_elapsed: Duration,
    pub reader_status: &'static str,
    excluded: Vec<Excluded>,
}
impl Default for Photo {
    fn default() -> Self {
        Self {
            freeze_wait: Duration::ZERO,
            receipt_elapsed: Duration::ZERO,
            reader_status: "not_probed",
            excluded: Vec::new(),
        }
    }
}
impl Photo {
    /// Diagnostic only: one recv crossing deadline + one final readiness probe.
    /// These packets never pass through Evidence::receive and cannot increase K.
    pub fn exclude(
        &mut self,
        packet: Message,
        phase: &'static str,
        elapsed: Duration,
    ) -> Result<()> {
        ensure!(
            self.excluded.len() < 2,
            "outside-coverage diagnostic overflow"
        );
        ensure!(
            packet.body.len() <= 4096,
            "outside-coverage packet exceeds protocol bound"
        );
        self.excluded.push(Excluded {
            packet,
            phase,
            elapsed,
        });
        Ok(())
    }
    pub fn report(&self) -> serde_json::Value {
        let excluded: Vec<_> = self
            .excluded
            .iter()
            .map(|row| {
                serde_json::json!({
                    "phase":row.phase,"elapsed_us":row.elapsed.as_micros(),
                    "topic":row.packet.topic,"body_bytes":row.packet.body,
                    "coverage":"outside_receipt_window_or_final_probe",
                    "included_in_k":false,"checked_as_p2_received":false,
                })
            })
            .collect();
        serde_json::json!({"status":self.reader_status,"probe_polls":1,
            "scope":"single readiness observation before Stop; not a complete flow drain",
            "excluded_packet_bound":2,"excluded_packets":excluded})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::broadcast::{self, error::RecvError};

    #[tokio::test(start_paused = true)]
    async fn ready_lagged_and_closed_are_errors_at_the_exact_deadline() {
        let deadline = Instant::now();
        let (sender, mut receiver) = broadcast::channel(1);
        sender.send(1_u8).unwrap();
        sender.send(2_u8).unwrap();
        assert!(!in_window(deadline, Instant::now()));
        assert!(matches!(
            ready_once(receiver.recv()).await,
            Err(RecvError::Lagged(1))
        ));
        let (sender, mut receiver) = broadcast::channel::<u8>(1);
        drop(sender);
        assert!(matches!(
            ready_once(receiver.recv()).await,
            Err(RecvError::Closed)
        ));
        assert_eq!(Instant::now(), deadline);
    }

    #[tokio::test(start_paused = true)]
    async fn ready_lagged_is_visible_even_with_exhausted_cooperative_budget() {
        // A spawned task has Tokio's finite per-poll cooperative budget.
        tokio::spawn(async {
            let deadline = Instant::now();
            let (sender, mut receiver) = broadcast::channel(1);
            sender.send(1_u8).unwrap();
            sender.send(2_u8).unwrap();
            // The last ready consumption reaches zero; never consume once more
            // after zero, because that would yield and replenish the budget.
            while tokio::task::coop::has_budget_remaining() {
                tokio::task::consume_budget().await;
            }
            assert!(!tokio::task::coop::has_budget_remaining());
            assert_eq!(Instant::now(), deadline);
            {
                let mut ordinary = pin!(receiver.recv());
                let result = poll_fn(|cx| Poll::Ready(ordinary.as_mut().poll(cx))).await;
                assert!(
                    result.is_pending(),
                    "ordinary recv must defer at zero budget"
                );
            }
            // Cancellation-safe ordinary poll did not consume the ready Lagged.
            // No runtime yield occurred between zero budget and this one-poll probe.
            assert!(!tokio::task::coop::has_budget_remaining());
            assert!(matches!(
                ready_once(receiver.recv()).await,
                Err(RecvError::Lagged(1))
            ));
            // unconstrained restores the exhausted outer budget after its poll.
            assert!(!tokio::task::coop::has_budget_remaining());
            assert!(!in_window(deadline, Instant::now()));
            assert_eq!(Instant::now(), deadline);
        })
        .await
        .unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn pending_means_incomplete_and_still_live() {
        let (sender, mut receiver) = broadcast::channel(1);
        assert!(matches!(
            ready_once(receiver.recv()).await.unwrap(),
            Availability::Pending
        ));
        sender.send(7_u8).unwrap();
        assert_eq!(receiver.recv().await.unwrap(), 7);
    }

    #[tokio::test(start_paused = true)]
    async fn ready_packet_at_boundary_does_not_extend_coverage() {
        let deadline = Instant::now();
        let (sender, mut receiver) = broadcast::channel(1);
        sender.send(7_u8).unwrap();
        let packet = ready_once(receiver.recv()).await.unwrap();
        assert!(matches!(packet, Availability::Ready(7)));
        assert!(!in_window(deadline, Instant::now()));
        assert_eq!(Instant::now(), deadline);
        // No second poll here: a ready success does not authorize draining to an error.
    }
}
