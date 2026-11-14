//! Never erase a received occurrence without retaining a bounded loss witness.
use super::{Actor, Frame, Ordering, Owner, next_rank, publish};

pub(super) fn record(owner: &mut Owner, frame: &Frame) {
    if let Frame::Occur {
        module,
        generation,
        sequence,
        ..
    } = frame
        && module == &owner.spec.id
        && *sequence > 0
    {
        // Only authenticated, current generations reach the description queue.
        // Its eight entries and the generation ledger (129) bound this map.
        let range = owner
            .discontinuities
            .entry(generation.clone())
            .or_insert((*sequence, *sequence));
        range.0 = range.0.min(*sequence);
        range.1 = range.1.max(*sequence);
    }
}

pub(super) fn discard_waiting(owner: &mut Owner) {
    let waiting = std::mem::take(&mut owner.waiting);
    for frame in waiting {
        record(owner, &frame);
    }
}

pub(super) fn flush(actor: &mut Actor) {
    let mut activated = false;
    for owner in actor.owners.values_mut() {
        let mut reports = std::mem::take(&mut owner.discontinuities).into_iter();
        while let Some((generation, (first, last))) = reports.next() {
            let admitted=next_rank(&actor.sys_rank).and_then(|rank|publish(&actor.publisher,"sys","$hub",&serde_json::json!({
                "v":1,"kind":"health","hub_epoch":actor.hub_epoch,"rank":rank,
                "discontinuity":{"module":owner.spec.id,"generation":generation,"first":first,"last":last,"reason":"description_prefix"}
            })));
            if admitted.is_err() {
                // A refused enqueue admits nothing. Retry the witness on the
                // next actor tick; a resync cannot reopen admission meanwhile.
                owner.discontinuities.insert(generation, (first, last));
                owner.discontinuities.extend(reports);
                break;
            }
        }
        if !actor.stop.is_cancelled() && activate(owner) {
            let _ = super::health::reconcile(
                &actor.hub,
                owner,
                &actor.publisher,
                &actor.rank,
                std::time::Instant::now(),
            );
            owner
                .last_rank
                .store(actor.rank.load(Ordering::Acquire), Ordering::Release);
            actor
                .gateway
                .record(owner, owner.last_rank.load(Ordering::Acquire));
            activated = true;
        }
    }
    if activated {
        let _ = actor.system("health");
    }
    if actor.sys_rank.load(Ordering::Acquire) == u64::MAX {
        actor.stop.cancel();
    }
}

fn activate(owner: &mut Owner) -> bool {
    if !owner.resume_after_signal
        || !owner.discontinuities.is_empty()
        || owner.terminal
        || owner.resync.is_some()
        || owner.candidate.is_some()
        || owner.description.is_none()
    {
        return false;
    }
    owner.resume_after_signal = false;
    owner.active.store(true, Ordering::Release);
    true
}

#[cfg(test)]
#[path = "discontinuity_tests.rs"]
mod tests;
