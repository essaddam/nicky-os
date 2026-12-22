//! One bounded graceful catalogue candidate. No official model is changed here.
use super::{Frame, Ordering, Owner, Result, ensure};
use std::time::{Duration, Instant};
pub(super) struct Candidate {
    pub generation: String,
    pub catalogue: u32,
    pub deadline: Instant,
}
pub(super) fn begin(owner: &mut Owner, frame: Frame) -> Result<()> {
    let Frame::Replace {
        module,
        generation,
        next_generation,
        catalogue,
        ..
    } = frame
    else {
        unreachable!()
    };
    ensure!(
        module == owner.spec.id
            && owner.active.load(Ordering::Acquire)
            && !owner.terminal
            && owner.resync.is_none()
            && owner.candidate.is_none(),
        "catalogue owner inactive"
    );
    ensure!(
        owner
            .generation
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .as_deref()
            == Some(&generation),
        "stale replacement"
    );
    ensure!(
        next_generation.len() == 32
            && next_generation.bytes().all(|byte| byte.is_ascii_hexdigit())
            && next_generation != generation
            && !owner.generations.contains(&next_generation)
            && owner.generations.len() < 129,
        "catalogue generation replay/bound"
    );
    ensure!(
        owner.catalogue.load(Ordering::Acquire).checked_add(1) == Some(catalogue),
        "catalogue revision mismatch"
    );
    owner.generations.insert(next_generation.clone());
    owner.active.store(false, Ordering::Release);
    owner.resume_after_signal = false;
    owner.admission.fetch_add(1, Ordering::AcqRel);
    owner.parts.clear();
    owner.next_part = 0;
    owner.total_parts = 0;
    super::discontinuity::discard_waiting(owner);
    owner.description_started = None;
    owner.candidate = Some(Candidate {
        generation: next_generation,
        catalogue,
        deadline: Instant::now() + Duration::from_secs(2),
    });
    Ok(())
}
pub(super) fn interleaved(owner: &Owner, frame: &Frame) -> bool {
    owner.candidate.is_some()
        && matches!(frame, Frame::Observe{module,..}|Frame::Occur{module,..}|Frame::Seen{module,..}|Frame::Availability{module,..}|Frame::Synced{module,..} if module==&owner.spec.id)
}
