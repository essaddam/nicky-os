//! Bounded state repair. A repair never republishes a command or occurrence.
use super::{Frame, Hub, LinkPublisher, Ordering, Owner, Resync, ingest, publish};
use std::{
    sync::atomic::AtomicU64,
    time::{Duration, Instant},
};

pub(super) const HUB_BEAT: Duration = Duration::from_secs(10);
pub(super) const HUB_TIMEOUT: Duration = Duration::from_secs(30);
const RESYNC_TIMEOUT: Duration = Duration::from_secs(2);
const WINDOW: Duration = Duration::from_secs(30);
const MAX_ATTEMPTS: u8 = 3;

pub(super) fn state(owner: &Owner) -> &'static str {
    if owner.terminal {
        "perdu"
    } else if owner.resync.is_some() {
        "resynchronisation"
    } else if owner.active.load(Ordering::Acquire) {
        "actif"
    } else {
        "attendu"
    }
}

pub(super) fn request(
    hub: &Hub,
    owner: &mut Owner,
    describe: bool,
    publisher: &LinkPublisher,
    rank: &AtomicU64,
) {
    if owner.terminal {
        return;
    }
    let describe = describe
        || owner.description.is_none()
        || owner
            .resync
            .as_ref()
            .is_some_and(|r| r.description.requested());
    if owner.resync_window.elapsed() >= WINDOW && owner.resync.is_none() {
        owner.resync_attempts = 0;
        owner.resync_window = Instant::now();
    }
    if owner.resync_attempts >= MAX_ATTEMPTS {
        ingest::lost(hub, owner, publisher, rank);
        return;
    }
    let generation = owner.generation.lock().ok().and_then(|g| g.clone());
    let Some(generation) = generation else {
        return;
    };
    let Ok(id) = moli_modules::wire::nonce() else {
        ingest::lost(hub, owner, publisher, rank);
        return;
    };
    owner.resync_attempts += 1;
    owner.active.store(false, Ordering::Release);
    owner.resume_after_signal = false;
    owner.admission.fetch_add(1, Ordering::AcqRel);
    if let Some(description) = &owner.description {
        for device in &description.devices {
            hub.set_availability(&device.id, false);
        }
    }
    if describe {
        owner.parts.clear();
        owner.next_part = 0;
        owner.total_parts = 0;
        super::discontinuity::discard_waiting(owner);
    }
    owner.description_started = None;
    owner.resync = Some(Resync {
        id: id.clone(),
        description: if describe {
            super::DescriptionPhase::Awaiting
        } else {
            super::DescriptionPhase::NotRequested
        },
        deadline: Instant::now() + RESYNC_TIMEOUT,
        first: None,
        last: owner.sequence,
        last_live_sequence: None,
        interleaved: false,
    });
    let frame = Frame::Resync {
        v: 1,
        module: owner.spec.id.clone(),
        generation,
        id,
        describe,
        expires_ms: moli_core::now_ms().saturating_add(2000),
    };
    // Admission failure is an unsuccessful attempt, retried at the deadline.
    let _ = publish(publisher, "control", &owner.spec.id, &frame);
}

pub(super) fn tick(hub: &Hub, owner: &mut Owner, publisher: &LinkPublisher, rank: &AtomicU64) {
    if owner
        .resync
        .as_ref()
        .is_some_and(|r| Instant::now() >= r.deadline)
    {
        request(hub, owner, false, publisher, rank);
    } else if owner
        .description_started
        .is_some_and(|start| start.elapsed() >= RESYNC_TIMEOUT)
    {
        request(hub, owner, true, publisher, rank);
    }
}

pub(super) fn synced(
    hub: &Hub,
    owner: &mut Owner,
    id: &str,
    first: u64,
    last: u64,
) -> anyhow::Result<()> {
    let Some(repair) = owner.resync.as_ref().filter(|r| r.id == id) else {
        return Ok(());
    };
    anyhow::ensure!(
        Instant::now() < repair.deadline && repair.description.complete(),
        "incomplete resync"
    );
    anyhow::ensure!(
        owner.discontinuities.is_empty(),
        "occurrence loss witness not yet admitted"
    );
    anyhow::ensure!(!repair.interleaved, "live frame inside resync description");
    anyhow::ensure!(
        repair
            .last_live_sequence
            .is_none_or(|sequence| sequence < first || sequence > last),
        "occurrence inside resync response"
    );
    let valid = if let Some(received) = repair.first {
        first >= received && first <= last && last == repair.last && last == owner.sequence
    } else {
        last == owner.sequence && last.checked_add(1) == Some(first)
    };
    anyhow::ensure!(valid, "resync range gap");
    owner.resync = None;
    owner.active.store(true, Ordering::Release);
    owner.last_seen = Instant::now();
    if let Some(description) = &owner.description {
        for device in &description.devices {
            hub.set_availability(&device.id, true);
        }
    }
    hub.set_driver_status(
        &super::InstanceId::from(owner.spec.id.as_str()),
        moli_core::DriverStatus::Running,
    );
    Ok(())
}
