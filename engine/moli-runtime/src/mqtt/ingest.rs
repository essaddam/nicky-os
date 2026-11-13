use super::{
    AtomicU64, Description, Frame, Hub, InstanceId, LinkPublisher, Official, Ordering, Owner,
    PointId, Result, Stamp, Value, ensure, next_rank, publish,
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
    owner.terminal = true;
    owner.waiting.clear();
    if owner.description.is_none() {
        owner.parts.clear();
        owner.next_part = 0;
    }
    if let Some(description) = &owner.description {
        for device in &description.devices {
            hub.set_availability(&device.id, false);
            for spec in &device.points {
                let point = PointId::new(&device.id, &spec.key);
                hub.module_unavailable(&point);
                if let Some((value, stamp)) = hub.module_present(&point)
                    && let Ok(position) = next_rank(rank)
                {
                    let _ = publish(
                        publisher,
                        "val",
                        &owner.spec.id,
                        &Official {
                            v: 1,
                            rank: position,
                            point,
                            value,
                            stamp,
                            available: false,
                        },
                    );
                }
            }
        }
    }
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
        frame @ Frame::Describe { .. } => describe(hub, owner, frame, publisher, rank),
        frame @ Frame::Observe { .. } => observe(hub, owner, frame, publisher, rank),
        Frame::Seen {
            module,
            generation: incoming,
            ..
        } => {
            ensure!(
                module == owner.spec.id && incoming == generation(owner)? && !owner.terminal,
                "stale heartbeat"
            );
            owner.last_seen = Instant::now();
            Ok(())
        }
        Frame::Lost {
            module,
            generation: incoming,
            ..
        } => {
            ensure!(
                module == owner.spec.id && incoming == generation(owner)?,
                "stale lost"
            );
            lost(hub, owner, publisher, rank);
            Ok(())
        }
        _ => Err(anyhow::anyhow!("invalid observation frame")),
    }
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
            && catalogue == 1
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
    if old.as_deref() != Some(&incoming) {
        ensure!(
            old.is_none() || owner.terminal,
            "live owner cannot be displaced"
        );
        ensure!(index == 0, "description prefix missing");
        *owner
            .generation
            .lock()
            .map_err(|_| anyhow::anyhow!("generation poisoned"))? = Some(incoming.clone());
        owner.description = None;
        owner.parts.clear();
        owner.next_part = 0;
        owner.sequence = 0;
        if old.is_some() {
            owner.waiting.clear();
        }
        owner.terminal = false;
    }
    ensure!(
        owner.description.is_none()
            && index == owner.next_part
            && (owner.next_part == 0 || owner.total_parts == total),
        "description sequence"
    );
    owner.total_parts = total;
    owner.parts.push(bytes);
    owner.next_part += 1;
    if owner.next_part == total {
        install_description(hub, owner, &module, &incoming, total, publisher, rank)?;
    }
    Ok(())
}
fn install_description(
    hub: &Hub,
    owner: &mut Owner,
    module: &str,
    incoming: &str,
    total: u16,
    publisher: &LinkPublisher,
    rank: &AtomicU64,
) -> Result<()> {
    let cold = owner.parts.concat();
    ensure!(cold.len() <= wire::MAX_COLD, "description byte bound");
    let description: Description = serde_json::from_slice(&cold)?;
    ensure!(
        !description.devices.is_empty()
            && description.devices.len() <= 8
            && description
                .devices
                .iter()
                .map(|d| d.points.len())
                .sum::<usize>()
                <= 256,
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
                moli_courtier::identifier(&point.key)
                    && identities.insert(PointId::new(&device.id, &point.key)),
                "invalid/duplicate point"
            );
        }
    }
    // This first slice has fixed fixture identities. A host restart
    // cannot grow the model by introducing new device/point IDs;
    // equipment retirement/replacement remains its separate gate.
    ensure!(
        !identities.is_empty() && (owner.identities.is_empty() || owner.identities == identities),
        "fixture identity set changed"
    );
    owner.identities = identities;
    for device in &description.devices {
        hub.upsert_device(device.clone());
        hub.set_availability(&device.id, false);
    }
    owner.description = Some(description);
    owner.active.store(true, Ordering::Release);
    owner.last_seen = Instant::now();
    hub.set_driver_status(&InstanceId::from(module), DriverStatus::Running);
    for (part, bytes) in owner.parts.iter().enumerate() {
        publish(
            publisher,
            "meta",
            module,
            &Frame::Describe {
                v: 1,
                module: module.to_owned(),
                generation: incoming.to_owned(),
                catalogue: 1,
                index: u16::try_from(part)?,
                total,
                bytes: bytes.clone(),
            },
        )?;
    }
    let waiting = std::mem::take(&mut owner.waiting);
    for frame in waiting {
        apply(hub, owner, frame, publisher, rank)?;
    }
    Ok(())
}
fn observe(
    hub: &Hub,
    owner: &mut Owner,
    frame: Frame,
    publisher: &LinkPublisher,
    rank: &AtomicU64,
) -> Result<()> {
    let Frame::Observe {
        module,
        generation: incoming,
        catalogue,
        sequence,
        point,
        value,
        source_ms,
        ..
    } = &frame
    else {
        unreachable!()
    };
    ensure!(
        module == &owner.spec.id && !owner.terminal && catalogue == &1,
        "observation owner/catalogue"
    );
    if owner.description.is_none() {
        ensure!(
            moli_courtier::identifier(incoming) && owner.waiting.len() < 8,
            "catalogue wait bound"
        );
        {
            let mut current = owner
                .generation
                .lock()
                .map_err(|_| anyhow::anyhow!("generation poisoned"))?;
            if current.is_none() {
                *current = Some(incoming.clone());
            }
        }
        owner.waiting.push(frame);
        return Ok(());
    }
    ensure!(
        incoming == &generation(owner)?
            && *sequence
                == owner
                    .sequence
                    .checked_add(1)
                    .ok_or_else(|| anyhow::anyhow!("sequence exhausted"))?,
        "old generation or observation gap"
    );
    ensure!(
        *source_ms <= moli_core::now_ms() && moli_core::now_ms().saturating_sub(*source_ms) <= 3000,
        "stale/future observation"
    );
    let (device, key) = point
        .split()
        .ok_or_else(|| anyhow::anyhow!("invalid point"))?;
    let spec = owner
        .description
        .as_ref()
        .and_then(|d| d.devices.iter().find(|d| d.id == device))
        .and_then(|d| d.point(key))
        .ok_or_else(|| anyhow::anyhow!("undeclared observation"))?;
    ensure!(spec.access.read, "command-only observation");
    let canonical = if *value == Value::Null {
        Value::Null
    } else {
        validate(&spec.kind, value)?
    };
    hub.module_observe(
        point,
        canonical,
        Stamp {
            module: module.clone(),
            generation: incoming.clone(),
            catalogue: *catalogue,
            sequence: *sequence,
            received_ms: moli_core::now_ms(),
            changed_ms: 0,
            source_ms: *source_ms,
            quality: if *value == Value::Null {
                "unknown"
            } else {
                "simulated"
            }
            .into(),
        },
    );
    hub.set_availability(&device, true);
    owner.sequence = *sequence;
    owner.last_seen = Instant::now();
    let (value, stamp) = hub
        .module_present(point)
        .ok_or_else(|| anyhow::anyhow!("official observation absent"))?;
    publish(
        publisher,
        "val",
        module,
        &Official {
            v: 1,
            rank: next_rank(rank)?,
            point: point.clone(),
            value,
            stamp,
            available: true,
        },
    )
}

/// An old incarnation/duplicate cannot suspend the current owner. A genuine
/// forward gap or invalid current sample is handled as a rupture by apply().
pub(super) fn current(owner: &Owner, frame: &Frame) -> bool {
    let expected = owner.generation.lock().ok().and_then(|g| g.clone());
    match frame {
        Frame::Describe {
            module,
            generation,
            index,
            ..
        } => {
            module == &owner.spec.id
                && match expected {
                    None => true,
                    Some(old) if old == *generation => {
                        !owner.terminal && owner.description.is_none()
                    }
                    Some(_) => owner.terminal && *index == 0,
                }
        }
        Frame::Observe {
            module,
            generation,
            sequence,
            ..
        } => {
            module == &owner.spec.id
                && !owner.terminal
                && expected.as_deref().is_none_or(|g| g == generation)
                && (*sequence > owner.sequence || owner.description.is_none())
                && !owner
                    .waiting
                    .iter()
                    .any(|frame| matches!(frame,Frame::Observe{sequence:old,..} if old==sequence))
        }
        Frame::Seen {
            module, generation, ..
        }
        | Frame::Lost {
            module, generation, ..
        } => {
            module == &owner.spec.id
                && !owner.terminal
                && expected.as_deref() == Some(generation.as_str())
        }
        _ => false,
    }
}
