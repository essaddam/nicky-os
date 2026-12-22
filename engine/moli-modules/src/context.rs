//! Fixture observations and single-use encoding; command outcomes never update state.
use crate::{
    adapter::{Adapter, Command},
    catalogue::{CatalogRef, Choice, Pool},
    plan::Module,
    services::Services,
    wire::{self, Description, Frame, Issue},
};
use anyhow::{Context as _, Result, ensure};
use moli_core::{Device, EnumCodes, Kind, PointId, Value, now_ms, validate};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::{Duration, Instant},
};
struct CachedObservation {
    value: Value,
    source_ms: u64,
    contact: u64,
}

pub struct ModuleContext {
    pub spec: Module,
    pub generation: String,
    devices: Vec<Device>,
    adapter: Arc<dyn Adapter>,
    services: Services,
    catalogue: u32,
    in_flight: BTreeMap<String, Command>,
    observed: BTreeMap<PointId, CachedObservation>,
    source_revisions: BTreeMap<PointId, u64>,
    contact: u64,
    health: crate::health::Health,
    pool: Pool,
    enums: BTreeMap<PointId, CatalogRef>,
    sequence: u64,
    used: BTreeSet<String>,
    revoked: BTreeMap<String, u64>,
    started: Instant,
    wall_started: u64,
    pub encoded: u64,
}
impl std::fmt::Debug for ModuleContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModuleContext")
            .field("id", &self.spec.id)
            .field("encoded", &self.encoded)
            .finish_non_exhaustive()
    }
}
impl ModuleContext {
    #[cfg(feature = "fixtures")]
    pub fn new(spec: Module, generation: String) -> Result<Self> {
        let services = Services::unavailable(&spec.id);
        crate::fixtures::registry()?.create(spec, generation, services)
    }
    pub fn with_adapter(
        spec: Module,
        generation: String,
        mut adapter: Box<dyn Adapter>,
        services: Services,
    ) -> Result<Self> {
        ensure!(
            spec.enabled
                && moli_courtier::identifier(&generation)
                && moli_courtier::identifier(&spec.id)
                && moli_courtier::identifier(&spec.kind)
                && moli_courtier::identifier(&spec.source_ref)
                && spec.id == services.module(),
            "inactive/invalid module"
        );
        let mut devices = adapter.take_description();
        Self::validate_description(&spec.id, &devices)?;
        let mut pool = Pool::default();
        let enums =
            Self::encode_enums(&mut devices, &mut pool, &BTreeMap::new(), adapter.as_ref())?;
        let health = adapter.health().resolve(&devices)?;
        Ok(Self {
            spec,
            generation,
            devices,
            adapter: Arc::from(adapter),
            services,
            catalogue: 1,
            in_flight: BTreeMap::new(),
            observed: BTreeMap::new(),
            source_revisions: BTreeMap::new(),
            contact: 0,
            health,
            pool,
            enums,
            sequence: 0,
            used: BTreeSet::new(),
            revoked: BTreeMap::new(),
            started: Instant::now(),
            wall_started: now_ms(),
            encoded: 0,
        })
    }
    fn encode_enums(
        devices: &mut [Device],
        pool: &mut Pool,
        previous: &BTreeMap<PointId, CatalogRef>,
        adapter: &dyn Adapter,
    ) -> Result<BTreeMap<PointId, CatalogRef>> {
        let mut enums = BTreeMap::new();
        let mut count = 0;
        for device in devices {
            for point in &mut device.points {
                count += 1;
                ensure!(count <= wire::MAX_POINTS, "point bound");
                if let Kind::Enum { values } = &point.kind {
                    let key = PointId::new(&device.id, &point.key);
                    let choices = values
                        .iter()
                        .map(|v| Choice {
                            native: v.to_string(),
                            label: adapter.enum_label(&key, v),
                        })
                        .collect::<Vec<_>>();
                    let reference = pool.update(previous.get(&key).copied(), &choices)?;
                    let mut codes = EnumCodes::empty();
                    for code in pool
                        .active_codes(reference)
                        .context("catalogue unavailable")?
                    {
                        codes.insert(code);
                    }
                    point.kind = Kind::EnumCode {
                        catalogue: reference.id,
                        version: reference.version,
                        codes,
                    };
                    enums.insert(key, reference);
                } else if let Kind::EnumCode {
                    catalogue,
                    version,
                    codes,
                } = &point.kind
                {
                    let key = PointId::new(&device.id, &point.key);
                    let reference = previous
                        .get(&key)
                        .context("unknown encoded enum reference")?;
                    ensure!(
                        reference.id == *catalogue
                            && reference.version == *version
                            && pool
                                .active_codes(*reference)
                                .is_some_and(|active| active.into_iter().eq(codes.iter())),
                        "encoded enum mismatch"
                    );
                    enums.insert(key, *reference);
                }
            }
        }
        pool.retain_refs(enums.values().copied());
        Ok(enums)
    }
    pub fn description(&self) -> Result<Description> {
        Ok(Description {
            health: self.health.clone(),
            devices: self.devices.clone(),
            catalogues: self
                .enums
                .values()
                .copied()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .filter_map(|r| self.pool.descriptor(r))
                .collect(),
        })
    }
    pub fn declarations(&self) -> Result<Vec<Frame>> {
        let bytes = serde_json::to_vec(&self.description()?)?;
        ensure!(bytes.len() <= wire::MAX_COLD, "description bound");
        let total = u16::try_from(bytes.len().div_ceil(wire::CHUNK))?;
        bytes
            .chunks(wire::CHUNK)
            .enumerate()
            .map(|(i, chunk)| {
                Ok(Frame::Describe {
                    v: 1,
                    module: self.spec.id.clone(),
                    generation: self.generation.clone(),
                    catalogue: self.catalogue,
                    index: u16::try_from(i)?,
                    total,
                    bytes: chunk.to_vec(),
                })
            })
            .collect()
    }
    fn point(&self, id: &PointId) -> Option<&moli_core::PointSpec> {
        let (device, key) = id.split()?;
        self.devices.iter().find(|d| d.id == device)?.point(key)
    }
    pub(crate) fn begin_poll(&self, step: u64) -> crate::BoxFuture<'static, Result<Poll>> {
        let adapter = self.adapter.clone();
        let generation = self.generation.clone();
        Box::pin(async move {
            tokio::time::timeout(Duration::from_secs(1), async {
                let description = adapter.description_update().await?;
                let observations = adapter.observe(step).await?;
                Ok(Poll {
                    generation,
                    description,
                    observations,
                    source_ms: now_ms(),
                })
            })
            .await?
        })
    }
    pub(crate) fn apply_poll(&mut self, poll: Poll) -> Result<Vec<Frame>> {
        ensure!(
            poll.generation == self.generation,
            "poll crossed catalogue generation"
        );
        let mut frames = if let Some(devices) = poll.description {
            self.replace_description(devices)?
        } else {
            Vec::new()
        };
        frames.extend(self.encode_observations(poll.observations, poll.source_ms)?);
        Ok(frames)
    }
    pub fn has_admitted(&self, id: &str) -> bool {
        self.used.contains(id)
    }
    pub async fn refresh_description(&mut self) -> Result<Vec<Frame>> {
        if let Some(devices) =
            tokio::time::timeout(Duration::from_secs(1), self.adapter.description_update())
                .await??
        {
            self.replace_description(devices)
        } else {
            Ok(Vec::new())
        }
    }
    pub async fn observations(&mut self, step: u64) -> Result<Vec<Frame>> {
        let observations =
            tokio::time::timeout(Duration::from_secs(1), self.adapter.observe(step)).await??;
        self.encode_observations(observations, now_ms())
    }
    fn encode_observations(
        &mut self,
        observations: Vec<crate::Observation>,
        source_ms: u64,
    ) -> Result<Vec<Frame>> {
        ensure!(
            observations.len() <= wire::MAX_POINTS,
            "observation batch bound"
        );
        let mut frames = Vec::new();
        for observation in observations {
            let mut source_ms = source_ms;
            let spec = self.point(&observation.point).context("undeclared point")?;
            ensure!(spec.access.read, "command-only observation");
            let mut value = if let Some(reference) = self.enums.get(&observation.point) {
                match &observation.value {
                    Value::Text(native) => self
                        .pool
                        .encode(*reference, native)
                        .map_or(Value::Null, Value::EnumCode),
                    _ => Value::Null,
                }
            } else if observation.value == Value::Null {
                Value::Null
            } else {
                validate(&spec.kind, &observation.value)?
            };
            let occurrence = spec.kind.is_occurrence();
            let revision = observation.revision;
            let (contact, cached) = if revision.is_some_and(|revision| {
                self.source_revisions.get(&observation.point) == Some(&revision)
            }) && let Some(cached) =
                self.observed.get(&observation.point)
            {
                value = cached.value.clone();
                source_ms = cached.source_ms;
                (cached.contact, true)
            } else {
                (self.next_contact()?, false)
            };
            if let Some(revision) = revision {
                self.source_revisions
                    .insert(observation.point.clone(), revision);
            }
            if !occurrence {
                self.observed.insert(
                    observation.point.clone(),
                    CachedObservation {
                        value: value.clone(),
                        source_ms,
                        contact,
                    },
                );
            }
            self.sequence = self.sequence.checked_add(1).context("sequence exhausted")?;
            let frame = Frame::Observe {
                v: 1,
                module: self.spec.id.clone(),
                generation: self.generation.clone(),
                catalogue: self.catalogue,
                sequence: self.sequence,
                point: observation.point,
                value,
                source_ms,
                contact,
                cached,
                pulse: false,
            };
            frames.push(if occurrence {
                let Frame::Observe {
                    v,
                    module,
                    generation,
                    catalogue,
                    sequence,
                    point,
                    value,
                    source_ms,
                    ..
                } = frame
                else {
                    unreachable!()
                };
                Frame::Occur {
                    v,
                    module,
                    generation,
                    catalogue,
                    sequence,
                    point,
                    value,
                    source_ms,
                }
            } else {
                frame
            });
        }
        Ok(frames)
    }
    fn effective_now(&self) -> u64 {
        now_ms().max(
            self.wall_started.saturating_add(
                u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX),
            ),
        )
    }
    /// One generation has at most128 admitted/revoked IDs; exhaustion closes
    /// command admission rather than evicting a replay fence.
    pub async fn accept(&mut self, frame: Frame) -> Result<Option<Frame>> {
        match self.prepare(frame)? {
            Some(execution) => {
                let reply = execution.run().await;
                if let Frame::Result { id, .. } = &reply {
                    self.finish(id);
                }
                Ok(Some(reply))
            }
            None => Ok(None),
        }
    }
    /// Admission is synchronous, so the host keeps consuming cancellations while
    /// the owned execution future acquires its result. One physical order in flight.
    pub fn rejection_issue(&self, frame: &Frame) -> Issue {
        if let Frame::Command {
            module,
            generation,
            id,
            expires_ms,
            ..
        } = frame
            && module == &self.spec.id
            && generation == &self.generation
            && (*expires_ms <= self.effective_now()
                || self.revoked.contains_key(id)
                || !self.in_flight.is_empty()
                || self.used.len() + self.revoked.len() >= 128)
        {
            return Issue::NotSent;
        }
        Issue::Refused
    }
    pub fn prepare(&mut self, frame: Frame) -> Result<Option<Execution>> {
        let (module, generation, id, expires_ms) = match &frame {
            Frame::Command {
                module,
                generation,
                id,
                expires_ms,
                ..
            }
            | Frame::Cancel {
                module,
                generation,
                id,
                expires_ms,
                ..
            } => (module.clone(), generation.clone(), id.clone(), *expires_ms),
            _ => return Err(anyhow::anyhow!("not an order")),
        };
        ensure!(
            module == self.spec.id
                && generation == self.generation
                && moli_courtier::identifier(&id),
            "order identity refused"
        );
        if let Frame::Cancel { .. } = &frame {
            ensure!(
                self.revoked.contains_key(&id) || self.revoked.len() + self.used.len() < 128,
                "revocation bound"
            );
            if let Some(command) = self.in_flight.get(&id) {
                command.cancel();
            }
            self.revoked.insert(id.clone(), expires_ms);
            return Ok(None);
        }
        ensure!(
            !self.revoked.contains_key(&id)
                && !self.used.contains(&id)
                && self.used.len() + self.revoked.len() < 128,
            "revoked/duplicate/order bound"
        );
        let now = self.effective_now();
        ensure!(
            expires_ms > now && expires_ms.saturating_sub(now) <= 5000,
            "expired order"
        );
        let Frame::Command {
            catalogue,
            point,
            value,
            ..
        } = frame
        else {
            unreachable!()
        };
        ensure!(catalogue == self.catalogue, "catalogue mismatch");
        ensure!(self.in_flight.is_empty(), "module order in flight");
        let spec = self.point(&point).context("unknown point")?;
        ensure!(spec.access.write, "read-only point");
        let value = validate(&spec.kind, &value)?;
        let native = if let Value::EnumCode(code) = value {
            let reference = *self.enums.get(&point).context("enum reference absent")?;
            Value::Text(
                self.pool
                    .decode(reference, code)
                    .context("unknown code")?
                    .into(),
            )
        } else {
            value
        };
        // No await separates the final deadline/revocation checks and the
        // synchronous fixture encoder. This is not a physical send permit.
        ensure!(self.effective_now() < expires_ms, "expired before encoding");
        self.used.insert(id.clone());
        let command = Command::new(
            id.clone(),
            point,
            native,
            Instant::now() + Duration::from_millis(expires_ms.saturating_sub(self.effective_now())),
            expires_ms,
        );
        self.in_flight.insert(id.clone(), command.clone());
        self.encoded += 1;
        Ok(Some(Execution {
            module: self.spec.id.clone(),
            generation: self.generation.clone(),
            id,
            adapter: self.adapter.clone(),
            services: self.services.clone(),
            command,
        }))
    }
    fn validate_description(module: &str, devices: &[Device]) -> Result<()> {
        ensure!(
            devices.len() <= wire::MAX_DEVICES
                && devices.iter().map(|d| d.points.len()).sum::<usize>() <= wire::MAX_POINTS,
            "description scope bound"
        );
        let mut points = BTreeSet::new();
        let mut identities = BTreeSet::new();
        for device in devices {
            ensure!(
                device.instance.as_str() == module
                    && device.id.as_str().starts_with(&format!("{module}:"))
                    && identities.insert(device.id.clone()),
                "foreign/duplicate device"
            );
            for point in &device.points {
                ensure!(
                    wire::point_key(&point.key)
                        && !moli_core::privacy::code_property(&point.key)
                        && points.insert(PointId::new(&device.id, &point.key)),
                    "invalid/private/duplicate point"
                );
            }
        }
        ensure!(
            serde_json::to_vec(devices)?.len() <= wire::MAX_COLD,
            "description byte bound"
        );
        Ok(())
    }
    pub fn cancel_pending(&self) {
        for command in self.in_flight.values() {
            command.cancel();
        }
    }
    pub fn finish(&mut self, id: &str) {
        self.in_flight.remove(id);
    }
    /// Explicit live handover, not a source failure. Caller publishes this batch
    /// contiguously. Previous generation commands can never address the new model.
    pub fn replace_description(&mut self, mut devices: Vec<Device>) -> Result<Vec<Frame>> {
        Self::validate_description(&self.spec.id, &devices)?;
        let mut pool = self.pool.clone();
        let enums =
            Self::encode_enums(&mut devices, &mut pool, &self.enums, self.adapter.as_ref())?;
        let health = self.adapter.health().resolve(&devices)?;
        let description = Description {
            health: health.clone(),
            devices: devices.clone(),
            catalogues: enums
                .values()
                .copied()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .filter_map(|r| pool.descriptor(r))
                .collect(),
        };
        ensure!(
            serde_json::to_vec(&description)?.len() <= wire::MAX_COLD,
            "description byte bound"
        );
        ensure!(self.catalogue < 129, "generation renewal bound");
        let catalogue = self
            .catalogue
            .checked_add(1)
            .context("catalogue exhausted")?;
        let next_generation = wire::nonce()?;
        let replace = Frame::Replace {
            v: 1,
            module: self.spec.id.clone(),
            generation: self.generation.clone(),
            next_generation: next_generation.clone(),
            catalogue,
        };
        for command in self.in_flight.values() {
            command.cancel();
        }
        self.catalogue = catalogue;
        self.generation = next_generation;
        self.devices = devices;
        self.health = health;
        self.contact = 0;
        self.source_revisions.clear();
        self.observed.clear();
        self.pool = pool;
        self.enums = enums;
        self.sequence = 0;
        self.used.clear();
        self.revoked.clear();
        let mut frames = vec![replace];
        frames.extend(self.declarations()?);
        Ok(frames)
    }
    pub async fn resynchronize(
        &mut self,
        id: String,
        describe: bool,
        expires_ms: u64,
    ) -> Result<Vec<Frame>> {
        ensure!(
            self.effective_now() < expires_ms,
            "expired resynchronization"
        );
        let mut frames = if describe {
            self.declarations()?
        } else {
            Vec::new()
        };
        let first = self.sequence.checked_add(1).context("sequence exhausted")?;
        // Rebuilding state must never consume an upstream event stream. Keep
        // the source timestamp: re-serving a value is not a physical reread.
        tokio::task::yield_now().await;
        for (point, cached) in &self.observed {
            self.sequence = self.sequence.checked_add(1).context("sequence exhausted")?;
            frames.push(Frame::Observe {
                v: 1,
                module: self.spec.id.clone(),
                generation: self.generation.clone(),
                catalogue: self.catalogue,
                sequence: self.sequence,
                point: point.clone(),
                value: cached.value.clone(),
                source_ms: cached.source_ms,
                contact: cached.contact,
                cached: true,
                pulse: false,
            });
        }
        ensure!(
            self.effective_now() < expires_ms,
            "expired resynchronization"
        );
        frames.push(Frame::Synced {
            v: 1,
            module: self.spec.id.clone(),
            generation: self.generation.clone(),
            id,
            first,
            last: self.sequence,
        });
        Ok(frames)
    }
    fn next_contact(&mut self) -> Result<u64> {
        self.contact = self.contact.checked_add(1).context("contact exhausted")?;
        Ok(self.contact)
    }
    pub fn heartbeat_period(&self) -> Duration {
        Duration::from_millis(self.health.heartbeat_ms)
    }
    /// Only call after a real, fresh contact. Polling a provider cache is not one.
    pub fn confirm_points(&mut self, points: &[PointId]) -> Result<Frame> {
        ensure!(points.len() <= 16, "contact batch bound");
        let unique = points.iter().collect::<BTreeSet<_>>();
        ensure!(
            unique.len() == points.len()
                && points.iter().all(|point| self
                    .point(point)
                    .is_some_and(|spec| spec.access.read && !spec.kind.is_occurrence())),
            "invalid contact points"
        );
        let mut contacts = Vec::new();
        for point in points {
            let contact = self.next_contact()?;
            if let Some(cached) = self.observed.get_mut(point) {
                cached.contact = contact;
            }
            contacts.push(wire::Contact {
                point: point.clone(),
                contact,
            });
        }
        let mut frame = self.seen();
        if let Frame::Seen { points, .. } = &mut frame {
            *points = contacts;
        }
        frame.encode()?;
        Ok(frame)
    }
    pub fn seen(&self) -> Frame {
        Frame::Seen {
            v: 1,
            module: self.spec.id.clone(),
            generation: self.generation.clone(),
            sequence: self.sequence,
            points: Vec::new(),
        }
    }
}
/// Owned execution survives caller cancellation; never retried by the kit.
pub struct Execution {
    module: String,
    generation: String,
    id: String,
    adapter: Arc<dyn Adapter>,
    services: Services,
    command: Command,
}
impl Execution {
    pub async fn run(self) -> Frame {
        // The response deadline closes admission and bounds what the Hub tells
        // the caller. It does not drop an already emitted transport future.
        // Adapters must bound their own I/O; this owned task is harvested even
        // when acquisition finishes after the caller's response deadline.
        let outcome = self
            .adapter
            .execute(self.command.clone(), &self.services)
            .await;
        let status = match outcome {
            Ok(issue)
                if (self.command.emitted() && issue.sent() != Some(false))
                    || (!self.command.emitted() && issue.sent() != Some(true)) =>
            {
                issue
            }
            _ if self.command.emitted() => Issue::Uncertain,
            _ => Issue::NotSent,
        };
        Frame::Result {
            v: 1,
            module: self.module,
            generation: self.generation,
            id: self.id,
            status,
        }
    }
}

impl std::fmt::Debug for Execution {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Execution")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

pub(crate) struct Poll {
    generation: String,
    description: Option<Vec<Device>>,
    observations: Vec<crate::Observation>,
    source_ms: u64,
}
