//! Compatibility ingress. Never subscribes to official values or broadcast.
mod actor;
pub(crate) mod budget;
mod cost;
mod gate;
pub(crate) use gate::{SchemaIdentity, SchemaState};
mod keys;
mod source;
#[cfg(test)]
mod tests;
use crate::{CommandError, CommandRequest, Hub};
use anyhow::{Result, ensure};
use moli_core::{Device, DeviceId, InstanceId, PointId, Value};
use moli_modules::{
    Module, ModuleLink,
    health::Cadence,
    wire::{Frame, Issue},
};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

const QUEUE: usize = moli_modules::wire::MAX_POINTS;
/// Error text a prepared command may keep (r, § 7 of the admission model).
/// PROPOSAL pending the owner's decision with the upper tier's values; the
/// enumeration test proves every runtime text and the longest marker fit.
pub(crate) const DETAIL_RESERVE: usize = 1_024;

pub(crate) fn reading(kind: &moli_core::Kind, value: &Value) -> Result<Value> {
    if matches!(kind, moli_core::Kind::Numeric { .. }) {
        ensure!(
            value.as_f64().is_some_and(f64::is_finite),
            "invalid numeric reading"
        );
        // Command ranges do not erase an actual measurement (off can read 0).
        return Ok(value.clone());
    }
    Ok(moli_core::validate(kind, value)?)
}

#[derive(Clone, Debug)]
pub struct Spec {
    pub module: Module,
    pub cadence: Cadence,
    pub devices: BTreeMap<DeviceId, Cadence>,
}
impl Spec {
    pub fn validate(&self) -> Result<()> {
        self.cadence.validate()?;
        ensure!(
            self.devices.len() <= moli_modules::wire::MAX_DEVICES,
            "facade health bound"
        );
        for (id, cadence) in &self.devices {
            ensure!(
                id.instance().as_str() == self.module.id,
                "foreign facade health device"
            );
            cadence.validate()?;
        }
        Ok(())
    }
}

#[derive(Debug, Default)]
pub(crate) struct Book(pub(crate) OnceLock<BTreeMap<InstanceId, Arc<Ingress>>>);

#[derive(Debug)]
pub(crate) struct Ingress {
    running: AtomicBool,
    contact: AtomicU64,
    metadata_revision: Arc<AtomicU64>,
    wake: Arc<tokio::sync::Notify>,
    events: Arc<gate::Inbox>,
    schema_gate: Mutex<gate::Schema>,
    /// Lever 3: the source's single command slot (H13).
    native: Arc<crate::driver::NativeSlot>,
    registered: AtomicBool,
    devices: Mutex<Held<Versions>>,
    keys: Mutex<Held<BTreeMap<DeviceId, keys::Keys>>>,
    staged: Mutex<Slot>,
    failed: Arc<AtomicBool>,
    stop: CancellationToken,
    module: Arc<str>,
    /// T4: length of the module kind the work task clones (R10).
    kind: usize,
    /// `facade_detail_truncated`: error texts cut at the response frontier.
    detail_truncated: Arc<AtomicU64>,
    /// R13: the source's fixed costs, released with the last `Ingress`
    /// (it outlives the `Source`: a conservative release, never early).
    /// Every other reservation of the source is its sibling.
    fixed: budget::Charge,
}

/// A source container and its charge (N5): the charge follows the content
/// by arithmetic at each mutation, and is released with the container.
#[derive(Debug)]
pub(super) struct Held<T> {
    pub items: T,
    pub charge: budget::Charge,
    /// The map's root is charged once, and kept: an emptied map keeps it.
    pub rooted: bool,
}
impl<T> std::ops::Deref for Held<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.items
    }
}
impl<T: Default> Held<T> {
    fn empty(payer: &budget::Charge) -> Result<Self, budget::Refusal> {
        Ok(Self {
            items: T::default(),
            charge: payer.sibling(0)?,
            rooted: false,
        })
    }
}
impl Held<BTreeMap<DeviceId, keys::Keys>> {
    /// H4: the device's entry (R4, before it exists), then its pair.
    fn encode(&mut self, device: &DeviceId, native: &str) -> Result<String> {
        if !self.items.contains_key(device) {
            let root = if self.items.is_empty() {
                cost::root::<DeviceId, keys::Keys>()
            } else {
                0
            };
            self.charge
                .grow(cost::slot::<DeviceId, keys::Keys>() + root)
                .map_err(|refusal| refused("R4", &refusal))?;
            self.items.insert(device.clone(), keys::Keys::default());
        }
        let Self { items, charge, .. } = self;
        items
            .get_mut(device)
            .ok_or_else(|| anyhow::anyhow!("facade key entry"))?
            .encode(native, charge)
    }
}
/// One inventory version (variante allégée, § 9.6), shared by the Ingress,
/// the event in transit, the source's table, the queued states and the
/// cache (levers 2a and 2b) instead of copied. Its block carries its own
/// charge (N5: a charge per block for a shared `Arc`), released with its
/// last holder.
#[derive(Debug)]
pub(super) struct Version {
    pub device: Device,
    _charge: budget::Charge,
}
impl std::ops::Deref for Version {
    type Target = Device;
    fn deref(&self) -> &Device {
        &self.device
    }
}
impl Version {
    /// The block: `ArcInner<Version>` and the device's walk (H1, M3 E).
    pub(super) fn cost(device: &Device) -> u64 {
        cost::arc::<Self>() + cost::device(device)
    }
}

/// A point of a shared version (levers 2a and 2b): an index, no copy of its
/// `PointSpec`.
#[derive(Debug, Clone)]
pub(super) struct PointRef {
    version: Arc<Version>,
    index: usize,
}
impl PointRef {
    fn new(version: &Arc<Version>, key: &str) -> Option<Self> {
        let index = version.points.iter().position(|p| &*p.key == key)?;
        Some(Self {
            version: version.clone(),
            index,
        })
    }
    pub(super) fn spec(&self) -> &moli_core::PointSpec {
        &self.version.points[self.index]
    }
}

type Versions = BTreeMap<DeviceId, Arc<Version>>;

impl Held<Versions> {
    /// H1/H3: stores `version`, whose slot (and the root when not yet
    /// `rooted`) is already in the container's charge; the replaced
    /// version's block is released by its own last holder. Infallible.
    fn store(&mut self, version: Arc<Version>) {
        self.rooted = true;
        if let Some(old) = self.items.insert(version.id.clone(), version) {
            drop(old);
            self.charge.shrink(cost::slot::<DeviceId, Arc<Version>>());
        }
    }
    fn unstore(&mut self, id: &DeviceId) -> bool {
        let Some(old) = self.items.remove(id) else {
            return false;
        };
        drop(old);
        self.charge.shrink(cost::slot::<DeviceId, Arc<Version>>());
        true
    }
}

#[derive(Debug)]
enum Event {
    Taken,
    Result(Box<Frame>),
    Upsert(Arc<Version>),
    Remove(DeviceId),
    State {
        device: DeviceId,
        key: String,
        value: Value,
        source_ms: u64,
        contact: u64,
        pulse: bool,
        cached: bool,
        schema: PointRef,
    },
    Availability(DeviceId, bool, u64),
}

/// Lever 4 (§ 9.6): the one prepared command, in place in the `Ingress`
/// (`stage` already admits a single one): no table, no node to allocate.
#[derive(Debug, Default)]
struct Slot(Option<(String, Staged)>);
impl Slot {
    fn is_empty(&self) -> bool {
        self.0.is_none()
    }
    fn insert(&mut self, id: String, staged: Staged) {
        self.0 = Some((id, staged));
    }
    fn get(&self, id: &str) -> Option<&Staged> {
        self.0
            .as_ref()
            .filter(|(held, _)| held == id)
            .map(|(_, s)| s)
    }
    fn remove(&mut self, id: &str) -> Option<Staged> {
        self.get(id)?;
        self.0.take().map(|(_, staged)| staged)
    }
    fn clear(&mut self) {
        self.0 = None;
    }
}

#[derive(Debug)]
struct Staged {
    command: CommandRequest,
    answer: oneshot::Receiver<Result<(), CommandError>>,
    exact: oneshot::Sender<Result<(), CommandError>>,
    issue: Arc<crate::driver::NativeIssue>,
}

/// Prepared before any native driver is started. All sources fail closed together.
pub struct Facade {
    wake: Arc<tokio::sync::Notify>,
    sources: BTreeMap<String, source::Source>,
    stop: CancellationToken,
    failed: Arc<AtomicBool>,
    /// R14: the facade's base, released with the facade; common charges
    /// (H17) are its siblings.
    base: budget::Charge,
}
impl std::fmt::Debug for Facade {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Facade")
            .field("sources", &self.sources.keys())
            .finish_non_exhaustive()
    }
}
impl Facade {
    #[cfg(test)]
    pub(crate) fn frames_for_contract_test(&mut self, module: &str) -> Result<Vec<Frame>> {
        let source = self
            .sources
            .get_mut(module)
            .ok_or_else(|| anyhow::anyhow!("unknown test source"))?;
        ensure!(
            source.outgoing.is_empty(),
            "test must collect the previous source batch"
        );
        source.flush()?;
        Ok(source.outgoing.take_all())
    }
    pub fn prepare(hub: &Hub, specs: &[Spec], stop: CancellationToken) -> Result<Self> {
        // ponytail: no configured maxima yet (the owner fixes the tier on
        // measurement): every charge is counted, nothing is refused.
        Self::prepare_in(hub, specs, stop, &budget::BudgetBook::unbounded())
    }
    pub(crate) fn prepare_in(
        hub: &Hub,
        specs: &[Spec],
        stop: CancellationToken,
        book: &Arc<budget::BudgetBook>,
    ) -> Result<Self> {
        ensure!(hub.stats().drivers == 0, "facade must precede drivers");
        let failed = Arc::new(AtomicBool::new(false));
        let wake = Arc::new(tokio::sync::Notify::new());
        let mut entries = BTreeMap::new();
        let mut sources = BTreeMap::new();
        ensure!(
            specs.len() <= budget::MAX_SOURCES,
            "too many facade sources"
        );
        let base = book
            .reserve(budget::Payer::Common, cost::facade_base(specs))
            .map_err(|refusal| refused("R14", &refusal))?;
        for (index, spec) in specs.iter().enumerate() {
            spec.validate()?;
            let id = &spec.module.id;
            ensure!(moli_courtier::identifier(id), "invalid facade identity");
            // R13, before the source's first allocation.
            let fixed = book
                .reserve(
                    budget::Payer::Source(index),
                    cost::source_fixed(spec, index + 1),
                )
                .map_err(|refusal| refused("R13", &refusal))?;
            let input = Arc::new(
                gate::Inbox::charged(book, budget::Payer::Source(index))
                    .map_err(|refusal| refused("R13", &refusal))?,
            );
            let devices = Held::empty(&fixed).map_err(|refusal| refused("R13", &refusal))?;
            let keys = Held::empty(&fixed).map_err(|refusal| refused("R13", &refusal))?;
            let ingress = Arc::new(Ingress {
                running: AtomicBool::new(false),
                contact: AtomicU64::new(0),
                metadata_revision: Arc::new(AtomicU64::new(0)),
                wake: wake.clone(),
                events: input.clone(),
                schema_gate: Mutex::new(gate::Schema::new(
                    &spec.module.id,
                    &spec.module.source_ref,
                )),
                native: Arc::default(),
                registered: AtomicBool::new(false),
                devices: Mutex::new(devices),
                keys: Mutex::new(keys),
                staged: Mutex::default(),
                failed: failed.clone(),
                stop: stop.clone(),
                module: Arc::from(id.as_str()),
                kind: spec.module.kind.len(),
                detail_truncated: Arc::default(),
                fixed,
            });
            ensure!(
                entries
                    .insert(InstanceId::from(id.as_str()), ingress.clone())
                    .is_none(),
                "duplicate facade owner"
            );
            sources.insert(
                id.clone(),
                source::Source::new(spec.clone(), ingress, input)?,
            );
        }
        hub.install_driver_facades(entries)?;
        Ok(Self {
            wake,
            sources,
            stop,
            failed,
            base,
        })
    }
    pub async fn run(self, link: ModuleLink) -> Result<()> {
        actor::run(self, link).await
    }
}

impl Ingress {
    #[cfg(any(test, feature = "facade-contract-test"))]
    pub(crate) fn probe_source(&self) -> Option<String> {
        self.schema_gate.lock().ok()?.probe_source()
    }
    #[cfg(any(test, feature = "facade-contract-test"))]
    pub(crate) fn probe_record(&self, event: impl FnOnce(&str) -> super::probe::Event) {
        if !super::probe::active() {
            return;
        }
        if let Some(source) = self.probe_source() {
            super::probe::record(&source, || event(&source));
        }
    }
    pub(crate) fn running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }
    pub(crate) fn set_running(&self, running: bool) {
        self.running.store(running, Ordering::Release);
    }
    pub(crate) fn stop_observations(&self) {
        self.stop.cancel();
        self.events
            .discard(|event| matches!(event, Event::State { .. }));
        self.wake.notify_one();
    }
    pub(crate) fn fail(&self) {
        self.failed.store(true, Ordering::Release);
        self.stop.cancel();
    }
    fn enqueue(&self, event: Event) -> bool {
        // Results only (`Source::complete`): the frame was built by the work
        // task, whose R10 charge is released when it ends; the queued
        // result is paid again here, before it is queued (H16).
        if let Ok(paid) = self.fixed.sibling(cost::event(&event)) {
            self.enqueue_paid(event, paid)
        } else {
            self.fail();
            false
        }
    }
    fn enqueue_paid(&self, event: Event, paid: budget::Charge) -> bool {
        if self.stop.is_cancelled() {
            return false;
        }
        let gate = if matches!(event, Event::State { .. }) {
            if let Ok(gate) = self.schema_gate.lock() {
                Some(gate)
            } else {
                self.fail();
                return false;
            }
        } else {
            None
        };
        if gate.as_ref().is_some_and(|gate| gate.failed()) {
            tracing::debug!(
                code = "facade_schema_failed",
                "unpresented facade data refused"
            );
            return false;
        }
        let accepted = self.events.push(event, paid);
        if !accepted {
            self.failed.store(true, Ordering::Release);
            self.stop.cancel();
        }
        self.wake.notify_one();
        accepted
    }
    pub(crate) fn bind_schema(&self, epoch: &str, module: &str, source: &str) -> Result<()> {
        self.schema_gate
            .lock()
            .map_err(|_| anyhow::anyhow!("schema gate poisoned"))?
            .bind(epoch, module, source)
    }
    pub(crate) fn schema_level(&self, identity: SchemaIdentity, state: SchemaState) {
        if let Ok(mut gate) = self.schema_gate.lock()
            && gate.notify(identity, state)
        {
            if gate.failed() {
                let discarded = self.events.discard(|e| matches!(e, Event::State { .. }));
                tracing::warn!(
                    ?state,
                    discarded,
                    code = "facade_schema_failed",
                    "unpresented facade data cancelled"
                );
            }
            self.wake.notify_one();
        }
    }
    fn next_contact(&self) -> Option<u64> {
        let mut previous = self.contact.load(Ordering::Acquire);
        loop {
            let Some(next) = previous.checked_add(1) else {
                self.fail();
                return None;
            };
            match self.contact.compare_exchange_weak(
                previous,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Some(next),
                Err(current) => previous = current,
            }
        }
    }
    fn expect_schema(&self, generation: &str, catalogue: u32) {
        if let Ok(mut gate) = self.schema_gate.lock() {
            gate.expect(generation, catalogue);
        }
    }
    fn schema_state(&self, generation: &str, catalogue: u32) -> SchemaState {
        self.schema_gate
            .lock()
            .map_or(SchemaState::Terminal, |gate| {
                gate.state(generation, catalogue)
            })
    }
    pub(crate) fn register(&self) -> Option<crate::driver::Commands> {
        (!self.registered.swap(true, Ordering::AcqRel))
            .then(|| crate::driver::Commands::Slot(self.native.clone()))
    }
    pub(crate) fn upsert(&self, device: Device) {
        let Ok(mut devices) = self.devices.lock() else {
            self.stop.cancel();
            return;
        };
        if devices.get(&device.id).is_some_and(|v| v.device == device) {
            return;
        }
        if devices.len() >= moli_modules::wire::MAX_DEVICES && !devices.contains_key(&device.id) {
            self.failed.store(true, Ordering::Release);
            self.stop.cancel();
            return;
        }
        // R1, before the version's block and the new revision: H1 (the
        // shared version and its slot, the root on first use) and H2 (the
        // event, with the slot it takes in the source's table, H3). The
        // version is shared, not copied (variante allégée).
        let block = Version::cost(&device);
        let slot = cost::slot::<DeviceId, Arc<Version>>()
            + if devices.rooted {
                0
            } else {
                cost::root::<DeviceId, Arc<Version>>()
            };
        let event = cost::upsert();
        let Ok(mut paid) = devices.charge.sibling(block + slot + event) else {
            // ponytail: the incident cell (§ 3.4, lot 2) isolates the source;
            // until then a refusal fails the facade like a full queue.
            self.fail();
            return;
        };
        let queued = paid.split(event);
        let charge = paid.split(block);
        self.metadata_revision.fetch_add(1, Ordering::AcqRel);
        let version = Arc::new(Version {
            device,
            _charge: charge,
        });
        devices.charge.absorb(paid);
        devices.store(version.clone());
        self.enqueue_paid(Event::Upsert(version), queued);
    }
    pub(crate) fn remove(&self, id: &DeviceId) {
        // R2: the event and its id, before any mutation.
        let Ok(paid) = self.fixed.sibling(cost::arc_str(id.as_str().len())) else {
            self.fail();
            return;
        };
        if let Ok(mut devices) = self.devices.lock()
            && devices.unstore(id)
        {
            self.metadata_revision.fetch_add(1, Ordering::AcqRel);
        }
        self.enqueue_paid(Event::Remove(id.clone()), paid);
    }
    pub(crate) fn devices(&self) -> Vec<DeviceId> {
        self.devices
            .lock()
            .map(|d| d.keys().cloned().collect())
            .unwrap_or_default()
    }
    pub(crate) fn state(&self, device: &DeviceId, key: &str, value: Value, pulse: bool) {
        if moli_core::privacy::code_property(key) || moli_core::privacy::private_value(&value) {
            return;
        }
        let Some((schema, revision, paid)) = self.state_paid(device, key, &value) else {
            return;
        };
        #[cfg(not(any(test, feature = "facade-contract-test")))]
        let _ = revision;
        let Some(contact) = self.next_contact() else {
            return;
        };
        let source_ms = moli_core::now_ms();
        #[cfg(any(test, feature = "facade-contract-test"))]
        self.probe_record(|source| {
            super::probe::Event::Presented(Box::new(super::probe::Presentation {
                source: source.into(),
                call: super::probe::current_call(source),
                module: device.instance().to_string(),
                device: device.clone(),
                key: key.into(),
                value: value.clone(),
                schema: schema.spec().clone(),
                revision,
                contact,
                source_ms,
                cached: false,
                pulse,
            }))
        });
        let accepted = self.enqueue_paid(
            Event::State {
                contact,
                device: device.clone(),
                key: key.into(),
                value,
                pulse,
                cached: false,
                schema,
                source_ms,
            },
            paid,
        );
        #[cfg(any(test, feature = "facade-contract-test"))]
        self.probe_record(|source| super::probe::Event::Enqueued {
            source: source.into(),
            contact,
            accepted,
        });
        #[cfg(not(any(test, feature = "facade-contract-test")))]
        let _ = accepted;
    }
    pub(crate) fn contains(&self, device: &DeviceId) -> bool {
        self.devices.lock().is_ok_and(|d| d.contains_key(device))
    }
    pub(crate) fn restore(&self, device: &DeviceId, key: &str, sample: moli_core::Sample) {
        let Some((schema, revision, paid)) = self.state_paid(device, key, &sample.value) else {
            return;
        };
        #[cfg(not(any(test, feature = "facade-contract-test")))]
        let _ = revision;
        let Some(contact) = self.next_contact() else {
            return;
        };
        #[cfg(any(test, feature = "facade-contract-test"))]
        self.probe_record(|source| {
            super::probe::Event::Presented(Box::new(super::probe::Presentation {
                source: source.into(),
                call: None,
                module: device.instance().to_string(),
                device: device.clone(),
                key: key.into(),
                value: sample.value.clone(),
                schema: schema.spec().clone(),
                revision,
                contact,
                source_ms: sample.ts,
                cached: true,
                pulse: false,
            }))
        });
        let accepted = self.enqueue_paid(
            Event::State {
                contact,
                device: device.clone(),
                key: key.into(),
                value: sample.value,
                source_ms: sample.ts,
                pulse: false,
                cached: true,
                schema,
            },
            paid,
        );
        #[cfg(any(test, feature = "facade-contract-test"))]
        self.probe_record(|source| super::probe::Event::Enqueued {
            source: source.into(),
            contact,
            accepted,
        });
        #[cfg(not(any(test, feature = "facade-contract-test")))]
        let _ = accepted;
    }
    /// R3: the event's content (H5) is paid before the copies of the key and
    /// the device id; the schema is the shared version's point (lever 2a).
    /// `None` when the point is unknown, or refused (ponytail: fails closed
    /// until the incident cell of lot 2 isolates the source).
    fn state_paid(
        &self,
        device: &DeviceId,
        key: &str,
        value: &Value,
    ) -> Option<(PointRef, u64, budget::Charge)> {
        let devices = self.devices.lock().ok()?;
        let schema = PointRef::new(devices.get(device)?, key)?;
        // Lever 2a: the schema is the shared version's point, not a copy.
        let cost =
            cost::arc_str(device.as_str().len()) + cost::bytes(key.len()) + cost::value(value);
        let Ok(paid) = self.fixed.sibling(cost) else {
            drop(devices);
            self.fail();
            return None;
        };
        Some((schema, self.metadata_revision.load(Ordering::Acquire), paid))
    }
    pub(crate) fn availability(&self, device: &DeviceId, online: bool) {
        // R3: the event and its id, before the copy.
        let Ok(paid) = self.fixed.sibling(cost::arc_str(device.as_str().len())) else {
            self.fail();
            return;
        };
        if let Some(contact) = self.next_contact() {
            self.enqueue_paid(Event::Availability(device.clone(), online, contact), paid);
        }
    }
    pub(crate) fn offline(&self) {
        self.set_running(false);
        for device in self.devices() {
            self.availability(&device, false);
        }
    }
    pub(crate) fn point(&self, device: &DeviceId, native: &str) -> Option<PointId> {
        let mut keys = self.keys.lock().ok()?;
        Some(PointId::new(device, &keys.encode(device, native).ok()?))
    }
    pub(crate) fn native_keys(&self, device: &DeviceId) -> Vec<Arc<str>> {
        self.devices
            .lock()
            .ok()
            .and_then(|d| {
                d.get(device)
                    .map(|d| d.points.iter().map(|p| p.key.clone()).collect())
            })
            .unwrap_or_default()
    }
    pub(crate) fn native_key(&self, device: &DeviceId, wire: &str) -> Arc<str> {
        self.keys
            .lock()
            .ok()
            .and_then(|keys| {
                keys.get(device)
                    .and_then(|keys| keys.decode(wire))
                    .map(Arc::from)
            })
            .unwrap_or_else(|| Arc::from(wire))
    }
    fn command_device(&self, original: &CommandRequest, id: &DeviceId) -> Result<(Device, u64)> {
        let (device, revision) = {
            let devices = self
                .devices
                .lock()
                .map_err(|_| anyhow::anyhow!("devices poisoned"))?;
            (
                devices
                    .get(id)
                    .map(|version| version.device.clone())
                    .ok_or_else(|| anyhow::anyhow!("absent native device"))?,
                self.metadata_revision.load(Ordering::Acquire),
            )
        };
        let mut public = device.clone();
        public
            .points
            .retain(|point| !moli_core::privacy::code_property(&point.key));
        for point in &mut public.points {
            point.key = self
                .point(id, &point.key)
                .and_then(|point| point.split().map(|(_, key)| Arc::<str>::from(key)))
                .ok_or_else(|| anyhow::anyhow!("native key mapping missing"))?;
        }
        ensure!(public == *original.device, "native catalogue not admitted");
        Ok((device, revision))
    }
    pub(crate) fn stage(
        &self,
        id: &str,
        original: &CommandRequest,
    ) -> Result<oneshot::Receiver<Result<(), CommandError>>> {
        ensure!(self.running(), "native source is not ready");
        // R10, before any allocation of the operation; returned on refusal
        // with the generic staging refusal, the command never reaches the
        // driver. Each early return releases it after the transients drop.
        let paid = self.stage_paid(id, original)?;
        let (device, key) = original
            .point
            .split()
            .ok_or_else(|| anyhow::anyhow!("invalid facade command"))?;
        let native_key = self
            .keys
            .lock()
            .map_err(|_| anyhow::anyhow!("keys poisoned"))?
            .get(&device)
            .and_then(|keys| keys.decode(key))
            .ok_or_else(|| anyhow::anyhow!("unknown native key"))?
            .to_owned();
        let (device, revision) = self.command_device(original, &device)?;
        let current_revision = self.metadata_revision.clone();
        let policy = original.permit.clone();
        let wire_point = original.point.clone();
        let stop = self.stop.clone();
        let target = PointId::new(&device.id, &native_key);
        let scope = target.clone();
        let (reply, answer) = oneshot::channel();
        let (exact, result) = oneshot::channel();
        let issue = Arc::new(
            crate::driver::NativeIssue::bounded(crate::driver::detail::Detail {
                limit: DETAIL_RESERVE,
                command: crate::driver::detail::Nonce::new(id)
                    .ok_or_else(|| anyhow::anyhow!("invalid command nonce"))?,
                module: self.module.clone(),
                truncated: self.detail_truncated.clone(),
            })
            .with_charge(paid),
        );
        let command = CommandRequest {
            point: target,
            device: Arc::new(device),
            key: native_key.into(),
            value: original.value.clone(),
            deadline: original.deadline,
            metadata: original.metadata.clone(),
            permit: Some(crate::CommandPermit::new(move |point| {
                *point == scope
                    && current_revision.load(Ordering::Acquire) == revision
                    && !stop.is_cancelled()
                    && policy
                        .as_ref()
                        .is_none_or(|permit| permit.allows(&wire_point))
            })),
            reply: crate::driver::CommandResponse::tracked(reply, issue.clone(), original.deadline),
            claim: original.claim.clone(),
        };
        let mut staged = self
            .staged
            .lock()
            .map_err(|_| anyhow::anyhow!("staging poisoned"))?;
        ensure!(staged.is_empty(), "native command credit busy");
        staged.insert(
            id.into(),
            Staged {
                command,
                answer,
                exact,
                issue,
            },
        );
        Ok(result)
    }
    /// R10: reserves what `stage` will hold, from the native device and key
    /// found without copying.
    fn stage_paid(&self, id: &str, original: &CommandRequest) -> Result<budget::Charge> {
        let walk = self
            .devices
            .lock()
            .map_err(|_| anyhow::anyhow!("devices poisoned"))?
            .get(&original.device.id)
            .map(|version| cost::device(version))
            .ok_or_else(|| anyhow::anyhow!("absent native device"))?;
        let wire = original
            .point
            .as_str()
            .rsplit_once('/')
            .map_or("", |(_, key)| key);
        let native = self
            .keys
            .lock()
            .map_err(|_| anyhow::anyhow!("keys poisoned"))?
            .get(&original.device.id)
            .and_then(|keys| keys.decode(wire))
            .map(str::len)
            .ok_or_else(|| anyhow::anyhow!("unknown native key"))?;
        self.fixed
            .sibling(self.stage_cost(id, original, walk, native))
            .map_err(|refusal| refused("R10", &refusal))
    }
    /// R10 (H12, H14, H15, H16, T4, T5): what one prepared command holds.
    fn stage_cost(&self, id: &str, original: &CommandRequest, walk: u64, native: usize) -> u64 {
        use cost::{arc, arc_str, bytes};
        use std::mem::size_of;
        let device = original.device.id.as_str().len();
        let metadata = &original.metadata;
        let metadata = metadata.actor.as_ref().map_or(0, String::capacity)
            + metadata.correlation.as_ref().map_or(0, String::capacity)
            + metadata.request_id.as_ref().map_or(0, |r| r.client().len());
        // The permit's closure captures, laid out as their tuple.
        let permit = size_of::<(
            PointId,
            Arc<AtomicU64>,
            u64,
            CancellationToken,
            Option<crate::CommandPermit>,
            PointId,
        )>();
        let result = id.len() + self.module.len() + cost::GENERATION;
        [
            // H12: the staged id (lever 4: the slot is in place, no node),
            // the split device id, the native key's copy and `Arc<str>`, the
            // target point, the Hub's wire point retained by the permit.
            bytes(id.len()),
            arc_str(device),
            bytes(native) + arc_str(native),
            arc_str(device + 1 + native),
            arc_str(original.point.as_str().len()),
            // The native copy in its `Arc`, and the public copy compared.
            arc::<Device>() + 2 * walk,
            bytes(metadata),
            bytes(cost::round8(2 * size_of::<usize>() + permit)),
            arc::<crate::driver::CommandResponse>(),
            2 * cost::ONESHOT,
            arc::<crate::driver::NativeIssue>() + arc::<AtomicBool>(),
            // H14 and T4: the work task's cell and the strings it clones.
            cost::JOIN_SPAWN + bytes(self.kind + result),
            // H16: the boxed `Frame::Result` queued back; T5: its publication.
            bytes(cost::round8(size_of::<Frame>()) + result),
            bytes(cost::MAX_PACKET + "moli/v1/res/".len() + self.module.len()),
            // § 7: the error text the command may keep (r).
            bytes(DETAIL_RESERVE),
        ]
        .iter()
        .fold(0, |sum, cost| sum.saturating_add(*cost))
    }
    // ponytail: read by tests until the N3 incident cell exposes it.
    #[cfg(test)]
    pub(crate) fn detail_truncated(&self) -> u64 {
        self.detail_truncated.load(Ordering::Relaxed)
    }
    pub(crate) fn unstage(&self, id: &str) {
        if let Ok(mut staged) = self.staged.lock() {
            staged.remove(id);
        }
    }
    pub(crate) fn pending_issue(&self, id: &str) -> Option<Arc<crate::driver::NativeIssue>> {
        self.staged
            .lock()
            .ok()?
            .get(id)
            .map(|staged| staged.issue.clone())
    }
}

#[cfg(test)]
impl Facade {
    pub(crate) fn cache_read_test_ready(&self, module: &str) -> bool {
        self.sources.get(module).is_some_and(|source| {
            source
                .ingress
                .schema_state(&source.generation, source.catalogue)
                == SchemaState::Ready
        })
    }
    pub(crate) fn cache_read_test_resync(&mut self, request: Frame) -> Result<Vec<Frame>> {
        let Frame::Resync {
            module,
            generation,
            id,
            describe,
            expires_ms,
            ..
        } = request
        else {
            anyhow::bail!("expected actual Resync control")
        };
        let source = self
            .sources
            .get_mut(&module)
            .ok_or_else(|| anyhow::anyhow!("missing source"))?;
        ensure!(
            source.generation == generation && moli_core::now_ms() < expires_ms,
            "expired or obsolete control"
        );
        ensure!(
            source.outgoing.is_empty(),
            "previous batch must be collected"
        );
        source.resync(id, describe)?;
        Ok(source.outgoing.take_all())
    }
}

/// A plan refused before any driver: the diagnostic names the reservation
/// point and the established costs, never a raised bound (R13, R14).
fn refused(point: &str, refusal: &budget::Refusal) -> anyhow::Error {
    anyhow::anyhow!(
        "facade budget refused at {point}: {:?}, cost {} bytes, {} free locally, {} free in the installation",
        refusal.cause,
        refusal.cost,
        refusal.local_free,
        refusal.global_free
    )
}
