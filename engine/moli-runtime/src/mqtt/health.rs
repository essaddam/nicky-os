//! Device contact deadlines use only local monotone reception instants.
use super::{
    Description, Hub, LinkPublisher, Ordering, Owner, Result, next_rank, publish_ranked as publish,
};
use moli_core::{DeviceId, PointId};
use moli_modules::health::{Cadence, Health as Policy};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::atomic::AtomicU64,
    time::Instant,
};

struct Device {
    cadence: Cadence,
    contact: Option<Instant>,
    announced: Option<bool>,
}
impl Device {
    fn fresh(&self, now: Instant) -> bool {
        self.contact.is_some_and(|contact| {
            self.cadence
                .timeout()
                .is_none_or(|timeout| now.saturating_duration_since(contact) < timeout)
        })
    }
}
#[derive(Default)]
pub(super) struct Health {
    devices: BTreeMap<DeviceId, Device>,
    contacts: BTreeMap<PointId, u64>,
    dirty: BTreeSet<DeviceId>,
    deadline: Option<Instant>,
    module_announced: Option<(&'static str, &'static str)>,
    pub lost_reason: Option<&'static str>,
}

pub(super) fn install(owner: &mut Owner, description: &Description, reset: bool) {
    if reset {
        owner.health = Health::default();
    }
    owner
        .health
        .devices
        .retain(|id, _| description.devices.iter().any(|device| device.id == *id));
    for device in &description.devices {
        owner
            .health
            .devices
            .entry(device.id.clone())
            .or_insert(Device {
                cadence: description
                    .health
                    .devices
                    .get(&device.id)
                    .copied()
                    .unwrap_or_default(),
                contact: None,
                announced: None,
            });
        owner.health.dirty.insert(device.id.clone());
    }
}

/// A fresh explicit contact is retained even while module admission is closed.
pub(super) fn report(
    owner: &mut Owner,
    point: &PointId,
    contact: u64,
    now: Instant,
) -> Result<bool> {
    record(owner, point, contact, now, true)
}

/// The source explicitly separates live readings from retransmitted cache.
pub(super) fn sample(
    owner: &mut Owner,
    point: &PointId,
    contact: u64,
    cached: bool,
    now: Instant,
) -> Result<bool> {
    record(owner, point, contact, now, !cached)
}

fn record(
    owner: &mut Owner,
    point: &PointId,
    contact: u64,
    now: Instant,
    attested: bool,
) -> Result<bool> {
    anyhow::ensure!(
        contact > 0 && owner.identities.contains(point),
        "invalid contact proof"
    );
    let previous = owner.health.contacts.entry(point.clone()).or_default();
    if contact <= *previous {
        return Ok(false);
    }
    *previous = contact;
    let (device, _) = point
        .split()
        .ok_or_else(|| anyhow::anyhow!("invalid contact point"))?;
    if attested {
        touch(owner, &device, now);
    }
    Ok(true)
}

fn touch(owner: &mut Owner, device: &DeviceId, now: Instant) {
    if let Some(health) = owner.health.devices.get_mut(device) {
        let now = health.contact.map_or(now, |previous| previous.max(now));
        health.contact = Some(now);
        owner.health.dirty.insert(device.clone());
        if let Some(deadline) = health
            .cadence
            .timeout()
            .and_then(|timeout| now.checked_add(timeout))
        {
            owner.health.deadline = Some(
                owner
                    .health
                    .deadline
                    .map_or(deadline, |old| old.min(deadline)),
            );
        }
    }
}

pub(super) fn available(owner: &Owner, device: &DeviceId, now: Instant) -> bool {
    owner.active.load(Ordering::Acquire)
        && !owner.terminal
        && owner
            .health
            .devices
            .get(device)
            .is_some_and(|device| device.fresh(now))
}

pub(super) fn tick(
    hub: &Hub,
    owner: &mut Owner,
    publisher: &LinkPublisher,
    rank: &AtomicU64,
    now: Instant,
) {
    let timeout = owner.description.as_ref().map_or_else(
        || Policy::default().host_timeout(),
        |description| description.health.host_timeout(),
    );
    if !owner.terminal
        && owner.description.is_some()
        && now.saturating_duration_since(owner.last_seen) >= timeout
    {
        owner.health.lost_reason = Some("battement_absent");
        super::ingest::lost(hub, owner, publisher, rank);
    }
    // A refused ranked export is a QoS0 gap; its rank remains a witness.
    let _ = reconcile(hub, owner, publisher, rank, now);
}

pub(super) fn reconcile(
    hub: &Hub,
    owner: &mut Owner,
    publisher: &LinkPublisher,
    rank: &AtomicU64,
    now: Instant,
) -> Result<()> {
    if (owner.description.is_none() && !owner.terminal) || owner.candidate.is_some() {
        return Ok(());
    }
    let generation = owner.generation.lock().ok().and_then(|g| g.clone());
    let Some(generation) = generation else {
        return Ok(());
    };
    let module_state = if owner.terminal {
        (
            "hors_ligne",
            owner.health.lost_reason.unwrap_or("module_perdu"),
        )
    } else if owner.active.load(Ordering::Acquire) {
        ("en_ligne", "contact")
    } else {
        ("muet", "resynchronisation")
    };
    let module_changed = owner.health.module_announced != Some(module_state);
    if module_changed {
        for (id, device) in &owner.health.devices {
            hub.set_availability(id, module_state.0 == "en_ligne" && device.fresh(now));
        }
        emit(owner, publisher, rank, &generation, None, module_state)?;
        owner.health.module_announced = Some(module_state);
        owner
            .health
            .dirty
            .extend(owner.health.devices.keys().cloned());
    }
    // A module loss is one message, never one publication per value/device.
    if module_state.0 != "en_ligne" {
        return Ok(());
    }
    if owner
        .health
        .deadline
        .is_some_and(|deadline| now >= deadline)
    {
        owner.health.deadline = None;
        for (id, device) in &owner.health.devices {
            if let Some(deadline) = device.contact.and_then(|contact| {
                device
                    .cadence
                    .timeout()
                    .and_then(|timeout| contact.checked_add(timeout))
            }) {
                if deadline <= now {
                    owner.health.dirty.insert(id.clone());
                } else {
                    owner.health.deadline = Some(
                        owner
                            .health
                            .deadline
                            .map_or(deadline, |old| old.min(deadline)),
                    );
                }
            }
        }
    }
    // Quiet ticks do no per-device work. A real report touches only its device.
    while let Some(id) = owner.health.dirty.first().cloned() {
        if let Some(device) = owner.health.devices.get(&id) {
            let online = device.fresh(now);
            hub.set_availability(&id, online);
            if device.announced != Some(online) {
                emit(
                    owner,
                    publisher,
                    rank,
                    &generation,
                    Some(&id),
                    if online {
                        ("en_ligne", "contact")
                    } else {
                        ("muet", "aucune_nouvelle")
                    },
                )?;
                if let Some(device) = owner.health.devices.get_mut(&id) {
                    device.announced = Some(online);
                }
            }
        }
        owner.health.dirty.remove(&id);
    }
    Ok(())
}

fn emit(
    owner: &Owner,
    publisher: &LinkPublisher,
    rank: &AtomicU64,
    generation: &str,
    device: Option<&DeviceId>,
    (state, reason): (&str, &str),
) -> Result<()> {
    publish(
        publisher,
        "avail",
        &owner.spec.id,
        &serde_json::json!({
            "v":1,"hub_epoch":owner.hub_epoch,"rank":next_rank(rank)?,
            "module":owner.spec.id,"generation":generation,"device":device,"state":state,"reason":reason
        }),
    )
}
