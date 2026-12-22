use super::recovery;
use super::{
    AtomicU64, Description, Frame, Hub, InstanceId, LinkPublisher, Official, Ordering, Owner,
    PointId, Result, Stamp, Value, ensure, next_rank,
};
use moli_core::{DriverStatus, validate};
use moli_modules::wire;
use std::time::Instant;
fn generation(owner: &Owner) -> Result<String> {
    owner
        .generation
        .lock()
        .map_err(|_| anyhow::anyhow!("generation poisoned"))?
        .clone()
        .ok_or_else(|| anyhow::anyhow!("generation absent"))
}
pub(super) fn lost(hub: &Hub, owner: &mut Owner, publisher: &LinkPublisher, rank: &AtomicU64) {
    if owner.terminal {
        return;
    }
    owner.active.store(false, Ordering::Release);
    owner.resume_after_signal = false;
    owner.admission.fetch_add(1, Ordering::AcqRel);
    owner.terminal = true;
    super::discontinuity::discard_waiting(owner);
    owner.resync = None;
    owner.candidate = None;
    owner.description_started = None;
    if owner.description.is_none() {
        owner.parts.clear();
        owner.next_part = 0;
    }
    let _ = super::health::reconcile(hub, owner, publisher, rank, Instant::now());
    hub.set_driver_status(
        &InstanceId::from(owner.spec.id.as_str()),
        DriverStatus::Stopped,
    );
}
pub(super) fn apply(
    hub: &Hub,
    owner: &mut Owner,
    frame: Frame,
    publisher: &LinkPublisher,
    rank: &AtomicU64,
) -> Result<()> {
    match frame {
        frame @ Frame::Availability { .. } => availability(hub, owner, frame, publisher, rank),
        frame @ Frame::Replace { .. } => super::transition::begin(owner, frame),
        frame @ Frame::Describe { .. } => describe(hub, owner, frame, publisher, rank),
        frame @ (Frame::Observe { .. } | Frame::Occur { .. }) => {
            observe(hub, owner, &frame, publisher, rank)
        }
        Frame::Seen {
            module,
            generation: incoming,
            sequence,
            points,
            ..
        } => {
            ensure!(
                module == owner.spec.id && incoming == generation(owner)? && !owner.terminal,
                "stale heartbeat"
            );
            if sequence < owner.sequence {
                return Ok(());
            }
            ensure!(
                points.len() <= 16
                    && points.iter().all(|proof| proof.contact > 0
                        && owner.description.as_ref().is_some_and(|description| {
                            proof.point.split().is_some_and(|(id, key)| {
                                description
                                    .devices
                                    .iter()
                                    .find(|device| device.id == id)
                                    .and_then(|device| device.point(key))
                                    .is_some_and(|spec| {
                                        spec.access.read && !spec.kind.is_occurrence()
                                    })
                            })
                        })),
                "invalid seen contacts"
            );
            let unique = points
                .iter()
                .map(|proof| &proof.point)
                .collect::<std::collections::BTreeSet<_>>();
            ensure!(unique.len() == points.len(), "duplicate seen contact");
            for proof in points {
                super::health::report(owner, &proof.point, proof.contact, Instant::now())?;
            }
            if sequence > owner.sequence {
                owner.sequence = sequence;
                recovery::request(hub, owner, false, publisher, rank);
            }
            if let Some(repair) = &mut owner.resync {
                repair.live(sequence);
            }
            owner.last_seen = Instant::now();
            Ok(())
        }
        Frame::Synced {
            module,
            generation: incoming,
            id,
            first,
            last,
            ..
        } => {
            ensure!(
                module == owner.spec.id && incoming == generation(owner)?,
                "stale synced"
            );
            recovery::synced(hub, owner, &id, first, last)
        }
        Frame::Lost {
            module,
            generation: incoming,
            ..
        } => {
            ensure!(
                module == owner.spec.id
                    && (incoming == generation(owner)?
                        || owner
                            .candidate
                            .as_ref()
                            .is_some_and(|c| c.generation == incoming)),
                "stale lost"
            );
            lost(hub, owner, publisher, rank);
            Ok(())
        }
        _ => Err(anyhow::anyhow!("invalid observation frame")),
    }
}

fn availability(
    hub: &Hub,
    owner: &mut Owner,
    frame: Frame,
    publisher: &LinkPublisher,
    rank: &AtomicU64,
) -> Result<()> {
    if let Frame::Availability {
        generation: incoming,
        ..
    } = &frame
        && wait_for_description(owner, incoming, &frame)?
    {
        return Ok(());
    }
    let Frame::Availability {
        module,
        generation: incoming,
        catalogue,
        sequence,
        device,
        online,
        contact,
        cached,
        ..
    } = frame
    else {
        unreachable!()
    };

    ensure!(
        module == owner.spec.id
            && incoming == generation(owner)?
            && catalogue == owner.catalogue.load(Ordering::Acquire)
            && !owner.terminal,
        "stale device status"
    );
    let gap = owner.sequence.checked_add(1) != Some(sequence);
    super::health::status(owner, &device, online, contact, cached)?;
    owner.sequence = sequence;
    owner.last_seen = Instant::now();
    if gap {
        recovery::request(hub, owner, false, publisher, rank);
    } else if let Some(repair) = &mut owner.resync {
        repair.numbered(sequence, false);
    }
    Ok(())
}

fn describe(
    hub: &Hub,
    owner: &mut Owner,
    frame: Frame,
    publisher: &LinkPublisher,
    rank: &AtomicU64,
) -> Result<()> {
    let Frame::Describe {
        module,
        generation: incoming,
        catalogue,
        index,
        total,
        bytes,
        ..
    } = frame
    else {
        unreachable!()
    };
    ensure!(
        module == owner.spec.id
            && moli_courtier::identifier(&incoming)
            && catalogue > 0
            && total > 0
            && usize::from(total) <= wire::MAX_COLD.div_ceil(wire::CHUNK)
            && bytes.len() <= wire::CHUNK,
        "description identity/bound"
    );
    let old = owner
        .generation
        .lock()
        .map_err(|_| anyhow::anyhow!("generation poisoned"))?
        .clone();
    if let Some(candidate) = &owner.candidate {
        ensure!(
            candidate.generation == incoming
                && candidate.catalogue == catalogue
                && Instant::now() < candidate.deadline,
            "invalid/expired catalogue candidate"
        );
    } else if old.as_deref() != Some(&incoming) {
        ensure!(
            old.is_none() || owner.terminal,
            "live owner cannot be displaced"
        );
        ensure!(index == 0, "description prefix missing");
        ensure!(
            !owner.generations.contains(&incoming) && owner.generations.len() < 129,
            "generation replay/bound"
        );
        owner.generations.insert(incoming.clone());
        *owner
            .generation
            .lock()
            .map_err(|_| anyhow::anyhow!("generation poisoned"))? = Some(incoming.clone());
        owner.description = None;
        owner.parts.clear();
        owner.next_part = 0;
        owner.sequence = 0;
        owner.resync = None;
        owner.resync_attempts = 0;
        owner.resync_window = Instant::now();
        owner.description_started = Some(Instant::now());
        if old.is_some() {
            super::discontinuity::discard_waiting(owner);
        }
        owner.terminal = false;
    }
    ensure!(
        (owner.description.is_none()
            || owner.candidate.is_some()
            || owner
                .resync
                .as_ref()
                .is_some_and(|r| r.description.requested()))
            && index == owner.next_part
            && (owner.next_part == 0 || owner.total_parts == total),
        "description sequence"
    );
    if owner.candidate.is_none() {
        owner.description_started.get_or_insert_with(Instant::now);
    }
    if index == 0 && owner.description.is_none() {
        owner.catalogue.store(catalogue, Ordering::Release);
    }
    ensure!(
        catalogue
            == owner.candidate.as_ref().map_or_else(
                || owner.catalogue.load(Ordering::Acquire),
                |candidate| candidate.catalogue
            ),
        "description catalogue changed"
    );
    owner.total_parts = total;
    if index == 0
        && let Some(repair) = &mut owner.resync
        && repair.description.requested()
    {
        repair.description = super::DescriptionPhase::Receiving;
    }
    owner.parts.push(bytes);
    owner.next_part += 1;
    if owner.next_part == total {
        install_description(hub, owner, &module, &incoming, publisher, rank)?;
    }
    Ok(())
}
fn install_description(
    hub: &Hub,
    owner: &mut Owner,
    module: &str,
    incoming: &str,
    publisher: &LinkPublisher,
    rank: &AtomicU64,
) -> Result<()> {
    let output_deadline = owner
        .candidate
        .as_ref()
        .map(|candidate| candidate.deadline)
        .or_else(|| owner.resync.as_ref().map(|repair| repair.deadline))
        .or_else(|| {
            owner
                .description_started
                .map(|started| started + recovery::RESYNC_TIMEOUT)
        })
        .unwrap_or_else(Instant::now);
    let cold = owner.parts.concat();
    ensure!(cold.len() <= wire::MAX_COLD, "description byte bound");
    let mut description: Description = serde_json::from_slice(&cold)?;
    description.health = description.health.resolve(&description.devices)?;
    ensure!(
        description.devices.len() <= wire::MAX_DEVICES
            && description
                .devices
                .iter()
                .map(|d| d.points.len())
                .sum::<usize>()
                <= wire::MAX_POINTS,
        "description scope bound"
    );
    let mut seen = std::collections::BTreeSet::new();
    let mut identities = std::collections::BTreeSet::new();
    for device in &description.devices {
        ensure!(
            device.instance.as_str() == module
                && device.id.as_str().starts_with(&format!("{module}:"))
                && seen.insert(device.id.clone()),
            "foreign/duplicate device"
        );
        for point in &device.points {
            ensure!(
                wire::point_key(&point.key)
                    && !moli_core::privacy::code_property(&point.key)
                    && identities.insert(PointId::new(&device.id, &point.key)),
                "invalid/duplicate point"
            );
        }
    }

    if owner.resync.is_some()
        && let Some(previous) = &owner.description
    {
        ensure!(
            previous.health == description.health
                && owner.identities == identities
                && previous
                    .devices
                    .iter()
                    .map(|d| &d.id)
                    .collect::<std::collections::BTreeSet<_>>()
                    == seen.iter().collect(),
            "resynchronization changed identities"
        );
    }
    owner.generations.insert(incoming.to_owned());
    owner.commands.install(identities.clone());
    owner.identities = identities;
    hub.module_install(&InstanceId::from(module), &description.devices)?;
    install_health(owner, &description);
    if let Some(candidate) = owner.candidate.take() {
        *owner
            .generation
            .lock()
            .map_err(|_| anyhow::anyhow!("generation poisoned"))? = Some(candidate.generation);
        owner
            .catalogue
            .store(candidate.catalogue, Ordering::Release);
        owner.sequence = 0;
        owner.resync_attempts = 0;
        hub.refresh_owned_counters(&description.devices);
    }
    owner.description = Some(description);
    owner.description_started = None;
    if let Some(repair) = &mut owner.resync {
        repair.description = super::DescriptionPhase::Complete;
    }
    owner.resume_after_signal = owner.resync.is_none() && !owner.discontinuities.is_empty();
    owner.active.store(
        owner.resync.is_none() && !owner.resume_after_signal,
        Ordering::Release,
    );
    owner.last_seen = Instant::now();
    hub.module_ready(&InstanceId::from(module));
    owner.installed_parts = std::mem::take(&mut owner.parts).into();
    owner.metadata_incomplete.store(false, Ordering::Release);
    owner.metadata_ready.store(false, Ordering::Release);
    owner.metadata = Some(super::outbound::Metadata::new(
        owner.installed_parts.clone(),
        incoming.to_owned(),
        owner.catalogue.load(Ordering::Acquire),
        output_deadline,
    ));
    drain_waiting(hub, owner, publisher, rank)
}
fn install_health(owner: &mut Owner, description: &Description) {
    let graceful = owner.candidate.is_some();
    super::health::install(owner, description, owner.resync.is_none() && !graceful);
    if graceful {
        super::health::new_generation(owner);
    }
}

fn drain_waiting(
    hub: &Hub,
    owner: &mut Owner,
    publisher: &LinkPublisher,
    rank: &AtomicU64,
) -> Result<()> {
    let mut waiting = std::mem::take(&mut owner.waiting).into_iter();
    while let Some(frame) = waiting.next() {
        if !current(owner, &frame) {
            super::discontinuity::record(owner, &frame);
            continue;
        }
        let result = if matches!(frame, Frame::Availability { .. }) {
            apply(hub, owner, frame.clone(), publisher, rank)
        } else {
            observe(hub, owner, &frame, publisher, rank)
        };
        if let Err(error) = result {
            super::discontinuity::record(owner, &frame);
            for remaining in waiting {
                super::discontinuity::record(owner, &remaining);
            }
            return Err(error);
        }
    }
    Ok(())
}
fn observe(
    hub: &Hub,
    owner: &mut Owner,
    frame: &Frame,
    publisher: &LinkPublisher,
    rank: &AtomicU64,
) -> Result<()> {
    #[cfg(any(test, feature = "facade-contract-test"))]
    let _probe_step = super::probe::step(&owner.spec.source_ref);
    let occurrence = matches!(frame, Frame::Occur { .. });
    let (Frame::Observe {
        module,
        generation: incoming,
        catalogue,
        sequence,
        point,
        value,
        source_ms,
        ..
    }
    | Frame::Occur {
        module,
        generation: incoming,
        catalogue,
        sequence,
        point,
        value,
        source_ms,
        ..
    }) = frame
    else {
        unreachable!()
    };
    ensure!(
        module == &owner.spec.id
            && !owner.terminal
            && *catalogue == owner.catalogue.load(Ordering::Acquire),
        "observation owner/catalogue"
    );
    if wait_for_description(owner, incoming, frame)? {
        return Ok(());
    }
    ensure!(incoming == &generation(owner)?, "old generation");
    let expected = owner
        .sequence
        .checked_add(1)
        .ok_or_else(|| anyhow::anyhow!("sequence exhausted"))?;
    let gap = *sequence != expected;
    let (device, key) = point
        .split()
        .ok_or_else(|| anyhow::anyhow!("invalid point"))?;
    let spec = owner
        .description
        .as_ref()
        .and_then(|d| d.devices.iter().find(|d| d.id == device))
        .and_then(|d| d.point(key))
        .ok_or_else(|| anyhow::anyhow!("undeclared observation"))?;
    ensure!(
        spec.access.read && spec.kind.is_occurrence() == occurrence,
        "observation/occurrence kind mismatch"
    );
    let canonical = canonical(hub, module, &spec.kind, value)?;
    let fresh = sample_contact(hub, owner, frame, point, occurrence, *sequence)?;
    let mut stamp = sample_stamp(
        module, incoming, *catalogue, *sequence, *source_ms, &canonical,
    );
    stamp.quality = quality(hub, owner, frame, &canonical);
    if occurrence {
        hub.module_occur(point, &canonical)?;
    } else if fresh || hub.module_present(point).is_none() {
        hub.module_observe(point, canonical.clone(), stamp.clone(), force(owner, frame));
    }
    hub.module_availability(
        &device,
        super::health::available(owner, &device, Instant::now()),
    );
    owner.sequence = *sequence;
    if gap {
        recovery::request(hub, owner, false, publisher, rank);
    } else if let Some(repair) = &mut owner.resync {
        repair.numbered(*sequence, occurrence);
    }
    owner.last_seen = Instant::now();
    if occurrence {
        return super::outbound::source(
            owner,
            publisher,
            "evt",
            module,
            &serde_json::json!({"v":1,"rank":next_rank(rank)?,"point":point,"value":canonical,"stamp":stamp}),
        );
    }
    publish_value(hub, owner, point, publisher, rank)
}

fn sample_contact(
    hub: &Hub,
    owner: &mut Owner,
    frame: &Frame,
    point: &PointId,
    occurrence: bool,
    sequence: u64,
) -> Result<bool> {
    let (contact, cached) = match frame {
        Frame::Observe {
            contact, cached, ..
        } => (*contact, *cached),
        _ => (sequence, false),
    };
    let native = hub
        .driver_facade(&InstanceId::from(owner.spec.id.as_str()))
        .is_some();
    let old_native_contact =
        native && (occurrence || super::health::status_covers(owner, point, contact));
    super::health::sample(
        owner,
        point,
        contact,
        cached || old_native_contact,
        Instant::now(),
    )
}

fn canonical(hub: &Hub, module: &str, kind: &moli_core::Kind, value: &Value) -> Result<Value> {
    if *value == Value::Null {
        Ok(Value::Null)
    } else if hub.driver_facade(&InstanceId::from(module)).is_some() {
        super::legacy::reading(kind, value)
    } else {
        Ok(validate(kind, value)?)
    }
}

fn quality(hub: &Hub, owner: &Owner, frame: &Frame, value: &Value) -> String {
    if *value == Value::Null {
        "unknown"
    } else if matches!(frame, Frame::Observe { cached: true, .. }) {
        "cached"
    } else if owner.spec.kind != "demo"
        && hub
            .driver_facade(&InstanceId::from(owner.spec.id.as_str()))
            .is_some()
    {
        "observed"
    } else {
        "simulated"
    }
    .into()
}

fn force(owner: &Owner, frame: &Frame) -> bool {
    owner.active.load(Ordering::Acquire)
        && owner.resync.is_none()
        && owner.candidate.is_none()
        && matches!(
            frame,
            Frame::Observe {
                pulse: true,
                cached: false,
                ..
            }
        )
}

fn publish_value(
    hub: &Hub,
    owner: &Owner,
    point: &PointId,
    publisher: &LinkPublisher,
    rank: &AtomicU64,
) -> Result<()> {
    let (device, _) = point
        .split()
        .ok_or_else(|| anyhow::anyhow!("invalid point"))?;
    let (value, stamp) = hub
        .module_present(point)
        .ok_or_else(|| anyhow::anyhow!("official observation absent"))?;
    super::outbound::source(
        owner,
        publisher,
        "val",
        &owner.spec.id,
        &Official {
            v: 1,
            rank: next_rank(rank)?,
            point: point.clone(),
            value,
            stamp,
            available: super::health::available(owner, &device, Instant::now()),
        },
    )
}

pub(super) fn wait_for_description(
    owner: &mut Owner,
    incoming: &str,
    frame: &Frame,
) -> Result<bool> {
    // The installed schema is immutable within this generation. Live traffic
    // preceding a requested re-description can use it without filling a prefix.
    if owner.description.is_some() {
        return Ok(false);
    }
    owner.description_started.get_or_insert_with(Instant::now);
    ensure!(
        moli_courtier::identifier(incoming),
        "invalid waiting generation"
    );
    if owner.waiting.len() >= 8 {
        super::discontinuity::record(owner, frame);
        anyhow::bail!("catalogue wait bound");
    }
    let mut current = owner
        .generation
        .lock()
        .map_err(|_| anyhow::anyhow!("generation poisoned"))?;
    if current.is_none() {
        *current = Some(incoming.to_owned());
    }
    owner.waiting.push(frame.clone());
    Ok(true)
}
fn sample_stamp(
    module: &str,
    generation: &str,
    catalogue: u32,
    sequence: u64,
    source_ms: u64,
    value: &Value,
) -> Stamp {
    Stamp {
        module: module.to_owned(),
        generation: generation.to_owned(),
        catalogue,
        sequence,
        received_ms: moli_core::now_ms(),
        changed_ms: 0,
        source_ms,
        quality: if *value == Value::Null {
            "unknown"
        } else {
            "simulated"
        }
        .into(),
    }
}

/// An old incarnation/duplicate cannot suspend the current owner. A genuine
/// forward gap or invalid current sample is handled as a rupture by apply().
pub(super) fn current(owner: &Owner, frame: &Frame) -> bool {
    let expected = owner.generation.lock().ok().and_then(|g| g.clone());
    match frame {
        Frame::Replace {module,generation,next_generation,catalogue,..} => module == &owner.spec.id && expected.as_deref() == Some(generation.as_str()) && owner.active.load(Ordering::Acquire) && owner.resync.is_none() && owner.candidate.is_none() && owner.generations.len() < 129 && moli_courtier::identifier(next_generation) && next_generation != generation && !owner.generations.contains(next_generation) && owner.catalogue.load(Ordering::Acquire).checked_add(1) == Some(*catalogue),
        Frame::Describe {
            module,
            generation,
            index,
            ..
        } => {
            module == &owner.spec.id
                && match expected {
                    _ if owner.candidate.as_ref().is_some_and(|c| c.generation == *generation) => true,
                    None => true,
                    Some(old) if old == *generation => {
                        !owner.terminal
                            && (owner.description.is_none()
                                || owner.resync.as_ref().is_some_and(|r| r.description.requested()))
                    }
                    Some(_) => owner.terminal && *index == 0,
                }
        }
        Frame::Observe { module, generation, sequence, .. } | Frame::Occur { module, generation, sequence, .. } | Frame::Availability { module,generation,sequence,.. } => {
            module == &owner.spec.id
                && !owner.terminal
                && expected.as_deref().is_none_or(|g| g == generation)
                && *sequence > 0
                && (*sequence > owner.sequence || owner.description.is_none())
                && !owner
                    .waiting
                    .iter()
                    .any(|frame| matches!(frame,Frame::Observe{sequence:old,..} | Frame::Occur{sequence:old,..} | Frame::Availability{sequence:old,..} if old==sequence))
        }
        Frame::Seen {
            module, generation, ..
        }
        | Frame::Synced {
            module, generation, ..
        }
        => {
            module == &owner.spec.id
                && !owner.terminal
                && expected.as_deref() == Some(generation.as_str())
        }
        Frame::Lost {module,generation,..} => module==&owner.spec.id && !owner.terminal && (expected.as_deref()==Some(generation.as_str()) || owner.candidate.as_ref().is_some_and(|c| c.generation==*generation)),
        _ => false,
    }
}
