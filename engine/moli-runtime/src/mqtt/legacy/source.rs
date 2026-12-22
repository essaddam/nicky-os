use super::budget::{Charge, Refusal};
use super::cost;
use super::{
    Arc, BTreeMap, Device, DeviceId, Event, Frame, Ingress, PointId, PointRef, Result, Spec, Value,
    Version, ensure,
};
use moli_modules::wire::{CHUNK, Description, MAX_COLD, MAX_POINTS, nonce};
use std::collections::VecDeque;

#[derive(Clone, Debug)]
struct Cached {
    value: Value,
    source_ms: u64,
    contact: u64,
    /// Lever 2b: the shared version's point, not a copy.
    schema: PointRef,
}

/// H7: one cache entry, its key and slot included.
fn cached(point: &PointId, cached: &Cached) -> u64 {
    cost::arc_str(point.as_str().len())
        + cost::slot::<PointId, Cached>()
        + cost::value(&cached.value)
}

impl super::Held<BTreeMap<PointId, Cached>> {
    /// Stores an entry already paid (`cached`, plus the root when not yet
    /// `rooted`). A replaced entry keeps its old key: the new key and the
    /// old value are released after their drop.
    fn store(&mut self, point: PointId, entry: Cached) {
        self.rooted = true;
        let duplicate = cost::arc_str(point.as_str().len()) + cost::slot::<PointId, Cached>();
        if let Some(old) = self.items.insert(point, entry) {
            let freed = duplicate + cost::value(&old.value);
            drop(old);
            self.charge.shrink(freed);
        }
    }
}

/// H10: a writer that refuses, before any growth, what would exceed
/// `MAX_COLD`; its buffer is allocated once at that capacity.
struct Capped(Vec<u8>);
impl std::io::Write for Capped {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.0.len() + buf.len() > MAX_COLD {
            return Err(std::io::Error::other("facade description bound"));
        }
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// H9: the source's outgoing frames; the charge covers the backing at its
/// capacity and every queued frame (`cost::frame`).
#[derive(Debug)]
pub(super) struct Outgoing {
    frames: VecDeque<Frame>,
    charge: Charge,
}
/// A frame leaving the queue with its charge: the frame drops first (§ 4).
pub(super) struct Popped {
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "held until dropped, before its charge")
    )]
    frame: Frame,
    _charge: Charge,
}
#[cfg(test)]
impl Popped {
    pub fn into_frame(self) -> Frame {
        self.frame
    }
}
impl std::ops::Deref for Outgoing {
    type Target = VecDeque<Frame>;
    fn deref(&self) -> &VecDeque<Frame> {
        &self.frames
    }
}
impl Outgoing {
    fn new(payer: &Charge) -> Result<Self, Refusal> {
        Ok(Self {
            frames: VecDeque::new(),
            charge: payer.sibling(0)?,
        })
    }
    fn backing(capacity: usize) -> u64 {
        cost::bytes(capacity * std::mem::size_of::<Frame>())
    }
    /// Reserves `frame` before it is queued (R5, R6, R8, R9 still build it
    /// first; R7 pays it before its copies with `push_paid`).
    pub fn push_back(&mut self, frame: Frame) -> Result<(), Refusal> {
        let paid = self.charge.sibling(cost::frame(&frame))?;
        self.push_paid(frame, paid)
    }
    /// Queues a frame whose content `paid` covers. A growth of the backing
    /// reserves the whole new capacity before the reallocation, while the
    /// old one still exists, and releases the old one after (R3, B1).
    pub fn push_paid(&mut self, frame: Frame, paid: Charge) -> Result<(), Refusal> {
        debug_assert_eq!(paid.amount(), cost::frame(&frame));
        let capacity = self.frames.capacity();
        if self.frames.len() == capacity {
            let grown = (capacity + 1).next_power_of_two().max(4);
            self.charge.grow(Self::backing(grown))?;
            self.frames.reserve_exact(grown - self.frames.len());
            self.charge.shrink(Self::backing(capacity));
        }
        self.charge.absorb(paid);
        self.frames.push_back(frame);
        Ok(())
    }
    /// What a growth for `n` more frames must have reserved: the whole new
    /// capacity (max(4, next power of 2)), the old one being released after
    /// the reallocation (B1). Zero when the frames fit.
    fn growth(&self, n: usize) -> u64 {
        let len = self.frames.len();
        if len + n <= self.frames.capacity() {
            return 0;
        }
        Self::backing((len + n).next_power_of_two().max(4))
    }
    /// Grows the backing for `n` more frames with a part of `paid`
    /// (reserved with them), so that their pushes never refuse; the old
    /// backing is released after the reallocation.
    fn make_room(&mut self, n: usize, paid: &mut Charge) {
        let growth = self.growth(n);
        if growth > 0 {
            let old = Self::backing(self.frames.capacity());
            self.charge.absorb(paid.split(growth));
            let grown = (self.frames.len() + n).next_power_of_two().max(4);
            self.frames.reserve_exact(grown - self.frames.len());
            self.charge.shrink(old);
        }
    }
    pub fn pop_front(&mut self) -> Option<Popped> {
        let frame = self.frames.pop_front()?;
        let charge = self.charge.split(cost::frame(&frame));
        Some(Popped {
            frame,
            _charge: charge,
        })
    }
    pub fn retain(&mut self, mut keep: impl FnMut(&Frame) -> bool) {
        let mut freed = 0;
        self.frames.retain(|frame| {
            let kept = keep(frame);
            if !kept {
                freed += cost::frame(frame);
            }
            kept
        });
        self.charge.shrink(freed);
    }
    #[cfg(test)]
    pub fn clear(&mut self) {
        self.retain(|_| false);
    }
    #[cfg(test)]
    pub fn take_all(&mut self) -> Vec<Frame> {
        std::iter::from_fn(|| self.pop_front().map(Popped::into_frame)).collect()
    }
    #[cfg(test)]
    pub fn charge(&self) -> u64 {
        self.charge.amount()
    }
}

fn refused(point: &str) -> impl FnOnce(Refusal) -> anyhow::Error + '_ {
    move |refusal| super::refused(point, &refusal)
}

pub(super) struct Source {
    pub spec: Spec,
    pub ingress: Arc<Ingress>,
    events: Arc<super::gate::Inbox>,
    pub(super) devices: super::Held<BTreeMap<DeviceId, Arc<Version>>>,
    cache: super::Held<BTreeMap<PointId, Cached>>,
    availability: super::Held<BTreeMap<DeviceId, (bool, u64)>>,
    pub generation: String,
    pub catalogue: u32,
    sequence: u64,
    described: bool,
    replay_pending: bool,
    pub outgoing: Outgoing,
}
impl Source {
    pub fn new(spec: Spec, ingress: Arc<Ingress>, events: Arc<super::gate::Inbox>) -> Result<Self> {
        let generation = nonce()?;
        ingress.expect_schema(&generation, 1);
        let devices = super::Held::empty(&ingress.fixed).map_err(refused("R13"))?;
        let cache = super::Held::empty(&ingress.fixed).map_err(refused("R13"))?;
        let outgoing = Outgoing::new(&ingress.fixed).map_err(refused("R13"))?;
        let availability = super::Held::empty(&ingress.fixed).map_err(refused("R13"))?;
        Ok(Self {
            spec,
            ingress,
            events,
            devices,
            cache,
            availability,
            generation,
            catalogue: 1,
            sequence: 0,
            described: false,
            replay_pending: false,
            outgoing,
        })
    }
    /// R6, a bound of what describing holds before the frames: the devices'
    /// copies, each kept point's encoded key (a `String`, then its `Arc<str>`,
    /// both ≤ 64 bytes: `wire::point_key`), the `Health` table, the capped
    /// writer and every frame with the backing they need (T3, H10, H9).
    fn description_cost(&self) -> u64 {
        let n = self.devices.len();
        let points = self.devices.values().map(|d| d.points.len()).sum::<usize>();
        let copies = self
            .devices
            .values()
            .fold(cost::bytes(n * std::mem::size_of::<Device>()), |sum, v| {
                sum + cost::device(v)
            });
        let keys = cost::bytes(points) * (64 + cost::arc_str(64));
        let health = self.devices.keys().fold(
            cost::held::<DeviceId, moli_modules::health::Cadence>(n),
            |sum, id| sum + cost::arc_str(id.as_str().len()),
        );
        let chunks = MAX_COLD.div_ceil(CHUNK);
        let frames =
            cost::bytes(chunks * (self.spec.module.id.len() + self.generation.len()) + MAX_COLD);
        // One frame more: a `Replace` may be queued first (R5).
        copies + keys + health + cost::bytes(MAX_COLD) + frames + self.outgoing.growth(chunks + 1)
    }
    /// H10: the serialized description, refused before it grows past
    /// `MAX_COLD` (the same limit, checked during the writing).
    fn description(&self) -> Result<Vec<u8>> {
        let mut devices = self
            .devices
            .values()
            .map(|version| version.device.clone())
            .collect::<Vec<_>>();
        let mut keys = self
            .ingress
            .keys
            .lock()
            .map_err(|_| anyhow::anyhow!("keys poisoned"))?;
        for device in &mut devices {
            device
                .points
                .retain(|p| !moli_core::privacy::code_property(&p.key));
            for point in &mut device.points {
                point.key = keys.encode(&device.id, &point.key)?.into();
            }
        }
        drop(keys);
        ensure!(
            devices.iter().map(|d| d.points.len()).sum::<usize>() <= MAX_POINTS,
            "facade point bound"
        );
        let health = moli_modules::health::Health {
            devices: devices
                .iter()
                .map(|d| {
                    (
                        d.id.clone(),
                        self.spec
                            .devices
                            .get(&d.id)
                            .copied()
                            .unwrap_or(self.spec.cadence),
                    )
                })
                .collect(),
            ..Default::default()
        };
        let mut capped = Capped(Vec::with_capacity(MAX_COLD));
        serde_json::to_writer(
            &mut capped,
            &Description {
                devices,
                catalogues: vec![],
                health,
            },
        )
        .map_err(|error| {
            if error.is_io() {
                anyhow::anyhow!("facade description bound")
            } else {
                error.into()
            }
        })?;
        Ok(capped.0)
    }
    /// R6: reserved before the devices are copied; a refusal queues nothing.
    pub fn declare(&mut self) -> Result<()> {
        let paid = self
            .outgoing
            .charge
            .sibling(self.description_cost())
            .map_err(refused("R6"))?;
        self.declare_paid(paid)
    }
    fn declare_paid(&mut self, paid: Charge) -> Result<()> {
        let bytes = self.description()?;
        self.queue_description(&bytes, paid)
    }
    /// Queues the description's chunks under the current generation, from
    /// `paid` (R6): infallible once the backing has room.
    fn queue_description(&mut self, bytes: &[u8], mut paid: Charge) -> Result<()> {
        let total = u16::try_from(bytes.len().div_ceil(CHUNK))?;
        self.outgoing.make_room(usize::from(total), &mut paid);
        for (index, chunk) in bytes.chunks(CHUNK).enumerate() {
            let frame = Frame::Describe {
                v: 1,
                module: self.spec.module.id.clone(),
                generation: self.generation.clone(),
                catalogue: self.catalogue,
                index: u16::try_from(index)?,
                total,
                bytes: chunk.to_vec(),
            };
            #[cfg(any(test, feature = "facade-contract-test"))]
            super::super::probe::prepared(&self.spec.module.source_ref, &frame, None);
            let part = paid.split(cost::frame(&frame));
            self.outgoing
                .push_paid(frame, part)
                .map_err(refused("R6"))?;
        }
        self.described = true;
        Ok(())
    }
    pub fn complete(&self, frame: Frame) {
        self.ingress.enqueue(Event::Result(Box::new(frame)));
    }
    fn next_sequence(&mut self) -> Result<u64> {
        self.sequence = self
            .sequence
            .checked_add(1)
            .ok_or_else(|| anyhow::anyhow!("facade sequence exhausted"))?;
        Ok(self.sequence)
    }
    pub fn flush(&mut self) -> Result<()> {
        #[cfg(any(test, feature = "facade-contract-test"))]
        let _step = super::super::probe::step(&self.spec.module.source_ref);
        let Some(dirty) = self.receive_inventory() else {
            // T1 refused: nothing moved. ponytail: lot 2 isolates the source
            // through its incident cell; until then the facade fails closed.
            self.ingress.fail();
            return Ok(());
        };
        if dirty {
            self.renew()?;
        }
        let state = self.ingress.schema_state(&self.generation, self.catalogue);
        if state == super::SchemaState::Ready && self.replay_pending {
            self.replay_pending = false;
            self.replay(None)?;
        }
        let Ok(moved) = self.events.take(|event| {
            !matches!(event, Event::Upsert(_) | Event::Remove(_))
                && (!matches!(event, Event::State { .. }) || state != super::SchemaState::Waiting)
        }) else {
            self.ingress.fail();
            return Ok(());
        };
        // The charges stay bound until the events are consumed (§ 4).
        let super::gate::Moved { events, .. } = moved;
        let mut discarded = 0;
        for event in events {
            if matches!(event, Event::State { .. }) && state != super::SchemaState::Ready {
                discarded += 1;
            } else {
                self.publish_event(event)?;
            }
        }
        if discarded > 0 {
            tracing::warn!(module=%self.spec.module.id,?state,discarded,code="facade_schema_failed","unpresented facade data cancelled");
        }
        Ok(())
    }
    /// Moves the queued inventory into the source's table (T1, H2 → H3);
    /// `None` when the move was refused, else whether the table changed.
    fn receive_inventory(&mut self) -> Option<bool> {
        let (moved, cancelled) = self.events.inventory(self.described).ok()?;
        if cancelled > 0 {
            tracing::warn!(module=%self.spec.module.id,cancelled,code="facade_wait_replaced","unpresented pulses cancelled");
        }
        let super::gate::Moved {
            events: inventory,
            contents,
            ..
        } = moved;
        // H2 → H3: the versions' charge joins the table; what the table does
        // not keep (a root already paid, replaced versions, removed ids) is
        // released below, after the real drops.
        self.devices.charge.absorb(contents);
        let (root, mut freed, mut dirty) = (cost::root::<DeviceId, Arc<Version>>(), 0, false);
        for event in inventory {
            match event {
                Event::Upsert(device) => {
                    dirty |= self
                        .devices
                        .get(&device.id)
                        .is_none_or(|held| held.device != device.device);
                    if self.devices.rooted {
                        freed += root;
                    }
                    self.devices.store(device);
                }
                Event::Remove(device) => {
                    dirty |= self.devices.unstore(&device);
                    if self.availability.items.remove(&device).is_some() {
                        // H8, a pure release after the drop.
                        let entry = cost::slot::<DeviceId, (bool, u64)>()
                            + cost::arc_str(device.as_str().len());
                        self.availability.charge.shrink(entry);
                    }
                    freed += cost::arc_str(device.as_str().len());
                }
                _ => unreachable!(),
            }
        }
        self.devices.charge.shrink(freed);
        Some(dirty)
    }
    /// A changed table: renews the catalogue (R5) and the description (R6),
    /// then drops the cache entries the new catalogue no longer reads.
    fn renew(&mut self) -> Result<()> {
        let initial = !self.described;
        if self.described {
            ensure!(self.catalogue < 129, "facade catalogue renewal bound");
            // R5, before the new generation: the `Replace` (the old
            // generation it carries, the next one's copy) and the whole
            // description (R6); a refusal keeps the generation and the
            // previous inventory, nothing is queued.
            // Two growths may follow one another (the `Replace`, then the
            // chunks): each new capacity is paid whole (B1).
            let replace = cost::bytes(self.spec.module.id.len() + 2 * cost::GENERATION)
                + self.outgoing.growth(1);
            let mut paid = self
                .outgoing
                .charge
                .sibling(replace + self.description_cost())
                .map_err(refused("R5"))?;
            // N2a: the description (which may fail: a nested R4, a bound)
            // is built before the generation changes; it does not depend
            // on it. A failure leaves generation, catalogue and queue as
            // they were.
            let bytes = self.description()?;
            let old = std::mem::replace(&mut self.generation, nonce()?);
            self.catalogue += 1;
            self.sequence = 0;
            self.ingress.expect_schema(&self.generation, self.catalogue);
            let frame = Frame::Replace {
                v: 1,
                module: self.spec.module.id.clone(),
                generation: old,
                next_generation: self.generation.clone(),
                catalogue: self.catalogue,
            };
            self.outgoing.make_room(1, &mut paid);
            let part = paid.split(cost::frame(&frame));
            self.outgoing
                .push_paid(frame, part)
                .map_err(refused("R5"))?;
            self.queue_description(&bytes, paid)?;
        } else {
            self.declare()?;
        }
        if initial {
            // R9 (N2b): a refused beat is omitted, never an error.
            let _omitted_if_refused = self.beat();
        }
        let mut freed = 0;
        let devices = &self.devices;
        let ingress = &self.ingress;
        self.cache.items.retain(|point, entry| {
            let current = point.split().and_then(|(device, key)| {
                let version = devices.get(&device)?;
                let index = version.points.iter().position(|p| {
                    p.access.read
                        && p.kind == entry.schema.spec().kind
                        && p.unit == entry.schema.spec().unit
                        && ingress
                            .point(&device, &p.key)
                            .is_some_and(|p| p.split().is_some_and(|(_, k)| k == key))
                })?;
                Some(PointRef {
                    version: version.clone(),
                    index,
                })
            });
            if let Some(current) = current {
                // N1: a kept entry follows the current version, so the cache
                // never keeps a replaced version alive (lever 2b).
                entry.schema = current;
                true
            } else {
                freed += cached(point, entry);
                false
            }
        });
        // A pure release path (P4): after the real drops.
        self.cache.charge.shrink(freed);
        self.replay_pending = !self.cache.is_empty();
        Ok(())
    }
    fn publish_event(&mut self, event: Event) -> Result<()> {
        match event {
            Event::Result(frame) => self.outgoing.push_back(*frame).map_err(refused("R11"))?,
            Event::State {
                device,
                key,
                value,
                source_ms,
                contact,
                pulse,
                cached,
                schema,
            } => {
                let Some(spec) = self.devices.get(&device).and_then(|d| d.point(&key)) else {
                    return Ok(());
                };
                let wanted = schema.spec();
                if !spec.access.read || spec.kind != wanted.kind || spec.unit != wanted.unit {
                    return Ok(());
                }
                let occurrence = spec.kind.is_occurrence();
                if occurrence && (!pulse || cached) {
                    return Ok(());
                }
                let value = if value == Value::Null {
                    value
                } else {
                    match super::reading(&spec.kind, &value) {
                        Ok(value) => value,
                        Err(_) if !occurrence => Value::Null,
                        Err(_) => return Ok(()),
                    }
                };
                let point = self
                    .ingress
                    .point(&device, &key)
                    .ok_or_else(|| anyhow::anyhow!("facade key mapping"))?;
                let mut paid = self.observation_paid(&device, &point, &value, occurrence)?;
                if occurrence {
                    self.occurrence_status(&device, contact, &mut paid)?;
                }
                let sequence = self.next_sequence()?;
                let frame = if occurrence {
                    Frame::Occur {
                        v: 1,
                        module: self.spec.module.id.clone(),
                        generation: self.generation.clone(),
                        catalogue: self.catalogue,
                        sequence,
                        point: point.clone(),
                        value: value.clone(),
                        source_ms,
                    }
                } else {
                    Frame::Observe {
                        v: 1,
                        module: self.spec.module.id.clone(),
                        generation: self.generation.clone(),
                        catalogue: self.catalogue,
                        sequence,
                        point: point.clone(),
                        value: value.clone(),
                        source_ms,
                        contact,
                        cached,
                        pulse,
                    }
                };
                #[cfg(any(test, feature = "facade-contract-test"))]
                super::super::probe::prepared(&self.spec.module.source_ref, &frame, Some(contact));
                let frame_paid = paid.split(cost::frame(&frame));
                self.outgoing
                    .push_paid(frame, frame_paid)
                    .map_err(refused("R7"))?;
                // Published first: a refused frame never leaves a fresher
                // cache than the wire.
                if !occurrence {
                    self.cache.charge.absorb(paid);
                    self.cache.store(
                        point,
                        Cached {
                            value,
                            source_ms,
                            contact,
                            schema,
                        },
                    );
                }
            }
            Event::Availability(device, online, contact) => {
                self.publish_availability(device, online, contact)?;
            }
            _ => unreachable!(),
        }
        Ok(())
    }
    /// The status an occurrence is preceded by, paid from the R7 reservation.
    fn occurrence_status(
        &mut self,
        device: &DeviceId,
        contact: u64,
        paid: &mut Charge,
    ) -> Result<()> {
        let online = self
            .availability
            .get(device)
            .is_none_or(|(online, _)| *online);
        let status = self.status(device.clone(), online, contact, false)?;
        let part = paid.split(cost::frame(&status));
        self.outgoing
            .push_paid(status, part)
            .map_err(refused("R7"))?;
        Ok(())
    }
    /// R3 and H8 (N2c): the new entry and the status frame (with the room it
    /// needs) are paid together before either exists; a refusal changes
    /// nothing.
    fn publish_availability(&mut self, device: DeviceId, online: bool, contact: u64) -> Result<()> {
        if !self.devices.contains_key(&device) {
            return Ok(());
        }
        let entry = if self.availability.contains_key(&device) {
            0
        } else {
            let root = if self.availability.rooted {
                0
            } else {
                cost::root::<DeviceId, (bool, u64)>()
            };
            root + cost::slot::<DeviceId, (bool, u64)>() + cost::arc_str(device.as_str().len())
        };
        let status = cost::bytes(self.spec.module.id.len() + self.generation.len())
            + cost::arc_str(device.as_str().len());
        let mut paid = self
            .availability
            .charge
            .sibling(entry + status + self.outgoing.growth(1))
            .map_err(refused("R3"))?;
        if entry > 0 {
            self.availability.charge.absorb(paid.split(entry));
            self.availability.rooted = true;
        }
        self.availability
            .items
            .insert(device.clone(), (online, contact));
        let frame = self.status(device, online, contact, false)?;
        self.outgoing.make_room(1, &mut paid);
        let part = paid.split(cost::frame(&frame));
        self.outgoing
            .push_paid(frame, part)
            .map_err(refused("R3"))?;
        Ok(())
    }
    /// R7, before the copies: the frame (H9, with the occurrence's status)
    /// and the cache's new entry (H7); a replaced entry is released after
    /// its drop.
    fn observation_paid(
        &self,
        device: &DeviceId,
        point: &PointId,
        value: &Value,
        occurrence: bool,
    ) -> Result<Charge> {
        let strings = cost::bytes(self.spec.module.id.len() + self.generation.len());
        let observed = strings + cost::arc_str(point.as_str().len()) + cost::value(value);
        let status = strings + cost::arc_str(device.as_str().len());
        let root = if self.cache.rooted {
            0
        } else {
            cost::root::<PointId, Cached>()
        };
        let entry = root
            + cost::arc_str(point.as_str().len())
            + cost::slot::<PointId, Cached>()
            + cost::value(value);
        let cost = observed + if occurrence { status } else { entry };
        self.cache.charge.sibling(cost).map_err(refused("R7"))
    }
    fn status(
        &mut self,
        device: DeviceId,
        online: bool,
        contact: u64,
        cached: bool,
    ) -> Result<Frame> {
        let sequence = self.next_sequence()?;
        Ok(Frame::Availability {
            v: 1,
            module: self.spec.module.id.clone(),
            generation: self.generation.clone(),
            catalogue: self.catalogue,
            sequence,
            device,
            online,
            contact,
            cached,
        })
    }
    /// R8, before the copies: the temporary copies of the cache and of the
    /// availabilities (H11) and every frame of the replay (H9), the
    /// `Synced` closing a resync included, with the backing they need. A
    /// refusal queues nothing.
    fn replay(&mut self, synced: Option<String>) -> Result<()> {
        let (cost, ..) = self.replay_cost(synced.as_deref(), 0);
        let paid = self.cache.charge.sibling(cost).map_err(refused("R8"))?;
        self.replay_paid(synced, paid)
    }
    /// R8's amount, with `ahead` frames queued first by the same operation:
    /// (total, the copies' part, the replay's frames).
    fn replay_cost(&self, synced: Option<&str>, ahead: usize) -> (u64, u64, usize) {
        let strings = cost::bytes(self.spec.module.id.len() + self.generation.len());
        let observed = self.cache.items.iter().fold(0, |sum: u64, (point, entry)| {
            sum + strings + cost::arc_str(point.as_str().len()) + cost::value(&entry.value)
        });
        let statuses = self.availability.keys().fold(0, |sum: u64, device| {
            sum + strings + cost::arc_str(device.as_str().len())
        });
        let closing = synced.map_or(0, |id| strings + cost::bytes(id.len()));
        let availability_copy = self.availability.keys().fold(
            cost::held::<DeviceId, (bool, u64)>(self.availability.len()),
            |sum, device| sum + cost::arc_str(device.as_str().len()),
        );
        let copies = self.cache.charge.amount() + availability_copy;
        let frames =
            self.cache.items.len() + self.availability.len() + usize::from(synced.is_some());
        let growth = self.outgoing.growth(ahead + frames);
        (
            copies + observed + statuses + closing + growth,
            copies,
            frames,
        )
    }
    fn replay_paid(&mut self, synced: Option<String>, mut paid: Charge) -> Result<()> {
        let (_, copies, frames) = self.replay_cost(synced.as_deref(), 0);
        // Released when this function returns, after the copies' drops.
        let _copies = paid.split(copies);
        self.outgoing.make_room(frames, &mut paid);
        let first = self.sequence.checked_add(1);
        for (point, cached) in self.cache.items.clone() {
            let sequence = self.next_sequence()?;
            let frame = Frame::Observe {
                v: 1,
                module: self.spec.module.id.clone(),
                generation: self.generation.clone(),
                catalogue: self.catalogue,
                sequence,
                point,
                value: cached.value,
                source_ms: cached.source_ms,
                contact: cached.contact,
                cached: true,
                pulse: false,
            };
            #[cfg(any(test, feature = "facade-contract-test"))]
            super::super::probe::prepared(
                &self.spec.module.source_ref,
                &frame,
                Some(cached.contact),
            );
            let part = paid.split(cost::frame(&frame));
            self.outgoing
                .push_paid(frame, part)
                .map_err(refused("R8"))?;
        }
        for (device, (online, contact)) in self.availability.items.clone() {
            let status = self.status(device, online, contact, true)?;
            let part = paid.split(cost::frame(&status));
            self.outgoing
                .push_paid(status, part)
                .map_err(refused("R8"))?;
        }
        if let Some(id) = synced {
            let frame = Frame::Synced {
                v: 1,
                module: self.spec.module.id.clone(),
                generation: self.generation.clone(),
                id,
                first: first.ok_or_else(|| anyhow::anyhow!("sequence exhausted"))?,
                last: self.sequence,
            };
            let part = paid.split(cost::frame(&frame));
            self.outgoing
                .push_paid(frame, part)
                .map_err(refused("R8"))?;
        }
        Ok(())
    }
    pub fn resync(&mut self, id: String, describe: bool) -> Result<()> {
        #[cfg(any(test, feature = "facade-contract-test"))]
        let _step = super::super::probe::step(&self.spec.module.source_ref);
        ensure!(self.sequence < u64::MAX, "sequence exhausted");
        // R6 + R8 (N2c): the description and the replay are paid together
        // before anything is queued; the replay's room counts the chunks
        // queued ahead of it.
        let description = if describe { self.description_cost() } else { 0 };
        let ahead = if describe {
            MAX_COLD.div_ceil(CHUNK)
        } else {
            0
        };
        let (replay, ..) = self.replay_cost(Some(&id), ahead);
        let mut paid = self
            .cache
            .charge
            .sibling(description + replay)
            .map_err(refused("R8"))?;
        if describe {
            let bytes = self.description()?;
            let part = paid.split(description);
            self.queue_description(&bytes, part)?;
        }
        self.replay_paid(Some(id), paid)
    }
    /// N1: every kept cache entry points into its device's current version.
    #[cfg(test)]
    pub fn cache_follows_versions(&self) -> bool {
        self.cache.items.iter().all(|(point, entry)| {
            point
                .split()
                .and_then(|(device, _)| self.devices.get(&device))
                .is_some_and(|version| Arc::ptr_eq(version, &entry.schema.version))
        })
    }
    #[cfg(test)]
    pub fn cache_charge(&self) -> u64 {
        self.cache.charge.amount()
    }
    /// Root and slot of the cache table, for tests outside this module.
    #[cfg(test)]
    pub fn cache_nodes() -> (u64, u64) {
        (
            cost::root::<PointId, Cached>(),
            cost::slot::<PointId, Cached>(),
        )
    }
    /// N5: what the source's own containers hold.
    #[cfg(test)]
    pub fn charges(&self) -> u64 {
        self.devices.charge.amount()
            + self.cache.charge.amount()
            + self.availability.charge.amount()
            + self.outgoing.charge()
    }
    /// R11 (H19, T5): the delivery's transient copies of a frame: its
    /// encoding (≤ 2 × the packet, M3 L), the broker's copy of the body and
    /// two copies of the topic. Released when the delivery returns.
    pub fn transit(&self, family: &str) -> Result<Charge, Refusal> {
        let topic = "moli/v1//".len() + family.len() + self.spec.module.id.len();
        self.outgoing
            .charge
            .sibling(cost::bytes(3 * cost::MAX_PACKET + 2 * topic))
    }
    /// R9: a `Seen` is paid before it is built; the heartbeat omits it on
    /// refusal (the missing beat follows `health.rs`).
    pub fn beat(&mut self) -> Result<(), Refusal> {
        let strings = cost::bytes(self.spec.module.id.len() + self.generation.len());
        let mut paid = self
            .outgoing
            .charge
            .sibling(strings + self.outgoing.growth(1))?;
        self.outgoing.make_room(1, &mut paid);
        let seen = self.seen();
        self.outgoing.push_paid(seen, paid)
    }
    pub fn seen(&self) -> Frame {
        Frame::Seen {
            v: 1,
            module: self.spec.module.id.clone(),
            generation: self.generation.clone(),
            sequence: self.sequence,
            points: vec![],
        }
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        self.events.close();
    }
}

#[cfg(test)]
mod capped_tests {
    use super::*;
    use std::io::Write as _;

    /// H10: the writer is allocated once at `MAX_COLD` and refuses, before
    /// growing, what would exceed it.
    #[test]
    fn the_description_writer_refuses_before_growing_past_max_cold() {
        let mut writer = Capped(Vec::with_capacity(MAX_COLD));
        writer.write_all(&vec![b'a'; MAX_COLD]).unwrap();
        assert!(writer.write_all(b"b").is_err());
        assert_eq!((writer.0.len(), writer.0.capacity()), (MAX_COLD, MAX_COLD));
    }

    /// H9 and B1: growing the outgoing queue from 4 to 8 pays both backings
    /// during the reallocation; afterwards only the new one stays charged.
    #[test]
    fn a_growth_of_the_outgoing_queue_pays_both_backings() {
        use super::super::budget::{BudgetBook, Payer};
        let frame = || Frame::Lost {
            v: 1,
            module: String::new(),
            generation: String::new(),
        };
        let size = cost::bytes(std::mem::size_of::<Frame>());
        for (room, grows) in [(4 + 8 - 1, false), (4 + 8, true)] {
            let book = BudgetBook::new(u64::MAX, &[room * size]);
            let payer = book.reserve(Payer::Source(0), 0).unwrap();
            let mut outgoing = Outgoing::new(&payer).unwrap();
            for _ in 0..4 {
                outgoing
                    .push_paid(frame(), payer.sibling(0).unwrap())
                    .unwrap();
            }
            let pushed = outgoing.push_paid(frame(), payer.sibling(0).unwrap());
            assert_eq!(pushed.is_ok(), grows, "room {room}");
            assert_eq!(outgoing.charge(), if grows { 8 } else { 4 } * size);
        }
    }
}
