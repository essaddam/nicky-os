//! Fixture observations and single-use encoding; command outcomes never update state.
use crate::{
    catalogue::{CatalogRef, Choice, Pool},
    fixtures::adapter::Adapter,
    plan::Module,
    wire::{self, Description, Frame, Issue},
};
use anyhow::{Context as _, Result, ensure};
use moli_core::{Device, EnumCodes, InstanceId, Kind, PointId, Value, now_ms, validate};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Instant,
};
pub struct ModuleContext {
    pub spec: Module,
    pub generation: String,
    devices: Vec<Device>,
    adapter: Box<dyn Adapter>,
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
    pub fn new(spec: Module, generation: String) -> Result<Self> {
        ensure!(
            spec.enabled && moli_courtier::identifier(&generation),
            "inactive/invalid module"
        );
        let mut adapter = crate::fixtures::ariston::ariston(&InstanceId::from(spec.id.as_str()))?;
        let mut devices = adapter.take_description();
        ensure!(devices.len() <= 8, "device bound");
        let mut pool = Pool::default();
        let mut enums = BTreeMap::new();
        let mut count = 0;
        for device in &mut devices {
            ensure!(device.instance.as_str() == spec.id, "foreign description");
            for point in &mut device.points {
                count += 1;
                ensure!(count <= 256, "point bound");
                if let Kind::Enum { values } = &point.kind {
                    let key = PointId::new(&device.id, &point.key);
                    let choices = values
                        .iter()
                        .map(|v| Choice {
                            native: v.to_string(),
                            label: adapter.enum_label(&key, v),
                        })
                        .collect::<Vec<_>>();
                    let reference = pool.update(None, &choices)?;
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
                }
            }
        }
        Ok(Self {
            spec,
            generation,
            devices,
            adapter,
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
    pub fn description(&self) -> Result<Description> {
        Ok(Description {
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
                    catalogue: 1,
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
    pub fn observations(&mut self, step: u64) -> Result<Vec<Frame>> {
        let mut frames = Vec::new();
        for observation in self.adapter.observe(step)? {
            let spec = self.point(&observation.point).context("undeclared point")?;
            ensure!(spec.access.read, "command-only observation");
            let value = if let Some(reference) = self.enums.get(&observation.point) {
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
            self.sequence = self.sequence.checked_add(1).context("sequence exhausted")?;
            frames.push(Frame::Observe {
                v: 1,
                module: self.spec.id.clone(),
                generation: self.generation.clone(),
                catalogue: 1,
                sequence: self.sequence,
                point: observation.point,
                value,
                source_ms: now_ms(),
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
    pub fn accept(&mut self, frame: Frame) -> Result<Option<Frame>> {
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
        ensure!(catalogue == 1, "catalogue mismatch");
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
        let body = self.adapter.simulate_command(&point, &native)?;
        ensure!(
            serde_json::to_vec(&body)?.len() <= 256,
            "native fixture bound"
        );
        self.encoded += 1;
        Ok(Some(Frame::Result {
            v: 1,
            module: self.spec.id.clone(),
            generation: self.generation.clone(),
            id: id.clone(),
            status: Issue::Simulation,
        }))
    }
}
