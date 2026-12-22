//! Independent fixture/sample evaluation after capture freeze, before any result is claimed.
//! Every retained category is bounded by MAX_POINTS; overflow poisons the evidence.
use anyhow::{Context, Result, bail, ensure};
use moli_core::{Kind, PointSpec, Value};
use moli_courtier::{Message, Publication};
use moli_modules::wire::{Description, Frame, MAX_COLD, MAX_POINTS};
use moli_runtime::mqtt::{
    Stamp,
    probe::{Event, Presentation},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};

/// Failed finish still retains a machine-readable diagnostic, including missing K.
#[derive(Debug)]
pub struct IntegrityFailure {
    pub report: Json,
    pub reason: String,
}
impl std::fmt::Display for IntegrityFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}; diagnostic={}", self.reason, self.report)
    }
}
impl std::error::Error for IntegrityFailure {}

pub struct Expected {
    pub declared: BTreeMap<String, PointSpec>,
    pub initial: BTreeMap<String, Value>,
    pub native_to_wire: BTreeMap<(String, String), String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
struct WireId {
    module: String,
    generation: String,
    catalogue: u32,
    sequence: u64,
    point: String,
}
impl WireId {
    fn stamp(point: &str, stamp: &Stamp) -> Self {
        Self {
            module: stamp.module.clone(),
            generation: stamp.generation.clone(),
            catalogue: stamp.catalogue,
            sequence: stamp.sequence,
            point: point.into(),
        }
    }
}

#[derive(Clone, Deserialize)]
struct Official {
    point: String,
    value: Value,
    stamp: Stamp,
    rank: u64,
}
impl Official {
    fn id(&self) -> WireId {
        WireId::stamp(&self.point, &self.stamp)
    }
}

pub struct Evidence {
    expected: Expected,
    events: Vec<Event>,
    counts: [usize; 8],
    received: Vec<(String, Official)>,
    received_initial: BTreeSet<String>,
    system: Vec<Json>,
    fatal: bool,
}
impl Evidence {
    pub fn new(expected: Expected) -> Self {
        Self {
            expected,
            events: Vec::new(),
            counts: [0; 8],
            received: Vec::new(),
            received_initial: BTreeSet::new(),
            system: Vec::new(),
            fatal: false,
        }
    }
    pub fn record(&mut self, event: Event) -> Result<()> {
        let bounded = match &event {
            Event::Export { bytes, .. } => bytes.len() <= 4096,
            Event::Prepared(value) => value.frame.encode()?.len() <= 4096,
            Event::Submitted { frame, .. } => frame.encode()?.len() <= 4096,
            Event::Health(value) => {
                value.contacts.len() <= MAX_POINTS && value.devices.len() <= MAX_POINTS
            }
            _ => true,
        };
        if !bounded {
            self.fatal = true;
            bail!("diagnostic event payload exceeds protocol bound");
        }
        let category = match &event {
            Event::Produced { .. } => 0,
            Event::Presented(_) => 1,
            Event::Enqueued { .. } => 2,
            Event::Prepared(_) => 3,
            Event::Submitted { .. } => 4,
            Event::Business(_) => 5,
            Event::Export { .. } => 6,
            Event::Health(_) => 7,
        };
        self.reserve(self.counts[category])?;
        self.counts[category] += 1;
        self.events.push(event);
        Ok(())
    }
    fn reserve(&mut self, size: usize) -> Result<()> {
        if size >= MAX_POINTS {
            self.fatal = true;
            bail!("diagnostic store overflow (MAX_POINTS)");
        }
        ensure!(!self.fatal, "evidence already poisoned");
        Ok(())
    }
    pub fn receive(&mut self, message: &Message) -> Result<()> {
        if message.body.len() > 4096 {
            self.fatal = true;
            bail!("oversized observer packet");
        }
        if message.topic.starts_with("moli/v1/val/") {
            self.reserve(self.received.len())?;
            match serde_json::from_slice::<Official>(&message.body) {
                Ok(value) => {
                    if self.expected.initial.contains_key(&value.point) {
                        self.received_initial.insert(value.point.clone());
                    }
                    self.received.push((message.topic.clone(), value));
                }
                Err(error) => {
                    self.fatal = true;
                    return Err(error.into());
                }
            }
        } else if message.topic == "moli/v1/sys/$hub" {
            self.reserve(self.system.len())?;
            match serde_json::from_slice(&message.body) {
                Ok(value) => self.system.push(value),
                Err(error) => {
                    self.fatal = true;
                    return Err(error.into());
                }
            }
        }
        Ok(())
    }
    /// Number of initial fixture keys with at least one received live/snapshot val.
    /// Integrity is established by finish; this progress counter alone is no proof.
    pub fn initial_keys_received(&self) -> usize {
        self.received_initial.len()
    }
    pub fn finish(self) -> Result<Json> {
        match self.evaluate() {
            Ok(report) => Ok(report),
            Err(error) => Err(IntegrityFailure {
                reason: format!("{error:#}"),
                report: self.failure_report(),
            }
            .into()),
        }
    }
    fn evaluate(&self) -> Result<Json> {
        ensure!(
            !self.fatal,
            "diagnostic store overflow or malformed packet; evidence invalid"
        );
        ensure!(
            self.expected.declared.len() <= MAX_POINTS
                && self.expected.initial.len() <= MAX_POINTS
                && self.expected.native_to_wire.len() <= MAX_POINTS,
            "expected store exceeds MAX_POINTS"
        );
        let mut index = Index::default();
        index.native(self)?;
        index.presentations(self)?;
        index.prepared(self)?;
        let admitted = index.submissions(self)?;
        let business = index.business(self, &admitted)?;
        let exports = index.exports(self, &business)?;
        index.received(self, &business, &exports)?;
        let received_keys: BTreeSet<_> = self
            .received
            .iter()
            .map(|(_, value)| value.point.clone())
            .collect();
        let missing: Vec<_> = self
            .expected
            .initial
            .keys()
            .filter(|k| !received_keys.contains(*k))
            .cloned()
            .collect();
        let report = index.report(self, &admitted, &business, &exports, &missing)?;
        Ok(report)
    }
    fn failure_report(&self) -> Json {
        let seen: BTreeSet<_> = self
            .received
            .iter()
            .map(|(_, value)| &value.point)
            .collect();
        let missing: Vec<_> = self
            .expected
            .initial
            .keys()
            .filter(|key| !seen.contains(key))
            .collect();
        json!({"integrity":{"p1":"failed_or_unproven","p2":"failed_or_unproven"},
            "complete_k":missing.is_empty(),"missing_initial_keys":missing,
            "category_event_counts":self.counts,"store_poisoned":self.fatal,
            "raw_events":self.events.iter().map(raw_event).collect::<Vec<_>>(),
            "received_samples":self.received.iter().map(|(_, v)|json!({"wire":v.id(),"rank":v.rank,"value":v.value})).collect::<Vec<_>>(),
            "system_messages":self.system})
    }
}

fn raw_event(event: &Event) -> Json {
    match event {
        Event::Produced {
            source,
            call,
            module,
            device,
            key,
            value,
            pulse,
        } => {
            json!({"kind":"produced","source":source,"call":call,"module":module,"device":device,"key":key,"value":value,"pulse":pulse})
        }
        Event::Presented(p) => json!({"kind":"presented","source":p.source,"call":p.call,
            "contact":p.contact,"revision":p.revision,"device":p.device,"key":p.key,"value":p.value,"schema":p.schema}),
        Event::Enqueued {
            source,
            contact,
            accepted,
        } => json!({"kind":"enqueued","source":source,"contact":contact,"accepted":accepted}),
        Event::Prepared(p) => {
            json!({"kind":"prepared","source":p.source,"contact":p.contact,"frame":p.frame})
        }
        Event::Submitted {
            source,
            frame,
            decision,
        } => {
            json!({"kind":"submitted","source":source,"frame":frame,"decision":decision_name(*decision)})
        }
        Event::Business(b) => json!({"kind":"business","source":b.source,"point":b.point,
            "stamp":b.stamp,"value":b.value,"owned":b.owned}),
        Event::Export {
            module,
            family,
            bytes,
            decision,
        } => json!({"kind":"export","module":module,
            "family":family,"frame":serde_json::from_slice::<Json>(bytes).ok(),"decision":decision_name(*decision)}),
        Event::Health(h) => json!({"kind":"health","source":h.source,"module":h.module,
            "request":h.request,"phase":h.phase,"contacts":h.contacts,"devices_count":h.devices.len()}),
    }
}

type ContactId = (String, u64);
type CallId = (String, u64);
type CatalogueId = (String, String, u32);

#[derive(Clone)]
struct Native {
    module: String,
    device: String,
    key: String,
    value: Value,
    pulse: bool,
    wire: String,
}
#[derive(Clone)]
struct Sample {
    source: String,
    contact: u64,
    value: Value,
    source_ms: u64,
    cached: bool,
}
#[derive(Default)]
struct Parts {
    total: u16,
    chunks: BTreeMap<u16, Vec<u8>>,
}
#[derive(Default)]
struct Index {
    native: BTreeMap<CallId, Native>,
    presentations: BTreeMap<ContactId, Presentation>,
    enqueued: BTreeMap<ContactId, bool>,
    prepared: BTreeMap<WireId, Sample>,
    live_prepared: BTreeMap<ContactId, WireId>,
    encoded: BTreeMap<(String, Vec<u8>), Option<WireId>>,
    first_calls: BTreeMap<String, CallId>,
    descriptions: BTreeMap<CatalogueId, Parts>,
}

fn canonical(spec: &PointSpec, value: &Value) -> Result<Value> {
    if *value == Value::Null {
        return Ok(Value::Null);
    }
    if matches!(spec.kind, Kind::Numeric { .. }) {
        ensure!(
            value.as_f64().is_some_and(f64::is_finite),
            "nonfinite/non-numeric reading"
        );
        return Ok(value.clone());
    }
    Ok(moli_core::validate(&spec.kind, value)?)
}
fn same_schema(actual: &PointSpec, expected: &PointSpec) -> Result<()> {
    ensure!(
        actual.kind == expected.kind
            && actual.unit == expected.unit
            && actual.access == expected.access,
        "schema kind/unit/access mismatch"
    );
    Ok(())
}
fn point_module(point: &str) -> Result<&str> {
    let (module, _) = point.split_once(':').context("point without module")?;
    Ok(module)
}

impl Index {
    fn native(&mut self, evidence: &Evidence) -> Result<()> {
        for event in &evidence.events {
            let Event::Produced {
                source,
                call,
                module,
                device,
                key,
                value,
                pulse,
            } = event
            else {
                continue;
            };
            let wire = evidence
                .expected
                .native_to_wire
                .get(&(device.to_string(), key.clone()))
                .context("produced native point is not independently mapped")?
                .clone();
            ensure!(
                evidence.expected.declared.contains_key(&wire),
                "foreign produced point {wire}"
            );
            ensure!(
                point_module(&wire)? == module && device.instance().as_str() == module,
                "produced module/device mismatch"
            );
            let id = (source.clone(), *call);
            let native = Native {
                module: module.clone(),
                device: device.to_string(),
                key: key.clone(),
                value: value.clone(),
                pulse: *pulse,
                wire: wire.clone(),
            };
            ensure!(
                self.native.insert(id.clone(), native).is_none(),
                "duplicate native call {id:?}"
            );
            if self.first_calls.get(&wire).is_none_or(|old| *call < old.1) {
                self.first_calls.insert(wire, id);
            }
        }
        for (point, fixture) in &evidence.expected.initial {
            let first = self
                .first_calls
                .get(point)
                .with_context(|| format!("initial point never produced: {point}"))?;
            ensure!(
                self.native[first].value == *fixture,
                "first Produced differs from fixture: {point}"
            );
        }
        Ok(())
    }
    fn presentations(&mut self, evidence: &Evidence) -> Result<()> {
        let mut calls = BTreeSet::new();
        for event in &evidence.events {
            if let Event::Enqueued {
                source,
                contact,
                accepted,
            } = event
            {
                ensure!(
                    self.enqueued
                        .insert((source.clone(), *contact), *accepted)
                        .is_none(),
                    "duplicate enqueue"
                );
            }
            let Event::Presented(value) = event else {
                continue;
            };
            let call = value
                .call
                .context("Demo Presented has no Produced call (restored cache unsupported)")?;
            let id = (value.source.clone(), call);
            let native = self
                .native
                .get(&id)
                .context("Presented references unknown Produced")?;
            ensure!(
                native.module == value.module
                    && native.device == value.device.as_str()
                    && native.key == value.key
                    && native.value == value.value
                    && native.pulse == value.pulse,
                "Presented differs from Produced {id:?}"
            );
            ensure!(
                calls.insert(id.clone()),
                "native call presented twice {id:?}"
            );
            ensure!(
                value.contact > 0 && value.revision > 0,
                "zero contact/revision"
            );
            let spec = &evidence.expected.declared[&native.wire];
            same_schema(&value.schema, spec)?;
            ensure!(
                value.schema.key.as_ref() == value.key,
                "native schema key mismatch"
            );
            ensure!(
                self.presentations
                    .insert((value.source.clone(), value.contact), (**value).clone())
                    .is_none(),
                "duplicate native contact"
            );
        }
        for first in self.first_calls.values() {
            ensure!(
                calls.contains(first),
                "first Produced never Presented: {first:?}"
            );
        }
        for contact in self.enqueued.keys() {
            ensure!(
                self.presentations.contains_key(contact),
                "enqueue references unknown presentation"
            );
        }
        for contact in self.presentations.keys() {
            ensure!(
                self.enqueued.contains_key(contact),
                "presentation lacks enqueue decision"
            );
        }
        for first in self.first_calls.values() {
            let presented = self
                .presentations
                .values()
                .find(|value| value.source == first.0 && value.call == Some(first.1))
                .context("missing first presentation")?;
            ensure!(
                self.enqueued
                    .get(&(presented.source.clone(), presented.contact))
                    == Some(&true),
                "first native presentation was refused by ingress"
            );
        }
        Ok(())
    }
    fn prepared(&mut self, evidence: &Evidence) -> Result<()> {
        for event in &evidence.events {
            let Event::Prepared(prepared) = event else {
                continue;
            };
            let id = self.prepare_observation(prepared, &evidence.expected)?;
            let bytes = prepared.frame.encode()?;
            let encoded = (prepared.source.clone(), bytes);
            if let Some(old) = self.encoded.get(&encoded) {
                ensure!(*old == id && id.is_none(), "duplicate prepared observation");
            } else {
                self.encoded.insert(encoded, id);
            }
            if let Frame::Describe {
                module,
                generation,
                catalogue,
                index,
                total,
                bytes,
                ..
            } = &prepared.frame
            {
                ensure!(
                    *total > 0 && index < total && bytes.len() <= moli_modules::wire::CHUNK,
                    "invalid description bounds"
                );
                let parts = self
                    .descriptions
                    .entry((module.clone(), generation.clone(), *catalogue))
                    .or_default();
                ensure!(
                    parts.total == 0 || parts.total == *total,
                    "description total changed"
                );
                parts.total = *total;
                if let Some(old) = parts.chunks.insert(*index, bytes.clone()) {
                    ensure!(old == *bytes, "description part changed");
                }
            }
        }
        self.check_descriptions(&evidence.expected)
    }
    fn prepare_observation(
        &mut self,
        prepared: &moli_runtime::mqtt::probe::Prepared,
        expected: &Expected,
    ) -> Result<Option<WireId>> {
        let Frame::Observe {
            module,
            generation,
            catalogue,
            sequence,
            point,
            value,
            source_ms,
            contact,
            cached,
            pulse,
            ..
        } = &prepared.frame
        else {
            return Ok(None);
        };
        ensure!(
            prepared.contact == Some(*contact),
            "Prepared contact differs from wire"
        );
        let contact_id = (prepared.source.clone(), *contact);
        let native = self
            .presentations
            .get(&contact_id)
            .context("Prepared references unknown presentation")?;
        ensure!(
            self.enqueued.get(&contact_id) == Some(&true),
            "Prepared references refused enqueue"
        );
        let mapped = expected
            .native_to_wire
            .get(&(native.device.to_string(), native.key.clone()))
            .context("missing independent mapping")?;
        ensure!(
            mapped == point.as_str() && native.module == *module && native.source_ms == *source_ms,
            "Prepared point/module/date mismatch"
        );
        let spec = expected
            .declared
            .get(mapped)
            .context("undeclared prepared point")?;
        ensure!(
            spec.access.read && !spec.kind.is_occurrence(),
            "invalid observation access/kind"
        );
        let reference = canonical(spec, &native.value)?;
        ensure!(
            *value == reference,
            "Prepared value differs from native reference: {point}"
        );
        ensure!(*cached || !native.cached, "cached native value became live");
        ensure!(
            if *cached {
                !*pulse
            } else {
                *pulse == native.pulse
            },
            "Prepared pulse differs from native provenance"
        );
        let id = WireId {
            module: module.clone(),
            generation: generation.clone(),
            catalogue: *catalogue,
            sequence: *sequence,
            point: point.to_string(),
        };
        ensure!(
            *sequence > 0 && *catalogue > 0 && !generation.is_empty(),
            "invalid wire identity"
        );
        if !*cached {
            ensure!(
                self.live_prepared.insert(contact_id, id.clone()).is_none(),
                "live presentation assigned more than once"
            );
        }
        let sample = Sample {
            source: prepared.source.clone(),
            contact: *contact,
            value: reference,
            source_ms: *source_ms,
            cached: *cached,
        };
        ensure!(
            self.prepared.insert(id.clone(), sample).is_none(),
            "wire identity prepared twice {id:?}"
        );
        Ok(Some(id))
    }
    fn check_descriptions(&self, expected: &Expected) -> Result<()> {
        let mut union = BTreeSet::new();
        for ((module, _, _), parts) in &self.descriptions {
            ensure!(
                parts.chunks.len() == usize::from(parts.total),
                "incomplete prepared description"
            );
            let bytes: Vec<_> = parts.chunks.values().flatten().copied().collect();
            ensure!(bytes.len() <= MAX_COLD, "description exceeds MAX_COLD");
            let description: Description = serde_json::from_slice(&bytes)?;
            let mut actual = BTreeSet::new();
            for device in description.devices {
                ensure!(
                    device.instance.as_str() == module && device.id.instance().as_str() == module,
                    "foreign description device"
                );
                for spec in device.points {
                    let point = format!("{}/{}", device.id, spec.key);
                    ensure!(
                        !moli_core::privacy::code_property(&spec.key),
                        "private described point"
                    );
                    let reference = expected
                        .declared
                        .get(&point)
                        .context("unexpected described point")?;
                    same_schema(&spec, reference)?;
                    ensure!(actual.insert(point.clone()), "duplicate described point");
                    union.insert(point);
                }
            }
            let wanted: BTreeSet<_> = expected
                .declared
                .keys()
                .filter(|point| point_module(point).is_ok_and(|owner| owner == module))
                .cloned()
                .collect();
            ensure!(
                actual.is_subset(&wanted),
                "description contains a foreign module point {module}"
            );
        }
        ensure!(
            union == expected.declared.keys().cloned().collect(),
            "description union differs from independent declared points"
        );
        Ok(())
    }
    fn submissions(&self, evidence: &Evidence) -> Result<BTreeSet<WireId>> {
        let mut admitted = BTreeSet::new();
        let mut terminal = BTreeSet::new();
        for event in &evidence.events {
            let Event::Submitted {
                source,
                frame,
                decision,
            } = event
            else {
                continue;
            };
            if !matches!(frame.as_ref(), Frame::Observe { .. }) {
                continue;
            }
            let encoded = (source.clone(), frame.encode()?);
            let id = self
                .encoded
                .get(&encoded)
                .and_then(Option::as_ref)
                .context("Submitted observation has no identical Prepared")?;
            ensure!(
                !terminal.contains(id),
                "submission after admitted/closed {id:?}"
            );
            match decision {
                Publication::Admitted => {
                    ensure!(admitted.insert(id.clone()), "second transport admission");
                    terminal.insert(id.clone());
                }
                Publication::Closed => {
                    terminal.insert(id.clone());
                }
                Publication::Refused => {}
            }
        }
        Ok(admitted)
    }
    fn business(
        &self,
        evidence: &Evidence,
        admitted: &BTreeSet<WireId>,
    ) -> Result<BTreeSet<WireId>> {
        let mut business = BTreeSet::new();
        let mut live_contacts = BTreeSet::new();
        for event in &evidence.events {
            let Event::Business(value) = event else {
                continue;
            };
            ensure!(!value.owned, "Demo business projection incorrectly owned");
            let stamp = value
                .stamp
                .as_ref()
                .context("business admission has no stamp")?;
            let id = WireId::stamp(value.point.as_str(), stamp);
            let reference = self
                .prepared
                .get(&id)
                .context("business stamp has no native reference")?;
            ensure!(
                admitted.contains(&id),
                "business admission without transport admission"
            );
            ensure!(reference.source == value.source, "business source mismatch");
            same_schema(&value.schema, &evidence.expected.declared[&id.point])?;
            ensure!(
                value.schema.key.as_ref()
                    == value.point.split().context("invalid business point")?.1,
                "business schema key mismatch"
            );
            self.check_sample(&id, &value.value, stamp)?;
            if !reference.cached {
                let contact = (reference.source.clone(), reference.contact);
                ensure!(
                    self.live_prepared.get(&contact) == Some(&id),
                    "live business admission differs from presentation assignment"
                );
                ensure!(
                    live_contacts.insert(contact),
                    "live presentation admitted more than once"
                );
            }
            ensure!(
                business.insert(id.clone()),
                "second business admission for {id:?}"
            );
        }
        Ok(business)
    }
    fn check_sample(&self, id: &WireId, value: &Value, stamp: &Stamp) -> Result<()> {
        let reference = self.prepared.get(id).context("unknown sample identity")?;
        ensure!(
            *value == reference.value && stamp.source_ms == reference.source_ms,
            "sample value/date differs from independent native reference {id:?}"
        );
        let quality = if reference.value == Value::Null {
            "unknown"
        } else if reference.cached {
            "cached"
        } else {
            "simulated"
        };
        ensure!(stamp.quality == quality, "sample provenance differs {id:?}");
        Ok(())
    }
    fn exports(
        &self,
        evidence: &Evidence,
        business: &BTreeSet<WireId>,
    ) -> Result<BTreeMap<(WireId, u64), usize>> {
        let mut admitted = BTreeMap::new();
        for event in &evidence.events {
            let Event::Export {
                module,
                family,
                bytes,
                decision,
            } = event
            else {
                continue;
            };
            if family != "val" {
                continue;
            }
            let value: Official = serde_json::from_slice(bytes)?;
            ensure!(
                value.stamp.module == *module && point_module(&value.point)? == module,
                "export topic/stamp/point module mismatch"
            );
            let id = value.id();
            ensure!(
                business.contains(&id),
                "export without matching business admission"
            );
            self.check_sample(
                &id,
                &canonical(&evidence.expected.declared[&value.point], &value.value)?,
                &value.stamp,
            )?;
            if matches!(decision, Publication::Admitted) {
                *admitted.entry((id, value.rank)).or_insert(0) += 1;
            }
        }
        Ok(admitted)
    }
    fn received(
        &self,
        evidence: &Evidence,
        business: &BTreeSet<WireId>,
        exports: &BTreeMap<(WireId, u64), usize>,
    ) -> Result<()> {
        let mut counts = BTreeMap::new();
        for (topic, value) in &evidence.received {
            ensure!(
                topic == &format!("moli/v1/val/{}", value.stamp.module),
                "received topic mismatch"
            );
            let spec = evidence
                .expected
                .declared
                .get(&value.point)
                .context("foreign received point")?;
            let id = value.id();
            ensure!(business.contains(&id), "received unknown business sample");
            self.check_sample(&id, &canonical(spec, &value.value)?, &value.stamp)?;
            let export = (id, value.rank);
            let count = counts.entry(export.clone()).or_insert(0);
            *count += 1;
            ensure!(
                *count
                    <= *exports
                        .get(&export)
                        .context("received val without admitted export")?,
                "received val replay exceeds admitted exports"
            );
        }
        Ok(())
    }
}

fn ids(values: impl IntoIterator<Item = WireId>) -> Vec<WireId> {
    values.into_iter().collect()
}
fn difference(left: &BTreeSet<WireId>, right: &BTreeSet<WireId>) -> Vec<WireId> {
    left.difference(right).cloned().collect()
}
impl Index {
    fn report(
        &self,
        evidence: &Evidence,
        admitted: &BTreeSet<WireId>,
        business: &BTreeSet<WireId>,
        exports: &BTreeMap<(WireId, u64), usize>,
        missing: &[String],
    ) -> Result<Json> {
        let prepared: BTreeSet<_> = self.prepared.keys().cloned().collect();
        let exported: BTreeSet<_> = exports.keys().map(|(id, _)| id.clone()).collect();
        let received: BTreeSet<_> = evidence
            .received
            .iter()
            .map(|(_, value)| value.id())
            .collect();
        let presentations: Vec<_> = self.presentations.iter().map(|((source, contact), value)|
            json!({"source":source,"contact":contact,"call":value.call,"revision":value.revision,
                "device":value.device,"key":value.key,"source_ms":value.source_ms})).collect();
        let native: Vec<_> = self
            .native
            .iter()
            .map(|((source, call), value)| json!({"source":source,"call":call,"point":value.wire}))
            .collect();
        let attempts: Vec<_> = evidence.events.iter().filter_map(attempt_report).collect();
        let enqueued: Vec<_> = self.enqueued.iter().map(|((source, contact), accepted)|
            json!({"source":source,"contact":contact,"accepted":accepted})).collect();
        let exported_attempts: Vec<_> = evidence
            .events
            .iter()
            .filter_map(export_report)
            .collect::<Result<_>>()?;
        let samples: Vec<_> = self
            .prepared
            .iter()
            .map(|(id, sample)| json!({"wire":id,"source":sample.source,"contact":sample.contact}))
            .collect();
        Ok(
            json!({"integrity":{"p1":true,"p2":true},"complete_k":missing.is_empty(),
            "initial_expected":evidence.expected.initial.len(),"missing_initial_keys":missing,
            "sets":{"produced":native,"presented":presentations,"enqueued":enqueued,"prepared":samples,
                "transport_admitted":ids(admitted.iter().cloned()),"business_admitted":ids(business.iter().cloned()),
                "export_admitted":ids(exported.iter().cloned()),"received":ids(received.iter().cloned())},
            "differences":{"prepared_not_transport_admitted":difference(&prepared,admitted),
                "transport_not_business_admitted":difference(admitted,business),
                "business_not_export_admitted":difference(business,&exported),
                "export_admitted_not_received":difference(&exported,&received)},
            "transport_attempts":attempts,"export_attempts":exported_attempts,
            "received_samples":evidence.received.iter().map(|(_, v)|json!({"wire":v.id(),"rank":v.rank})).collect::<Vec<_>>(),
            "system_messages":evidence.system,"category_event_counts":evidence.counts,
            "limits":{"max_events_per_category":MAX_POINTS,"max_received":MAX_POINTS,
                "capture_losses_must_be_checked_by_caller":true,"health_p3_not_evaluated":true,
                "initial_progress_means_key_seen_not_first_sample_delivered":true}}),
        )
    }
}
fn decision_name(value: Publication) -> &'static str {
    match value {
        Publication::Admitted => "admitted",
        Publication::Refused => "refused",
        Publication::Closed => "closed",
    }
}
fn attempt_report(event: &Event) -> Option<Json> {
    let Event::Submitted {
        source,
        frame,
        decision,
    } = event
    else {
        return None;
    };
    let Frame::Observe {
        module,
        generation,
        catalogue,
        sequence,
        point,
        ..
    } = frame.as_ref()
    else {
        return None;
    };
    Some(
        json!({"source":source,"module":module,"generation":generation,"catalogue":catalogue,
        "sequence":sequence,"point":point,"decision":decision_name(*decision)}),
    )
}
fn export_report(event: &Event) -> Option<Result<Json>> {
    let Event::Export {
        module,
        family,
        bytes,
        decision,
    } = event
    else {
        return None;
    };
    if family != "val" {
        return None;
    }
    Some(serde_json::from_slice::<Official>(bytes).map(|value|
        json!({"module":module,"wire":value.id(),"rank":value.rank,"decision":decision_name(*decision)}))
        .map_err(Into::into))
}

#[cfg(test)]
mod tests {
    use super::*;
    use moli_core::{Access, DeviceId, PointId, Semantic};
    use moli_runtime::mqtt::probe::{Business, Prepared};

    fn seed() -> (Evidence, WireId, Value, Stamp, Vec<Event>) {
        let point = "demo:fixture/on".to_owned();
        let device = DeviceId::from("demo:fixture");
        let value = Value::Bool(true);
        let spec = PointSpec {
            key: "on".into(),
            label: "On".into(),
            kind: Kind::Binary,
            unit: None,
            semantic: Semantic::OnOff,
            access: Access {
                read: true,
                write: true,
            },
        };
        let expected = Expected {
            declared: BTreeMap::from([(point.clone(), spec.clone())]),
            initial: BTreeMap::from([(point.clone(), value.clone())]),
            native_to_wire: BTreeMap::from([((device.to_string(), "on".into()), point.clone())]),
        };
        let id = WireId {
            module: "demo".into(),
            generation: "generation".into(),
            catalogue: 1,
            sequence: 1,
            point,
        };
        let stamp = Stamp {
            module: id.module.clone(),
            generation: id.generation.clone(),
            catalogue: 1,
            sequence: 1,
            received_ms: 10,
            changed_ms: 10,
            source_ms: 9,
            quality: "simulated".into(),
        };
        let events = vec![
            Event::Produced {
                source: "source".into(),
                call: 1,
                module: "demo".into(),
                device: device.clone(),
                key: "on".into(),
                value: value.clone(),
                pulse: false,
            },
            Event::Presented(Box::new(Presentation {
                source: "source".into(),
                call: Some(1),
                module: "demo".into(),
                device,
                key: "on".into(),
                value: value.clone(),
                schema: spec.clone(),
                revision: 1,
                contact: 1,
                source_ms: 9,
                cached: false,
                pulse: false,
            })),
            Event::Enqueued {
                source: "source".into(),
                contact: 1,
                accepted: true,
            },
            Event::Prepared(Box::new(Prepared {
                source: "source".into(),
                contact: Some(1),
                frame: Frame::Observe {
                    v: 1,
                    module: id.module.clone(),
                    generation: id.generation.clone(),
                    catalogue: 1,
                    sequence: 1,
                    point: PointId::from(id.point.as_str()),
                    value: value.clone(),
                    source_ms: 9,
                    contact: 1,
                    cached: false,
                    pulse: false,
                },
            })),
            Event::Business(Box::new(Business {
                source: "source".into(),
                point: PointId::from(id.point.as_str()),
                value: value.clone(),
                schema: spec,
                stamp: Some(stamp.clone()),
                owned: false,
            })),
        ];
        (Evidence::new(expected), id, value, stamp, events)
    }
    // Tests exercise correlators directly: fixture description assembly is evaluated
    // separately in finish and supplied by the real caller's Prepared Describe stream.
    fn joined(evidence: &Evidence) -> Result<(Index, BTreeSet<WireId>)> {
        let mut index = Index::default();
        index.native(evidence)?;
        index.presentations(evidence)?;
        for event in &evidence.events {
            if let Event::Prepared(value) = event {
                index.prepare_observation(value, &evidence.expected)?;
            }
        }
        let admitted = index.prepared.keys().cloned().collect();
        Ok((index, admitted))
    }
    #[test]
    fn receive_before_trace_consumption_resolves_after_join() {
        let (mut evidence, id, value, stamp, events) = seed();
        let bytes =
            serde_json::to_vec(&json!({"point":id.point,"value":value,"stamp":stamp,"rank":1}))
                .unwrap();
        evidence
            .receive(&Message {
                topic: "moli/v1/val/demo".into(),
                body: bytes.clone(),
            })
            .unwrap();
        for event in events.into_iter().rev() {
            evidence.record(event).unwrap();
        }
        evidence
            .record(Event::Export {
                module: "demo".into(),
                family: "val".into(),
                bytes,
                decision: Publication::Admitted,
            })
            .unwrap();
        let (index, admitted) = joined(&evidence).unwrap();
        let business = index.business(&evidence, &admitted).unwrap();
        let exports = index.exports(&evidence, &business).unwrap();
        assert!(index.received(&evidence, &business, &exports).is_ok());
    }
    #[test]
    fn altered_value_fails() {
        let (mut evidence, _, _, _, mut events) = seed();
        if let Event::Business(value) = events.last_mut().unwrap() {
            value.value = Value::Bool(false);
        }
        for event in events {
            evidence.record(event).unwrap();
        }
        let (index, admitted) = joined(&evidence).unwrap();
        assert!(index.business(&evidence, &admitted).is_err());
    }
    #[test]
    fn duplicate_business_fails() {
        let (mut evidence, _, _, _, mut events) = seed();
        events.push(events.last().unwrap().clone());
        for event in events {
            evidence.record(event).unwrap();
        }
        let (index, admitted) = joined(&evidence).unwrap();
        assert!(index.business(&evidence, &admitted).is_err());
    }

    fn describe_seed(evidence: &mut Evidence) {
        let device = moli_core::Device {
            id: "demo:fixture".into(),
            instance: "demo".into(),
            native_name: "Fixture".into(),
            manufacturer: None,
            model: None,
            description: None,
            native_room: None,
            members: Vec::new(),
            points: evidence.expected.declared.values().cloned().collect(),
        };
        let bytes = serde_json::to_vec(&Description {
            devices: vec![device],
            catalogues: Vec::new(),
            health: moli_modules::health::Health::default(),
        })
        .unwrap();
        evidence
            .record(Event::Prepared(Box::new(Prepared {
                source: "source".into(),
                contact: None,
                frame: Frame::Describe {
                    v: 1,
                    module: "demo".into(),
                    generation: "generation".into(),
                    catalogue: 1,
                    index: 0,
                    total: 1,
                    bytes,
                },
            })))
            .unwrap();
    }

    fn record_complete_sample(evidence: &mut Evidence, events: Vec<Event>, rank: u64) {
        let frame = events
            .iter()
            .find_map(|event| match event {
                Event::Prepared(prepared) => Some(prepared.frame.clone()),
                _ => None,
            })
            .unwrap();
        let bytes = events
            .iter()
            .find_map(|event| match event {
                Event::Business(business) => Some(
                    serde_json::to_vec(&json!({
                        "point":business.point,"value":business.value,
                        "stamp":business.stamp,"rank":rank,
                    }))
                    .unwrap(),
                ),
                _ => None,
            })
            .unwrap();
        for event in events {
            evidence.record(event).unwrap();
        }
        // Retrying an unadmitted identical frame is legitimate, unlike assigning
        // another live sequence to the same presentation.
        for decision in [Publication::Refused, Publication::Admitted] {
            evidence
                .record(Event::Submitted {
                    source: "source".into(),
                    frame: Box::new(frame.clone()),
                    decision,
                })
                .unwrap();
        }
        record_export(evidence, bytes);
    }

    fn record_export(evidence: &mut Evidence, bytes: Vec<u8>) {
        evidence
            .record(Event::Export {
                module: "demo".into(),
                family: "val".into(),
                bytes: bytes.clone(),
                decision: Publication::Admitted,
            })
            .unwrap();
        evidence
            .receive(&Message {
                topic: "moli/v1/val/demo".into(),
                body: bytes,
            })
            .unwrap();
    }

    fn record_cached_replay(evidence: &mut Evidence, events: Vec<Event>, bytes: Vec<u8>) {
        for event in events {
            let Event::Prepared(prepared) = event else {
                continue;
            };
            let frame = prepared.frame.clone();
            evidence.record(Event::Prepared(prepared)).unwrap();
            for decision in [Publication::Refused, Publication::Admitted] {
                evidence
                    .record(Event::Submitted {
                        source: "source".into(),
                        frame: Box::new(frame.clone()),
                        decision,
                    })
                    .unwrap();
            }
        }
        // An unchanged cached resync reexports the already admitted present;
        // its new MQTT sequence does not create another business admission.
        record_export(evidence, bytes);
    }

    fn complete_pair(new_call: bool, cached: bool) -> Evidence {
        let (mut evidence, id, value, stamp, first) = seed();
        describe_seed(&mut evidence);
        let mut second = first.clone();
        let contact = if new_call { 2 } else { 1 };
        for event in &mut second {
            match event {
                Event::Produced { call, .. } => *call = 2,
                Event::Presented(value) => {
                    value.call = Some(2);
                    value.contact = contact;
                }
                Event::Enqueued { contact: value, .. } => *value = contact,
                Event::Prepared(prepared) => {
                    prepared.contact = Some(contact);
                    if let Frame::Observe {
                        sequence,
                        contact: value,
                        cached: replay,
                        ..
                    } = &mut prepared.frame
                    {
                        *sequence = 2;
                        *value = contact;
                        *replay = cached;
                    }
                }
                Event::Business(value) => {
                    let stamp = value.stamp.as_mut().unwrap();
                    if !cached {
                        stamp.sequence = 2;
                    }
                }
                _ => unreachable!("seed contains only native/sample events"),
            }
        }
        if !new_call {
            second.retain(|event| {
                !matches!(
                    event,
                    Event::Produced { .. } | Event::Presented(_) | Event::Enqueued { .. }
                )
            });
        }
        record_complete_sample(&mut evidence, first, 1);
        if cached {
            let bytes = serde_json::to_vec(&json!({
                "point":id.point,"value":value,"stamp":stamp,"rank":2,
            }))
            .unwrap();
            record_cached_replay(&mut evidence, second, bytes);
        } else {
            record_complete_sample(&mut evidence, second, 2);
        }
        evidence
    }

    #[test]
    fn two_live_sequences_for_one_contact_fail_with_complete_downstream_evidence() {
        let evidence = complete_pair(false, false);
        assert_eq!(evidence.counts[3], 3); // Description and two observations.
        assert_eq!(evidence.counts[5], 2); // Two business admissions.
        assert_eq!(evidence.counts[6], 2); // Two acquired exports.
        assert_eq!(evidence.received.len(), 2);
        let error = evidence.finish().unwrap_err();
        let failure = error.downcast_ref::<IntegrityFailure>().unwrap();
        assert!(
            failure
                .reason
                .contains("live presentation assigned more than once")
        );
    }

    #[test]
    fn equal_values_from_distinct_calls_and_contacts_keep_both_live_admissions() {
        let report = complete_pair(true, false).finish().unwrap();
        assert_eq!(
            report["sets"]["business_admitted"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(report["complete_k"], true);
    }

    #[test]
    fn cached_resync_reexports_the_existing_stamp_without_new_business_admission() {
        let evidence = complete_pair(false, true);
        assert_eq!(evidence.counts[5], 1);
        assert_eq!(evidence.counts[6], 2);
        assert_eq!(evidence.received.len(), 2);
        let report = evidence.finish().unwrap();
        assert_eq!(
            report["sets"]["transport_admitted"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            report["sets"]["business_admitted"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(report["received_samples"][0]["wire"]["sequence"], 1);
        assert_eq!(report["received_samples"][1]["wire"]["sequence"], 1);
        assert_eq!(report["received_samples"][1]["rank"], 2);
        assert_eq!(report["complete_k"], true);
    }
}
