//! Cost functions of the admission model (v6.2, § 1 and § 1.6).
//!
//! Sizes come from `size_of` on the build target (E). The `BTreeMap` node
//! layout and the tokio constants depend on their library (L): the
//! measurement on the implemented facade validates them (§ 8, M1 and M4).

use std::mem::{align_of, size_of};

/// Rounds up to 8 bytes, the allocator granularity the M1–M4 measurements use.
pub(super) const fn round8(n: usize) -> usize {
    n.div_ceil(8) * 8
}

pub(super) fn bytes(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

/// `ArcInner<T>`: two counters and the value (§ 1.6, E).
pub(super) fn arc<T>() -> u64 {
    bytes(round8(2 * size_of::<usize>() + size_of::<T>()))
}

/// `Arc<str>` of `len` bytes: ⌈(16 + len)/8⌉ × 8 (§ 1.6, E).
pub(super) fn arc_str(len: usize) -> u64 {
    bytes(round8(2 * size_of::<usize>() + len))
}

/// `BTreeMap` leaf and internal node for (K, V): parent pointer, 11 keys,
/// 11 values, parent index and length, rounded to the node's alignment;
/// an internal node adds 12 edges (L, std; equal to every M1 constant).
pub(super) fn nodes<K, V>() -> (u64, u64) {
    const CAPACITY: usize = 11;
    let align = align_of::<K>()
        .max(align_of::<V>())
        .max(align_of::<usize>());
    let raw = size_of::<usize>() + CAPACITY * (size_of::<K>() + size_of::<V>()) + 4;
    let leaf = raw.div_ceil(align) * align;
    (
        bytes(leaf),
        bytes(leaf + (CAPACITY + 1) * size_of::<usize>()),
    )
}

/// Nodes of a `BTreeMap` holding `n` entries (§ 1.6, M1): E up to 12 keys,
/// L beyond.
pub(super) fn map<K, V>(n: usize) -> u64 {
    let (leaf, internal) = nodes::<K, V>();
    match n {
        0 => 0,
        1..=11 => leaf,
        12 => internal + 2 * leaf,
        _ => bytes(1 + (n - 1) / 5).saturating_mul(internal),
    }
}

/// What the `n`-th entry adds to a map of `n - 1` entries.
pub(super) fn map_entry<K, V>(n: usize) -> u64 {
    map::<K, V>(n).saturating_sub(map::<K, V>(n.saturating_sub(1)))
}

/// Root node of a non-empty `BTreeMap<K, V>`, counted as an internal node.
pub(super) fn root<K, V>() -> u64 {
    nodes::<K, V>().1
}

/// What each entry adds to the map's charge: ⌈internal / 5⌉. With the root,
/// `root + n × slot` ≥ (1 + ⌊(n − 1)/5⌋) × internal (M1, L), whatever the
/// order of insertions, and stays additive, so an entry's charge moves with
/// it (N5: transfers inside a source never check).
pub(super) fn slot<K, V>() -> u64 {
    root::<K, V>().div_ceil(5)
}

/// Nodes of a map of `n` entries under the additive form.
pub(super) fn held<K, V>(n: usize) -> u64 {
    match n {
        0 => 0,
        _ => root::<K, V>().saturating_add(bytes(n).saturating_mul(slot::<K, V>())),
    }
}

pub(super) fn value(value: &moli_core::Value) -> u64 {
    match value {
        moli_core::Value::Text(text) => arc_str(text.len()),
        _ => 0,
    }
}

/// Walk of a `PointSpec` (M3, E): every `Arc<str>` block is charged, since
/// a driver's `Arc` has no established budget identity (§ 3.1, conservative).
pub(super) fn point(point: &moli_core::PointSpec) -> u64 {
    let mut total = arc_str(point.key.len()).saturating_add(arc_str(point.label.len()));
    match &point.kind {
        moli_core::Kind::Enum { values } => {
            total =
                total.saturating_add(bytes(values.capacity() * size_of::<std::sync::Arc<str>>()));
            for text in values {
                total = total.saturating_add(arc_str(text.len()));
            }
        }
        moli_core::Kind::Temporal { spec } => {
            total = total.saturating_add(spec.timezone.as_ref().map_or(0, |z| arc_str(z.len())));
        }
        _ => {}
    }
    if let Some(moli_core::Unit::Other(symbol)) = &point.unit {
        total = total.saturating_add(arc_str(symbol.len()));
    }
    total
}

/// Walk of a retained `Device` (M3, E): its texts, members and points at
/// their real capacities. Each retention pays the whole walk (§ 3.1).
pub(super) fn device(device: &moli_core::Device) -> u64 {
    let texts = [
        Some(device.id.as_str().len()),
        Some(device.instance.as_str().len()),
        Some(device.native_name.len()),
        device.manufacturer.as_ref().map(|t| t.len()),
        device.model.as_ref().map(|t| t.len()),
        device.description.as_ref().map(|t| t.len()),
        device.native_room.as_ref().map(|t| t.len()),
    ];
    let mut total = texts
        .into_iter()
        .flatten()
        .fold(0, |sum: u64, len| sum.saturating_add(arc_str(len)));
    total = total.saturating_add(bytes(
        device.members.capacity() * size_of::<moli_core::DeviceId>(),
    ));
    for member in &device.members {
        total = total.saturating_add(arc_str(member.as_str().len()));
    }
    total = total.saturating_add(bytes(
        device.points.capacity() * size_of::<moli_core::PointSpec>(),
    ));
    device
        .points
        .iter()
        .fold(total, |sum, p| sum.saturating_add(point(p)))
}

/// An inventory version in transit (H2): the version is shared (its block
/// pays for itself); the event prepays the root and the slot it may take in
/// the source's table (H3) at R1.
pub(super) fn upsert() -> u64 {
    root::<moli_core::DeviceId, std::sync::Arc<super::Version>>()
        + slot::<moli_core::DeviceId, std::sync::Arc<super::Version>>()
}

/// What a queued event holds besides its slot in the backing (H2, H5, H16).
/// An inventory version also carries the node it will take in the source's
/// table (H3), reserved with it at R1.
pub(super) fn event(event: &super::Event) -> u64 {
    use super::Event;
    match event {
        Event::Taken => 0,
        Event::Upsert(_) => upsert(),
        Event::Remove(id) | Event::Availability(id, ..) => arc_str(id.as_str().len()),
        // Lever 2a: the schema is a shared version's point, not a copy.
        Event::State {
            device,
            key,
            value: v,
            ..
        } => [
            arc_str(device.as_str().len()),
            bytes(key.capacity()),
            value(v),
        ]
        .iter()
        .fold(0, |sum, cost| sum.saturating_add(*cost)),
        Event::Result(f) => {
            bytes(round8(size_of::<moli_modules::wire::Frame>())).saturating_add(self::frame(f))
        }
    }
}

/// What a frame holds besides its slot (H9, M3 E): its strings at their
/// capacities, `Arc` blocks charged at each retention (§ 3.1), its vectors.
pub(super) fn frame(frame: &moli_modules::wire::Frame) -> u64 {
    use moli_modules::wire::Frame as F;
    let text = |s: &String| bytes(s.capacity());
    let id = |s: &str| arc_str(s.len());
    let common = match frame {
        F::Request { epoch, .. } | F::Snapshot { epoch, .. } => text(epoch),
        F::Describe {
            module, generation, ..
        }
        | F::Observe {
            module, generation, ..
        }
        | F::Seen {
            module, generation, ..
        }
        | F::Availability {
            module, generation, ..
        }
        | F::Occur {
            module, generation, ..
        }
        | F::Replace {
            module, generation, ..
        }
        | F::Resync {
            module, generation, ..
        }
        | F::Synced {
            module, generation, ..
        }
        | F::Lost {
            module, generation, ..
        }
        | F::Command {
            module, generation, ..
        }
        | F::Cancel {
            module, generation, ..
        }
        | F::Result {
            module, generation, ..
        } => text(module).saturating_add(text(generation)),
    };
    let own = match frame {
        F::Describe { bytes: data, .. } => bytes(data.capacity()),
        F::Observe {
            point, value: v, ..
        }
        | F::Occur {
            point, value: v, ..
        } => id(point.as_str()).saturating_add(value(v)),
        F::Seen { points, .. } => points.iter().fold(
            bytes(points.capacity() * size_of::<moli_modules::health::Contact>()),
            |t, c| t.saturating_add(id(c.point.as_str())),
        ),
        F::Availability { device, .. } => id(device.as_str()),
        F::Replace {
            next_generation: other,
            ..
        }
        | F::Resync { id: other, .. }
        | F::Synced { id: other, .. }
        | F::Cancel { id: other, .. }
        | F::Result { id: other, .. }
        | F::Snapshot { id: other, .. } => text(other),
        F::Lost { .. } => 0,
        F::Command {
            id: other,
            point,
            value: v,
            ..
        } => text(other)
            .saturating_add(id(point.as_str()))
            .saturating_add(value(v)),
        F::Request {
            id: other,
            point,
            value: v,
            generation,
            ..
        } => text(other)
            .saturating_add(id(point.as_str()))
            .saturating_add(value(v))
            .saturating_add(text(generation)),
    };
    common.saturating_add(own)
}

/// tokio 1.x on the product target (M4, L).
pub(super) const INTERVAL: u64 = 112;
/// `JoinSet::<Frame>::new()`: one `Arc<Mutex<ListsInner>>` (M4, E).
pub(super) const JOIN_SET_BASE: u64 = 72;
/// T2: decoding of the longest admitted `cmd`/`control` frame, escapes
/// included (§ 1.2, L analytic under the ACL hypothesis).
pub(super) const DECODE_PEAK: u64 = 16_594;
/// A generation is a wire nonce: `String::with_capacity(32)` (`wire::nonce`).
pub(super) const GENERATION: usize = 32;
/// `oneshot::<Result<(), CommandError>>` (M4, E).
pub(super) const ONESHOT: u64 = 96;
/// `JoinSet::spawn`: task cell and list entry (M4, E for a 136-byte future).
pub(super) const JOIN_SPAWN: u64 = 312;
/// A published frame is at most one packet (H19/T5).
pub(super) const MAX_PACKET: usize = moli_courtier::MAX_PACKET;

/// R14: base of the facade, paid by the installation only (§ 3.1): N1, the
/// common part of H18, T2, the base of T4 and of the `JoinSet`.
pub(super) fn facade_base(specs: &[super::Spec]) -> u64 {
    let schedule = specs
        .iter()
        .map(|spec| size_of::<String>() + spec.module.id.len())
        .sum::<usize>();
    [
        arc::<super::budget::BudgetBook>(),
        arc::<tokio::sync::Notify>(),
        arc::<std::sync::atomic::AtomicBool>(),
        2 * INTERVAL,
        bytes(schedule),
        JOIN_SET_BASE,
        DECODE_PEAK,
    ]
    .iter()
    .fold(0, |sum, cost| sum.saturating_add(*cost))
}

/// R13: fixed costs of the `n`-th source (1-based), those R15 invokes too:
/// `Arc<Ingress>` and its empty fields, `Arc<Inbox>`, the native command
/// slot (H13, lever 3), its own part of H18 and `Schema`, the `Source` with
/// its generation and spec copy, and its nodes in the `entries` and
/// `sources` tables (P2). The inventory to come is not included.
pub(super) fn source_fixed(spec: &super::Spec, n: usize) -> u64 {
    let id = spec.module.id.len();
    let spec_copy = id
        + spec.module.kind.len()
        + spec.module.source_ref.len()
        + usize::try_from(map::<moli_core::DeviceId, super::Cadence>(
            spec.devices.len(),
        ))
        .unwrap_or(usize::MAX);
    [
        arc::<super::gate::Inbox>(),
        arc::<super::Ingress>(),
        // Lever 3: the single command slot replaces `mpsc(64)` (6 944).
        arc::<crate::driver::NativeSlot>(),
        2 * arc::<std::sync::atomic::AtomicU64>(),
        bytes(id + spec.module.source_ref.len()),
        arc_str(id),
        arc_str(id),
        map_entry::<moli_core::InstanceId, std::sync::Arc<super::Ingress>>(n),
        map_entry::<String, super::source::Source>(n),
        bytes(id + GENERATION + spec_copy),
    ]
    .iter()
    .fold(0, |sum, cost| sum.saturating_add(*cost))
}

#[cfg(test)]
mod tests {
    use super::*;
    use moli_core::{Device, DeviceId, PointId};

    /// The derived node sizes equal the M1 measurements on the product target.
    #[test]
    fn node_sizes_match_the_measured_constants() {
        assert_eq!(nodes::<String, String>(), (544, 640));
        assert_eq!(nodes::<DeviceId, Device>(), (1_952, 2_048));
        assert_eq!(nodes::<DeviceId, (bool, u64)>(), (368, 464));
        assert_eq!(map::<PointId, u64>(0), 0);
        assert_eq!(map_entry::<String, String>(1), 544);
        assert_eq!(map_entry::<String, String>(2), 0);
        assert_eq!(map_entry::<String, String>(12), 640 + 544);
        assert_eq!(arc_str(6), 24);
        assert_eq!(arc_str(28), 48);
    }
}
