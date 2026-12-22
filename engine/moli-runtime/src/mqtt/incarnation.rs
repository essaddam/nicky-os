//! Recover a lost declaration prefix without displacing a live incarnation.
use super::{Frame, Hub, LinkPublisher, Ordering, Owner, recovery};
use std::{sync::atomic::AtomicU64, time::Instant};

pub(super) fn recover_prefix(
    hub: &Hub,
    owner: &mut Owner,
    frame: &Frame,
    publisher: &LinkPublisher,
    rank: &AtomicU64,
) -> bool {
    let (module, incoming, sequence, catalogue, numbered) = match frame {
        Frame::Seen {
            module,
            generation,
            sequence,
            ..
        } => (module, generation, *sequence, 1, false),
        Frame::Observe {
            module,
            generation,
            sequence,
            catalogue,
            ..
        }
        | Frame::Availability {
            module,
            generation,
            sequence,
            catalogue,
            ..
        }
        | Frame::Occur {
            module,
            generation,
            sequence,
            catalogue,
            ..
        } if *sequence > 0 => (module, generation, *sequence, *catalogue, true),
        _ => return false,
    };
    let old = owner
        .generation
        .lock()
        .ok()
        .and_then(|generation| generation.clone());
    if module != &owner.spec.id
        || (!owner.terminal && old.is_some())
        || owner.candidate.is_some()
        || owner.resync.is_some()
        || !moli_courtier::identifier(incoming)
        || catalogue == 0
        || owner.generations.contains(incoming)
        || owner.generations.len() >= 129
    {
        return false;
    }
    let Ok(mut generation) = owner.generation.lock() else {
        return false;
    };
    *generation = Some(incoming.clone());
    drop(generation);
    owner.generations.insert(incoming.clone());
    owner.active.store(false, Ordering::Release);
    owner.resume_after_signal = false;
    owner.admission.fetch_add(1, Ordering::AcqRel);
    owner.catalogue.store(catalogue, Ordering::Release);
    owner.terminal = false;
    owner.description = None;
    owner.health = super::health::Health::default();
    super::discontinuity::discard_waiting(owner);
    owner.sequence = if numbered { sequence - 1 } else { sequence };
    owner.resync_attempts = 0;
    owner.resync_window = Instant::now();
    owner.last_seen = Instant::now();
    recovery::request(hub, owner, true, publisher, rank);
    if numbered {
        // Validate and apply this sample only after the new description. A
        // received occurrence is kept once; resync never reconstructs it.
        owner.waiting.push(frame.clone());
    }
    true
}
