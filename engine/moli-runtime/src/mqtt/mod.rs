//! Official RAM ingress and guarded dispatch for the explicit fixture vertical.
mod discontinuity;
mod endpoint;
mod health;
#[cfg(test)]
mod health_tests;
mod http_services;
mod incarnation;
mod ingest;
pub mod legacy;
mod outbound;
mod owned;
#[cfg(any(test, feature = "facade-contract-test"))]
#[doc(hidden)]
pub mod probe;
pub(crate) use owned::Output as OwnedOutput;
mod recovery;
mod requests;
pub mod services;
mod transition;
use crate::Hub;
use anyhow::{Result, ensure};
use moli_core::{InstanceId, PointId, Value};
use moli_modules::link::LinkPublisher;
use moli_modules::wire::{Description, Frame, Issue, topic};
use moli_modules::{ModuleLink, plan::Module};
pub use requests::{Gateway, ObserverContext, ObserverSession, OwnerInfo};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
};
use tokio::{
    sync::{broadcast, oneshot},
    task::{JoinHandle, JoinSet},
};
use tokio_util::sync::CancellationToken;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Stamp {
    pub module: String,
    pub generation: String,
    pub catalogue: u32,
    pub sequence: u64,
    pub received_ms: u64,
    pub changed_ms: u64,
    pub source_ms: u64,
    pub quality: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct Official {
    pub v: u8,
    pub rank: u64,
    pub point: PointId,
    pub value: Value,
    pub stamp: Stamp,
    pub available: bool,
}
struct Route {
    emitted: bool,
    session: String,
    epoch: String,
    id: String,
}
struct Pending {
    module: String,
    generation: String,
    reply: oneshot::Sender<Issue>,
    point: PointId,
    value: Value,
    metadata: crate::CommandMetadata,
    deadline: std::time::Instant,
    started: std::time::Instant,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum DescriptionPhase {
    NotRequested,
    Awaiting,
    Receiving,
    Complete,
}
impl DescriptionPhase {
    fn requested(self) -> bool {
        self != Self::NotRequested
    }
    fn complete(self) -> bool {
        matches!(self, Self::NotRequested | Self::Complete)
    }
    fn begun(self) -> bool {
        matches!(self, Self::Receiving | Self::Complete)
    }
}
struct Resync {
    id: String,
    description: DescriptionPhase,
    deadline: std::time::Instant,
    first: Option<u64>,
    last: u64,
    last_live_sequence: Option<u64>,
    interleaved: bool,
}
impl Resync {
    fn numbered(&mut self, sequence: u64, occurrence: bool) {
        self.first.get_or_insert(sequence);
        self.last = sequence;
        self.interleaved |= self.description == DescriptionPhase::Receiving;
        if occurrence {
            self.live(sequence);
        }
    }
    fn live(&mut self, sequence: u64) {
        self.last_live_sequence = Some(sequence);
        self.interleaved |= self.description.begun();
    }
}
struct Owner {
    spec: Module,
    generation: Arc<Mutex<Option<String>>>,
    active: Arc<AtomicBool>,
    terminal: bool,
    resume_after_signal: bool,
    catalogue: Arc<AtomicU32>,
    admission: Arc<AtomicU64>,
    description: Option<Description>,
    identities: std::collections::BTreeSet<PointId>,
    commands: crate::hub::ModuleAdmission,
    candidate: Option<transition::Candidate>,
    generations: std::collections::BTreeSet<String>,
    parts: Vec<Vec<u8>>,
    installed_parts: Arc<[Vec<u8>]>,
    metadata: Option<outbound::Metadata>,
    metadata_incomplete: AtomicBool,
    metadata_ready: AtomicBool,
    next_part: u16,
    total_parts: u16,
    sequence: u64,
    waiting: Vec<Frame>,
    discontinuities: BTreeMap<String, (u64, u64)>,
    last_seen: std::time::Instant,
    resync: Option<Resync>,
    resync_attempts: u8,
    resync_window: std::time::Instant,
    description_started: Option<std::time::Instant>,
    last_rank: AtomicU64,
    hub_epoch: String,
    health: health::Health,
}
impl Owner {
    fn new(spec: Module, hub_epoch: &str) -> Self {
        let active = Arc::new(AtomicBool::new(false));
        let admission = Arc::new(AtomicU64::new(0));
        let commands = crate::hub::ModuleAdmission::new(active.clone(), admission.clone());
        Self {
            spec,
            generation: Arc::new(Mutex::new(None)),
            active,
            terminal: false,
            resume_after_signal: false,
            catalogue: Arc::new(AtomicU32::new(1)),
            admission,
            description: None,
            identities: std::collections::BTreeSet::new(),
            commands,
            candidate: None,
            generations: std::collections::BTreeSet::new(),
            parts: Vec::new(),
            installed_parts: Arc::from(Vec::<Vec<u8>>::new()),
            metadata: None,
            metadata_incomplete: AtomicBool::new(false),
            metadata_ready: AtomicBool::new(false),
            next_part: 0,
            total_parts: 0,
            sequence: 0,
            waiting: Vec::new(),
            discontinuities: BTreeMap::new(),
            last_seen: std::time::Instant::now(),
            resync: None,
            resync_attempts: 0,
            resync_window: std::time::Instant::now(),
            description_started: None,
            last_rank: AtomicU64::new(0),
            hub_epoch: hub_epoch.to_owned(),
            health: health::Health::default(),
        }
    }
}
#[derive(Debug)]
pub struct HubMqtt;
impl HubMqtt {
    pub async fn start(
        hub: Hub,
        mut link: ModuleLink,
        specs: Vec<Module>,
        stop: CancellationToken,
    ) -> Result<(Gateway, JoinHandle<Result<()>>)> {
        ensure!(specs.len() <= 32, "owner bound");
        moli_modules::Layout {
            mode: moli_modules::Mode::Merged,
            modules: specs.clone(),
            groups: vec![],
        }
        .plan()?;
        let hub_epoch = moli_modules::wire::nonce()?;
        let owned = hub.hub_output(stop.clone())?;
        let mut owners = BTreeMap::new();
        for spec in specs {
            if let Some(native) = hub.driver_facade(&InstanceId::from(spec.id.as_str())) {
                native.bind_schema(&hub_epoch, &spec.id, &spec.source_ref)?;
            }
            ensure!(
                spec.enabled
                    && owners
                        .insert(spec.id.clone(), Owner::new(spec, &hub_epoch))
                        .is_none(),
                "duplicate/inactive owner"
            );
        }
        for filter in ["in", "res", "req", "val", "meta", "evt", "avail"] {
            link.subscribe(&format!("moli/v1/{filter}/+")).await?;
        }
        link.subscribe("moli/v1/sys/$hub").await?;
        let publisher = link.publisher();
        let (events, _) = broadcast::channel(64);
        let pending = Arc::new(Mutex::new(BTreeMap::new()));
        let gateway = Gateway::new(
            publisher.clone(),
            events,
            owners.keys().cloned().collect(),
            stop.clone(),
        );
        let mut endpoints = JoinSet::new();
        let mut prepared = Vec::new();
        for owner in owners.values() {
            prepared.push(endpoint::Endpoint {
                hub: hub.clone(),
                module: owner.spec.id.clone(),
                generation: owner.generation.clone(),
                active: owner.active.clone(),
                catalogue: owner.catalogue.clone(),
                admission: owner.admission.clone(),
                rx: hub.module_receiver(
                    &InstanceId::from(owner.spec.id.as_str()),
                    &owner.spec.kind,
                    owner.commands.clone(),
                )?,
                publisher: publisher.clone(),
                pending: pending.clone(),
                routes: gateway.routes.clone(),
                stop: stop.clone(),
            });
        }
        // There are no fallible constructors after the first endpoint starts.
        for endpoint in prepared {
            endpoints.spawn(endpoint::run(endpoint));
        }
        let actor = Actor {
            owned_waiting: std::collections::VecDeque::new(),
            owned,
            hub,
            link,
            owners,
            publisher,
            pending,
            gateway: gateway.clone(),
            endpoints,
            requests: JoinSet::new(),
            rank: AtomicU64::new(0),
            sys_rank: AtomicU64::new(0),
            hub_epoch,
            last_beat: std::time::Instant::now(),
            stop,
            link_live: true,
            closing: false,
            failed: false,
        };
        Ok((gateway, tokio::spawn(actor.run())))
    }
}
struct Actor {
    owned_waiting: std::collections::VecDeque<OwnedOutput>,
    owned: tokio::sync::mpsc::Receiver<OwnedOutput>,
    hub: Hub,
    link: ModuleLink,
    owners: BTreeMap<String, Owner>,
    publisher: LinkPublisher,
    pending: Arc<Mutex<BTreeMap<String, Pending>>>,
    gateway: Gateway,
    endpoints: JoinSet<()>,
    requests: JoinSet<()>,
    rank: AtomicU64,
    sys_rank: AtomicU64,
    hub_epoch: String,
    last_beat: std::time::Instant,
    stop: CancellationToken,
    link_live: bool,
    closing: bool,
    failed: bool,
}
impl Actor {
    fn close_admission(&mut self) {
        if self.stop.is_cancelled() && !self.closing {
            self.gateway.close();
            for owner in self.owners.values() {
                if let Some(native) = self
                    .hub
                    .driver_facade(&InstanceId::from(owner.spec.id.as_str()))
                {
                    native.stop_observations();
                }
            }
            self.closing = true;
            for owner in self.owners.values_mut() {
                if let Some(batch) = owner.metadata.take() {
                    batch.cancel.cancel();
                }
            }
        }
    }
    fn lose_sources(&mut self) {
        for owner in self.owners.values_mut() {
            let before = self.rank.load(Ordering::Acquire);
            if !owner.terminal {
                owner.health.lost_reason = Some(if self.link_live { "arret" } else { "courtier" });
            }
            ingest::lost(&self.hub, owner, &self.publisher, &self.rank);
            let after = self.rank.load(Ordering::Acquire);
            if after != before {
                owner.last_rank.store(after, Ordering::Release);
            }
            self.gateway
                .record(owner, owner.last_rank.load(Ordering::Acquire));
        }
    }
    fn owned_packet(&mut self, output: OwnedOutput) {
        match owned::export(self, output) {
            Ok(Some(output)) if self.owned_waiting.len() < moli_modules::wire::MAX_POINTS => {
                self.owned_waiting.push_back(output);
            }
            Ok(None) => {}
            _ => {
                self.failed = true;
                self.stop.cancel();
            }
        }
    }
    fn tick(&mut self) {
        self.hub.collect_native_sends();
        if !self.closing {
            for _ in 0..self.owned_waiting.len().min(64) {
                if let Some(output) = self.owned_waiting.pop_front() {
                    self.owned_packet(output);
                }
            }
        }

        let mut changed = false;
        for owner in self.owners.values_mut() {
            let before = recovery::state(owner);
            let rank_before = self.rank.load(Ordering::Acquire);
            if owner
                .candidate
                .as_ref()
                .is_some_and(|candidate| std::time::Instant::now() >= candidate.deadline)
            {
                ingest::lost(&self.hub, owner, &self.publisher, &self.rank);
            } else {
                recovery::tick(&self.hub, owner, &self.publisher, &self.rank);
            }
            health::tick(
                &self.hub,
                owner,
                &self.publisher,
                &self.rank,
                std::time::Instant::now(),
            );
            notify_facade_schema(&self.hub, owner);
            changed |= before != recovery::state(owner);
            let rank_after = self.rank.load(Ordering::Acquire);
            if rank_after != rank_before {
                owner.last_rank.store(rank_after, Ordering::Release);
            }
            if before != recovery::state(owner) || rank_after != rank_before {
                self.gateway
                    .record(owner, owner.last_rank.load(Ordering::Acquire));
            }
        }
        discontinuity::flush(self);
        if changed {
            let _ = self.system("health");
        }
        if self.last_beat.elapsed() >= recovery::HUB_BEAT {
            self.last_beat = std::time::Instant::now();
            let _ = self.system("beat");
        }
    }
    fn system(&self, kind: &str) -> Result<()> {
        let common = serde_json::json!({"v":1,"hub_epoch":self.hub_epoch,
            "broker":{"healthy":self.link_live},"beat_ms":recovery::HUB_BEAT.as_millis(),
            "timeout_ms":recovery::HUB_TIMEOUT.as_millis()});
        if kind == "beat" {
            let ranks: BTreeMap<_, _> = self
                .owners
                .values()
                .map(|owner| {
                    (
                        owner.spec.id.clone(),
                        owner.last_rank.load(Ordering::Acquire),
                    )
                })
                .collect();
            let mut frame = common;
            frame["kind"] = "beat".into();
            frame["rank"] = next_rank(&self.sys_rank)?.into();
            frame["ranks"] = serde_json::to_value(ranks)?;
            return publish_ranked(&self.publisher, "sys", "$hub", &frame);
        }
        let modules: Vec<_> = self.owners.values().map(|owner| serde_json::json!({
            "module":owner.spec.id,"generation":owner.generation.lock().ok().and_then(|g|g.clone()),
            "state":recovery::state(owner)
        })).collect();
        // Long module identifiers must still fit the 4096-byte hard bound.
        // The first start is sys rank 1; subsequent pages are health messages.
        let pages: Vec<_> = if modules.is_empty() {
            vec![modules.as_slice()]
        } else {
            modules.chunks(16).collect()
        };
        for (index, chunk) in pages.iter().enumerate() {
            let mut frame = common.clone();
            frame["kind"] = if kind == "start" && index > 0 {
                "health"
            } else {
                kind
            }
            .into();
            frame["rank"] = next_rank(&self.sys_rank)?.into();
            frame["modules"] = serde_json::to_value(*chunk)?;
            frame["index"] = index.into();
            frame["total"] = pages.len().into();
            publish_ranked(&self.publisher, "sys", "$hub", &frame)?;
        }
        Ok(())
    }
    fn packet(&mut self, packet: moli_courtier::Message) {
        let family = packet
            .topic
            .strip_prefix("moli/v1/")
            .and_then(|topic| topic.split_once('/'))
            .map(|(family, _)| family);
        if matches!(family, Some("val" | "meta" | "evt" | "avail" | "sys")) {
            self.gateway.forward(packet);
            return;
        }
        if let Some(session) = packet.topic.strip_prefix("moli/v1/req/") {
            self.request_packet(session, &packet.body);
            return;
        }
        if let Some(id) = packet.topic.strip_prefix("moli/v1/in/") {
            if let Some(owner) = self.owners.get_mut(id)
                && let Ok(frame) = Frame::decode(&packet.body)
            {
                let retired = retired_generation(owner, id, &frame);
                let mut output_closed = false;
                let before = recovery::state(owner);
                let rank_before = self.rank.load(Ordering::Acquire);
                if transition::interleaved(owner, &frame) {
                    if let Frame::Occur {
                        generation,
                        sequence,
                        ..
                    } = &frame
                    {
                        let _ = next_rank(&self.sys_rank).and_then(|rank| publish(&self.publisher,"sys","$hub",&serde_json::json!({"v":1,"kind":"health","hub_epoch":self.hub_epoch,"rank":rank,"discontinuity":{"module":id,"generation":generation,"first":sequence,"last":sequence,"reason":"catalogue_transition"}})));
                    }
                    ingest::lost(&self.hub, owner, &self.publisher, &self.rank);
                } else if !incarnation::recover_prefix(
                    &self.hub,
                    owner,
                    &frame,
                    &self.publisher,
                    &self.rank,
                ) && ingest::current(owner, &frame)
                    && let Err(error) =
                        ingest::apply(&self.hub, owner, frame, &self.publisher, &self.rank)
                {
                    if error.is::<OutputClosed>() {
                        output_closed = true;
                    } else if owner.candidate.is_some() {
                        ingest::lost(&self.hub, owner, &self.publisher, &self.rank);
                    } else {
                        recovery::request(&self.hub, owner, true, &self.publisher, &self.rank);
                    }
                }
                let _ = health::reconcile(
                    &self.hub,
                    owner,
                    &self.publisher,
                    &self.rank,
                    std::time::Instant::now(),
                );
                let rank_after = self.rank.load(Ordering::Acquire);
                if rank_after != rank_before {
                    owner.last_rank.store(rank_after, Ordering::Release);
                }
                notify_facade_schema(&self.hub, owner);
                self.gateway
                    .record(owner, owner.last_rank.load(Ordering::Acquire));
                if before != recovery::state(owner) {
                    let _ = self.system("health");
                }
                if let Some((generation, all)) = retired {
                    self.retire(Some(id), if all { None } else { Some(generation.as_str()) });
                }
                if output_closed {
                    self.close_output();
                }
            }
            discontinuity::flush(self);
            return;
        }
        if let Some(id) = packet.topic.strip_prefix("moli/v1/res/") {
            if self.owners.contains_key(id) {
                self.result(id, &packet.body);
            } else {
                self.gateway.forward(packet);
            }
        }
    }
    fn request_packet(&mut self, session: &str, body: &[u8]) {
        if self.closing {
            return;
        }
        let context = requests::Dispatch {
            gateway: &self.gateway,
            hub: &self.hub,
            owners: &self.owners,
            publisher: &self.publisher,
            rank: &self.rank,
        };
        if requests::dispatch(&context, &mut self.requests, session, body).is_err() {
            requests::refuse(&self.gateway, &self.publisher, session, body);
        }
        for owner in self.owners.values() {
            self.gateway
                .record(owner, owner.last_rank.load(Ordering::Acquire));
        }
    }
    fn retire(&self, module: Option<&str>, generation: Option<&str>) {
        let retired = if let Ok(mut pending) = self.pending.lock() {
            let ids: Vec<_> = pending
                .iter()
                .filter(|(_, p)| {
                    module.is_none_or(|m| p.module == m)
                        && generation.is_none_or(|g| p.generation == g)
                })
                .map(|(id, _)| id.clone())
                .collect();
            ids.into_iter()
                .filter_map(|id| pending.remove(&id).map(|p| (id, p)))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        for (id, pending) in retired {
            let late = std::time::Instant::now() >= pending.deadline || pending.reply.is_closed();
            let _ = pending.reply.send(Issue::Uncertain);
            self.hub.module_complete(
                crate::ModuleCompletion {
                    id,
                    module: pending.module,
                    generation: pending.generation,
                    point: pending.point,
                    status: Issue::Uncertain,
                    late,
                    acquired_ms: moli_core::now_ms(),
                },
                pending.metadata,
                pending.value,
                pending.started,
            );
        }
    }
    fn result(&self, owner: &str, bytes: &[u8]) {
        let Ok(Frame::Result {
            module,
            generation,
            id,
            status,
            ..
        }) = Frame::decode(bytes)
        else {
            return;
        };
        if module != owner {
            return;
        }
        if let Ok(mut pending) = self.pending.lock()
            && pending
                .get(&id)
                .is_some_and(|p| p.module == module && p.generation == generation)
            && let Some(pending) = pending.remove(&id)
        {
            let late = std::time::Instant::now() >= pending.deadline || pending.reply.is_closed();
            let _ = pending.reply.send(status);
            self.hub.module_complete(
                crate::ModuleCompletion {
                    id,
                    module,
                    generation,
                    point: pending.point,
                    status,
                    late,
                    acquired_ms: moli_core::now_ms(),
                },
                pending.metadata,
                pending.value,
                pending.started,
            );
        }
    }
    fn next_metadata(&self) -> Option<std::time::Instant> {
        self.owners
            .values()
            .filter_map(|owner| owner.metadata.as_ref().map(outbound::Metadata::due))
            .min()
    }
    fn step_metadata(&mut self) -> Result<()> {
        if self.stop.is_cancelled() {
            self.close_admission();
            return Ok(());
        }
        if let Some(owner) = self
            .owners
            .values_mut()
            .filter(|owner| owner.metadata.is_some())
            .min_by_key(|owner| owner.metadata.as_ref().map(outbound::Metadata::due))
        {
            let result = outbound::step(owner, &self.publisher);
            notify_facade_schema(&self.hub, owner);
            result?;
        }
        Ok(())
    }
    fn close_output(&mut self) {
        self.link_live = false;
        self.stop.cancel();
        self.lose_sources();
        self.retire(None, None);
    }
    async fn run(mut self) -> Result<()> {
        if self.system("start").is_err() {
            self.failed = true;
            self.stop.cancel();
        }
        let mut pulse = tokio::time::interval(std::time::Duration::from_millis(20));
        loop {
            if self.rank.load(Ordering::Acquire) == u64::MAX
                || self.sys_rank.load(Ordering::Acquire) == u64::MAX
            {
                self.stop.cancel();
            }
            self.close_admission();
            if self.closing
                && self.endpoints.is_empty()
                && self.requests.is_empty()
                && self.pending.lock().is_ok_and(|pending| pending.is_empty())
                && self.hub.module_in_flight() == 0
            {
                break;
            }
            let metadata_due = self.next_metadata();
            tokio::select! {
                ()=tokio::time::sleep_until(tokio::time::Instant::from_std(metadata_due.unwrap_or_else(std::time::Instant::now))),if !self.closing && metadata_due.is_some()=>{if self.step_metadata().is_err(){self.close_output();}},
                event=self.owned.recv(),if !self.closing=>{if let Some(event)=event {self.owned_packet(event);}},
                joined=self.endpoints.join_next(),if !self.endpoints.is_empty()=>{if joined.is_some_and(|r|r.is_err()){self.failed=true;self.stop.cancel();}},
                joined=self.requests.join_next(),if !self.requests.is_empty()=>{if joined.is_some_and(|r|r.is_err()){self.failed=true;self.stop.cancel();}},
                _=pulse.tick()=>self.tick(),
                packet=self.link.recv(),if self.link_live=>if let Ok(packet) = packet { self.packet(packet) } else {self.close_output();}
            }
            // Ready network/cache operations need not suspend. Let observers
            // run between complete turns, after the acquired work is handled.
            tokio::task::yield_now().await;
        }
        self.lose_sources();
        let flushed = self.link.flush_disconnect().await;
        ensure!(!self.failed, "owned MQTT actor failed");
        flushed
    }
}
fn notify_facade_schema(hub: &Hub, owner: &Owner) {
    let Some(native) = hub.driver_facade(&InstanceId::from(owner.spec.id.as_str())) else {
        return;
    };
    let Some(generation) = owner.generation.lock().ok().and_then(|g| g.clone()) else {
        return;
    };
    let state = if owner.terminal {
        legacy::SchemaState::Terminal
    } else if owner.metadata_incomplete.load(Ordering::Acquire) {
        legacy::SchemaState::Incomplete
    } else if owner.metadata_ready.load(Ordering::Acquire) {
        legacy::SchemaState::Ready
    } else {
        legacy::SchemaState::Waiting
    };
    native.schema_level(
        legacy::SchemaIdentity {
            epoch: owner.hub_epoch.clone(),
            module: owner.spec.id.clone(),
            source: owner.spec.source_ref.clone(),
            generation,
            catalogue: owner.catalogue.load(Ordering::Acquire),
        },
        state,
    );
}
fn retired_generation(owner: &Owner, id: &str, frame: &Frame) -> Option<(String, bool)> {
    let Frame::Lost {
        module, generation, ..
    } = frame
    else {
        return None;
    };
    (module == id).then(|| {
        (
            generation.clone(),
            owner
                .generation
                .lock()
                .ok()
                .and_then(|current| current.clone())
                .as_deref()
                == Some(generation.as_str())
                || owner
                    .candidate
                    .as_ref()
                    .is_some_and(|candidate| candidate.generation == *generation),
        )
    })
}
fn publish(publisher: &LinkPublisher, kind: &str, id: &str, value: &impl Serialize) -> Result<()> {
    match enqueue(publisher, kind, id, value) {
        moli_modules::link::Publication::Admitted => Ok(()),
        moli_modules::link::Publication::Refused => Err(OutputRefused.into()),
        moli_modules::link::Publication::Closed => Err(OutputClosed.into()),
    }
}
#[derive(Debug)]
struct OutputRefused;
impl std::fmt::Display for OutputRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MQTT output not admitted")
    }
}
impl std::error::Error for OutputRefused {}
#[derive(Debug)]
struct OutputClosed;
impl std::fmt::Display for OutputClosed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MQTT output closed")
    }
}
impl std::error::Error for OutputClosed {}

fn enqueue(
    publisher: &LinkPublisher,
    kind: &str,
    id: &str,
    value: &impl Serialize,
) -> moli_modules::link::Publication {
    match serde_json::to_vec(value) {
        Ok(bytes) if bytes.len() <= 4096 => {
            let decision = publisher.admit(&topic(kind, id), &bytes);
            #[cfg(any(test, feature = "facade-contract-test"))]
            probe::exported(id, kind, &bytes, decision);
            decision
        }
        _ => moli_modules::link::Publication::Refused,
    }
}
fn publish_ranked(
    publisher: &LinkPublisher,
    kind: &str,
    id: &str,
    value: &impl Serialize,
) -> Result<()> {
    match enqueue(publisher, kind, id, value) {
        moli_modules::link::Publication::Admitted | moli_modules::link::Publication::Refused => {
            Ok(())
        }
        moli_modules::link::Publication::Closed => Err(OutputClosed.into()),
    }
}
fn next_rank(rank: &AtomicU64) -> Result<u64> {
    let mut previous = rank.load(Ordering::Acquire);
    loop {
        let next = previous
            .checked_add(1)
            .ok_or_else(|| anyhow::anyhow!("rank exhausted"))?;
        match rank.compare_exchange_weak(previous, next, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => return Ok(next),
            Err(actual) => previous = actual,
        }
    }
}
#[cfg(test)]
mod tests;

#[cfg(test)]
mod recovery_tests;
