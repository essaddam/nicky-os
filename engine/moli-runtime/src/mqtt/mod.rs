//! Official RAM ingress and guarded dispatch for the explicit fixture vertical.
mod endpoint;
mod ingest;
mod requests;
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
        atomic::{AtomicBool, AtomicU64, Ordering},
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
    session: String,
    epoch: String,
    id: String,
}
struct Pending {
    module: String,
    generation: String,
    reply: oneshot::Sender<Issue>,
}
struct Owner {
    spec: Module,
    generation: Arc<Mutex<Option<String>>>,
    active: Arc<AtomicBool>,
    terminal: bool,
    description: Option<Description>,
    identities: std::collections::BTreeSet<PointId>,
    parts: Vec<Vec<u8>>,
    next_part: u16,
    total_parts: u16,
    sequence: u64,
    waiting: Vec<Frame>,
    last_seen: std::time::Instant,
}
impl Owner {
    fn new(spec: Module) -> Self {
        Self {
            spec,
            generation: Arc::new(Mutex::new(None)),
            active: Arc::new(AtomicBool::new(false)),
            terminal: false,
            description: None,
            identities: std::collections::BTreeSet::new(),
            parts: Vec::new(),
            next_part: 0,
            total_parts: 0,
            sequence: 0,
            waiting: Vec::new(),
            last_seen: std::time::Instant::now(),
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
        let mut owners = BTreeMap::new();
        for spec in specs {
            ensure!(
                spec.enabled && owners.insert(spec.id.clone(), Owner::new(spec)).is_none(),
                "duplicate/inactive owner"
            );
        }
        for filter in ["in", "res", "req", "val", "meta"] {
            link.subscribe(&format!("moli/v1/{filter}/+")).await?;
        }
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
                module: owner.spec.id.clone(),
                generation: owner.generation.clone(),
                active: owner.active.clone(),
                rx: hub.module_receiver(&InstanceId::from(owner.spec.id.as_str()))?,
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
            hub,
            link,
            owners,
            publisher,
            pending,
            gateway: gateway.clone(),
            endpoints,
            requests: JoinSet::new(),
            rank: AtomicU64::new(0),
            stop,
            link_live: true,
            closing: false,
            failed: false,
        };
        Ok((gateway, tokio::spawn(actor.run())))
    }
}
struct Actor {
    hub: Hub,
    link: ModuleLink,
    owners: BTreeMap<String, Owner>,
    publisher: LinkPublisher,
    pending: Arc<Mutex<BTreeMap<String, Pending>>>,
    gateway: Gateway,
    endpoints: JoinSet<()>,
    requests: JoinSet<()>,
    rank: AtomicU64,
    stop: CancellationToken,
    link_live: bool,
    closing: bool,
    failed: bool,
}
impl Actor {
    fn close_admission(&mut self) {
        if self.stop.is_cancelled() && !self.closing {
            self.gateway.close();
            self.closing = true;
        }
    }
    fn lose_sources(&mut self) {
        for owner in self.owners.values_mut() {
            ingest::lost(&self.hub, owner, &self.publisher, &self.rank);
            self.gateway
                .record(owner, self.rank.load(Ordering::Acquire));
        }
    }
    fn tick(&mut self) {
        for owner in self.owners.values_mut() {
            if owner.active.load(Ordering::Acquire)
                && owner.last_seen.elapsed() > std::time::Duration::from_secs(3)
            {
                ingest::lost(&self.hub, owner, &self.publisher, &self.rank);
                self.gateway
                    .record(owner, self.rank.load(Ordering::Acquire));
            }
        }
    }
    fn packet(&mut self, packet: moli_courtier::Message) {
        if packet.topic.starts_with("moli/v1/val/") || packet.topic.starts_with("moli/v1/meta/") {
            self.gateway.forward(packet);
            return;
        }
        if let Some(session) = packet.topic.strip_prefix("moli/v1/req/") {
            if !self.closing {
                let context = requests::Dispatch {
                    gateway: &self.gateway,
                    hub: &self.hub,
                    owners: &self.owners,
                    publisher: &self.publisher,
                    rank: &self.rank,
                };
                if requests::dispatch(&context, &mut self.requests, session, &packet.body).is_err()
                {
                    requests::refuse(&self.gateway, &self.publisher, session, &packet.body);
                }
            }
            return;
        }
        if let Some(id) = packet.topic.strip_prefix("moli/v1/in/") {
            if let Some(owner) = self.owners.get_mut(id)
                && let Ok(frame) = Frame::decode(&packet.body)
            {
                if ingest::current(owner, &frame)
                    && ingest::apply(&self.hub, owner, frame, &self.publisher, &self.rank).is_err()
                {
                    ingest::lost(&self.hub, owner, &self.publisher, &self.rank);
                }
                self.gateway
                    .record(owner, self.rank.load(Ordering::Acquire));
            }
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
            let _ = pending.reply.send(status);
        }
    }
    async fn run(mut self) -> Result<()> {
        let mut pulse = tokio::time::interval(std::time::Duration::from_millis(20));
        loop {
            if self.rank.load(Ordering::Acquire) == u64::MAX {
                self.stop.cancel();
            }
            self.close_admission();
            if self.closing && self.endpoints.is_empty() && self.requests.is_empty() {
                break;
            }
            tokio::select! {
                joined=self.endpoints.join_next(),if !self.endpoints.is_empty()=>{if joined.is_some_and(|r|r.is_err()){self.failed=true;self.stop.cancel();}},
                joined=self.requests.join_next(),if !self.requests.is_empty()=>{if joined.is_some_and(|r|r.is_err()){self.failed=true;self.stop.cancel();}},
                _=pulse.tick()=>self.tick(),
                packet=self.link.recv(),if self.link_live=>if let Ok(packet) = packet { self.packet(packet) } else {self.link_live=false;self.stop.cancel();self.lose_sources();}
            }
        }
        self.lose_sources();
        let flushed = self.link.flush_disconnect().await;
        ensure!(!self.failed, "owned MQTT actor failed");
        flushed
    }
}
fn publish(publisher: &LinkPublisher, kind: &str, id: &str, value: &impl Serialize) -> Result<()> {
    let bytes = serde_json::to_vec(value)?;
    ensure!(bytes.len() <= 4096, "official message bound");
    publisher.publish(&topic(kind, id), &bytes)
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
