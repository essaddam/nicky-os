//! One cursor over the already installed cold description, never a packet queue.
use super::{Arc, Frame, LinkPublisher, Ordering, Owner, Result, enqueue};
use moli_modules::link::Publication;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

/// Hub admission and ranks precede this independent QoS0 export decision.
pub(super) fn source(
    owner: &Owner,
    publisher: &LinkPublisher,
    family: &str,
    module: &str,
    frame: &impl serde::Serialize,
) -> Result<()> {
    if !owner.metadata_ready.load(Ordering::Acquire) {
        tracing::debug!(
            module,
            family,
            code = "schema_not_admitted",
            "MQTT export not admitted"
        );
        return Ok(());
    }
    super::publish_ranked(publisher, family, module, frame)
}

pub(super) struct Metadata {
    pub parts: Arc<[Vec<u8>]>,
    pub generation: String,
    pub catalogue: u32,
    pub deadline: Instant,
    pub cancel: CancellationToken,
    next: usize,
    due: Instant,
}
impl Metadata {
    pub fn new(
        parts: Arc<[Vec<u8>]>,
        generation: String,
        catalogue: u32,
        deadline: Instant,
    ) -> Self {
        Self {
            parts,
            generation,
            catalogue,
            deadline,
            cancel: CancellationToken::new(),
            next: 0,
            due: Instant::now(),
        }
    }
    pub fn due(&self) -> Instant {
        if self.cancel.is_cancelled() {
            Instant::now()
        } else {
            self.due.min(self.deadline)
        }
    }
}

pub(super) fn step(owner: &mut Owner, publisher: &LinkPublisher) -> Result<()> {
    let Some(mut batch) = owner.metadata.take() else {
        return Ok(());
    };
    if batch.cancel.is_cancelled() {
        return Ok(());
    }
    let now = Instant::now();
    if now >= batch.deadline {
        owner.metadata_incomplete.store(true, Ordering::Release);
        tracing::warn!(module=%owner.spec.id,generation=%batch.generation,code="metadata_export_incomplete","MQTT export incomplete");
        return Ok(());
    }
    let Some(bytes) = batch.parts.get(batch.next) else {
        return Ok(());
    };
    let frame = Frame::Describe {
        v: 1,
        module: owner.spec.id.clone(),
        generation: batch.generation.clone(),
        catalogue: batch.catalogue,
        index: u16::try_from(batch.next)?,
        total: u16::try_from(batch.parts.len())?,
        bytes: bytes.clone(),
    };
    match enqueue(publisher, "meta", &owner.spec.id, &frame) {
        Publication::Admitted => {
            batch.next += 1;
            batch.due = now;
        }
        Publication::Refused => {
            // Same retry cadence as the existing admission wait. The absolute
            // deadline comes from the original source description/repair.
            batch.due = now + Duration::from_millis(1);
        }
        Publication::Closed => return Err(super::OutputClosed.into()),
    }
    if batch.next < batch.parts.len() {
        owner.metadata = Some(batch);
    } else {
        owner.metadata_incomplete.store(false, Ordering::Release);
        owner.metadata_ready.store(true, Ordering::Release);
    }
    Ok(())
}
