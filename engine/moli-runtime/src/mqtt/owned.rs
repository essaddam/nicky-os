//! Only Hub-owned producers call this channel; it is not a broadcast bridge.
use super::{Actor, Official, Ordering, Stamp, next_rank};
use anyhow::Result;
use moli_core::{Event, PointSpec};

#[derive(Debug)]
pub(crate) struct Output {
    pub event: Event,
    pub spec: Option<PointSpec>,
}

pub(super) fn export(actor: &mut Actor, output: Output) -> Result<Option<Output>> {
    if let Event::DeviceUpserted { device } = &output.event {
        if let Some(source) = actor.hub.driver_facade(&device.instance) {
            source.upsert((**device).clone());
        }
        return Ok(None);
    }
    let point = match &output.event {
        Event::State { point, .. } => point,
        Event::Occurrence { occurrence } => &occurrence.point,
        _ => return Ok(None),
    };
    let (device, key) = point
        .split()
        .ok_or_else(|| anyhow::anyhow!("invalid Hub-owned point"))?;
    if moli_core::privacy::code_property(key) {
        return Ok(None);
    }
    let Some(owner) = actor.owners.get_mut(device.instance().as_str()) else {
        return Ok(None);
    };
    if matches!(output.event, Event::State { .. }) {
        let current = actor
            .hub
            .describe(&device)
            .and_then(|(d, _)| d.point(key).cloned());
        // An old unit/type is never reinterpreted under a later descriptor.
        if current != output.spec {
            return Ok(None);
        }
        let described = owner
            .description
            .as_ref()
            .and_then(|d| d.devices.iter().find(|d| d.id == device))
            .and_then(|d| d.point(key));
        if described != output.spec.as_ref()
            || owner.candidate.is_some()
            || !owner.active.load(Ordering::Acquire)
        {
            return Ok(Some(output));
        }
    }
    let (point, value, source_ms, occurrence) = match output.event {
        Event::State {
            point,
            value,
            ts,
            source_ts,
        } => (point, value, source_ts.unwrap_or(ts), None),
        Event::Occurrence { occurrence } => (
            occurrence.point.clone(),
            occurrence.value.clone(),
            occurrence.ts,
            Some(occurrence),
        ),
        _ => return Ok(None),
    };
    let mut stamp = stamp(owner, source_ms, &value)?;
    if let Some((previous, before)) = actor.hub.module_present(&point)
        && previous == value
        && before.source_ms == source_ms
    {
        stamp.changed_ms = before.changed_ms;
    }
    let rank = next_rank(&actor.rank)?;
    if let Some(occurrence) = occurrence {
        super::outbound::source(
            owner,
            &actor.publisher,
            "evt",
            &owner.spec.id,
            &serde_json::json!({"v":1,"rank":rank,"point":point,"value":value,"stamp":stamp,"occurrence":occurrence}),
        )?;
    } else {
        actor.hub.stamp_owned(&point, &value, stamp.clone());
        super::outbound::source(
            owner,
            &actor.publisher,
            "val",
            &owner.spec.id,
            &Official {
                v: 1,
                rank,
                point: point.clone(),
                value,
                stamp,
                available: actor
                    .hub
                    .device(&device)
                    .is_some_and(|d| d.online == Some(true)),
            },
        )?;
    }
    owner.last_rank.fetch_max(rank, Ordering::AcqRel);
    actor.gateway.record(owner, rank);
    Ok(None)
}

fn stamp(owner: &super::Owner, source_ms: u64, value: &moli_core::Value) -> Result<Stamp> {
    let generation = owner
        .generation
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| anyhow::anyhow!("Hub-owned source has no generation"))?;
    let now = moli_core::now_ms();
    Ok(Stamp {
        module: owner.spec.id.clone(),
        generation,
        catalogue: owner.catalogue.load(Ordering::Acquire),
        sequence: owner.sequence,
        received_ms: now,
        changed_ms: now,
        source_ms,
        quality: if *value == moli_core::Value::Null {
            "unknown"
        } else {
            "computed"
        }
        .into(),
    })
}
