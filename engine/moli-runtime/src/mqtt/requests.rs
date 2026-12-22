//! Server principals remain local Rust capabilities, never JSON fields.
use super::{
    Arc, AtomicU64, BTreeMap, CancellationToken, Frame, Hub, JoinSet, LinkPublisher, Mutex,
    Official, Ordering, Owner, PointId, Result, Route, Serialize, broadcast, enqueue, ensure,
    next_rank, publish, topic,
};
use crate::{CommandError, CommandPermit};
use moli_core::Origin;
use moli_courtier::Message;
use std::collections::BTreeSet;
#[path = "prefix.rs"]
mod prefix;
#[derive(Clone, Debug)]
pub struct ObserverContext {
    pub origin: Origin,
    pub actor: String,
    pub permit: CommandPermit,
}
struct SessionState {
    epoch: String,
    context: ObserverContext,
    closed: CancellationToken,
    used: Mutex<BTreeSet<String>>,
}
#[derive(Clone, Debug, Serialize)]
pub struct OwnerInfo {
    pub module: String,
    pub generation: Option<String>,
    pub sequence: u64,
    pub rank: u64,
    pub available: bool,
    pub state: String,
}
#[derive(Clone)]
pub struct Gateway {
    publisher: LinkPublisher,
    events: broadcast::Sender<Message>,
    sessions: Arc<Mutex<BTreeMap<String, Arc<SessionState>>>>,
    pub(super) routes: Arc<Mutex<BTreeMap<String, Route>>>,
    progress: Arc<Mutex<BTreeMap<String, OwnerInfo>>>,
    modules: Vec<String>,
    stop: CancellationToken,
}
impl std::fmt::Debug for Gateway {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Gateway")
            .field("modules", &self.modules)
            .finish_non_exhaustive()
    }
}
impl Gateway {
    pub(super) fn new(
        publisher: LinkPublisher,
        events: broadcast::Sender<Message>,
        modules: Vec<String>,
        stop: CancellationToken,
    ) -> Self {
        Self {
            publisher,
            events,
            sessions: Arc::new(Mutex::new(BTreeMap::new())),
            routes: Arc::new(Mutex::new(BTreeMap::new())),
            progress: Arc::new(Mutex::new(BTreeMap::new())),
            modules,
            stop,
        }
    }
    pub(super) fn forward(&self, message: Message) {
        let _ = self.events.send(message);
    }
    pub fn modules(&self) -> &[String] {
        &self.modules
    }
    pub fn owners(&self) -> Vec<OwnerInfo> {
        self.progress
            .lock()
            .map(|progress| progress.values().cloned().collect())
            .unwrap_or_default()
    }
    pub(super) fn record(&self, owner: &Owner, rank: u64) {
        if let Ok(mut progress) = self.progress.lock() {
            progress.insert(
                owner.spec.id.clone(),
                OwnerInfo {
                    module: owner.spec.id.clone(),
                    generation: owner.generation.lock().ok().and_then(|g| g.clone()),
                    sequence: owner.sequence,
                    rank,
                    available: owner.active.load(Ordering::Acquire),
                    state: super::recovery::state(owner).into(),
                },
            );
        }
    }
    pub fn enabled(&self) -> bool {
        !self.stop.is_cancelled()
    }
    pub fn open(&self, context: ObserverContext) -> Result<ObserverSession> {
        ensure!(self.enabled(), "modules offline");
        let epoch = moli_modules::wire::nonce()?;
        let mut sessions = self
            .sessions
            .lock()
            .map_err(|_| anyhow::anyhow!("session registry poisoned"))?;
        ensure!(sessions.len() < 32, "observer bound");
        let id = (0..32)
            .map(|n| format!("$observer_{n}"))
            .find(|id| !sessions.contains_key(id))
            .ok_or_else(|| anyhow::anyhow!("observer slots full"))?;
        let closed = CancellationToken::new();
        sessions.insert(
            id.clone(),
            Arc::new(SessionState {
                epoch: epoch.clone(),
                context,
                closed: closed.clone(),
                used: Mutex::new(BTreeSet::new()),
            }),
        );
        Ok(ObserverSession {
            id,
            epoch,
            gateway: self.clone(),
            receiver: self.events.subscribe(),
            closed,
            prefixes: prefix::Prefixes::default(),
        })
    }
    pub(super) fn close(&self) {
        if let Ok(sessions) = self.sessions.lock() {
            for session in sessions.values() {
                session.closed.cancel();
            }
        }
    }
}
pub struct ObserverSession {
    pub id: String,
    pub epoch: String,
    gateway: Gateway,
    receiver: broadcast::Receiver<Message>,
    closed: CancellationToken,
    prefixes: prefix::Prefixes,
}
impl std::fmt::Debug for ObserverSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ObserverSession").finish_non_exhaustive()
    }
}
impl ObserverSession {
    /// Decide delivery after the caller's subscription filter, immediately
    /// before writing. Any write failure must terminate and drop this session.
    /// Only exact duplicates of an incomplete metadata prefix are suppressed.
    pub fn deliver(&mut self, message: &Message) -> Result<bool> {
        ensure!(!self.closed.is_cancelled(), "observer rupture");
        let result = if self.accepts_subscription(&message.topic) {
            self.prefixes.deliver(message)
        } else {
            Err(anyhow::anyhow!("observer delivery scope"))
        };
        if result.is_err() {
            self.prefixes.clear();
            self.closed.cancel();
        }
        result
    }
    pub fn accepts_subscription(&self, topic: &str) -> bool {
        moli_courtier::Role::Observer {
            session: self.id.clone(),
            modules: self.gateway.modules.clone(),
        }
        .permits(topic, false)
    }
    pub fn request_topic(&self) -> String {
        topic("req", &self.id)
    }
    pub fn publish(&self, topic: &str, bytes: &[u8], retained: bool) -> Result<()> {
        ensure!(
            !retained
                && topic == self.request_topic()
                && self.gateway.enabled()
                && !self.closed.is_cancelled(),
            "observer publication refused"
        );
        ensure!(
            matches!(
                Frame::decode(bytes)?,
                Frame::Request { .. } | Frame::Snapshot { .. }
            ),
            "observer frame refused"
        );
        self.gateway.publisher.publish(topic, bytes)
    }
    pub async fn recv(&mut self) -> Result<Message> {
        loop {
            let message = tokio::select! {biased; () = self.closed.cancelled()=>Err(observer_shutdown_error("session closed", "observer rupture")), () = self.gateway.stop.cancelled()=>Err(observer_shutdown_error("Hub stopped", "modules offline")),event=self.receiver.recv()=>event.map_err(|error|observer_channel_error(&error))};
            let message = match message {
                Ok(message) => message,
                Err(error) => {
                    self.prefixes.clear();
                    self.closed.cancel();
                    return Err(error);
                }
            };
            if self.accepts_subscription(&message.topic) {
                if message.topic == topic("res", &self.id)
                    && serde_json::from_slice::<serde_json::Value>(&message.body)
                        .ok()
                        .and_then(|v| v["epoch"].as_str().map(str::to_owned))
                        .as_deref()
                        != Some(self.epoch.as_str())
                {
                    continue;
                }
                return Ok(message);
            }
        }
    }
}
fn observer_channel_error(error: &broadcast::error::RecvError) -> anyhow::Error {
    #[cfg(any(test, feature = "facade-contract-test"))]
    {
        anyhow::Error::new(error.clone()).context("observer rupture")
    }
    #[cfg(not(any(test, feature = "facade-contract-test")))]
    {
        let _ = error;
        anyhow::anyhow!("observer rupture")
    }
}
fn observer_shutdown_error(detail: &'static str, summary: &'static str) -> anyhow::Error {
    #[cfg(any(test, feature = "facade-contract-test"))]
    {
        anyhow::anyhow!(detail).context(summary)
    }
    #[cfg(not(any(test, feature = "facade-contract-test")))]
    {
        let _ = detail;
        anyhow::anyhow!(summary)
    }
}
impl Drop for ObserverSession {
    fn drop(&mut self) {
        if let Ok(mut sessions) = self.gateway.sessions.lock()
            && sessions
                .get(&self.id)
                .is_some_and(|session| session.epoch == self.epoch)
            && let Some(session) = sessions.remove(&self.id)
        {
            session.closed.cancel();
        }
        if let Ok(mut routes) = self.gateway.routes.lock() {
            routes.retain(|_, route| route.session != self.id || route.epoch != self.epoch);
        }
    }
}
pub(super) fn reserve_route(
    routes: &mut BTreeMap<String, Route>,
    correlation: String,
    route: Route,
) -> Result<()> {
    ensure!(
        routes.len() < 64 && !routes.contains_key(&correlation),
        "result route bound/duplicate"
    );
    routes.insert(correlation, route);
    Ok(())
}
pub(super) struct Dispatch<'a> {
    pub gateway: &'a Gateway,
    pub hub: &'a Hub,
    pub owners: &'a BTreeMap<String, Owner>,
    pub publisher: &'a LinkPublisher,
    pub rank: &'a AtomicU64,
}
pub(super) fn dispatch(
    dispatch: &Dispatch<'_>,
    tasks: &mut JoinSet<()>,
    session: &str,
    bytes: &[u8],
) -> Result<()> {
    let gateway = dispatch.gateway;
    let context = gateway
        .sessions
        .lock()
        .map_err(|_| anyhow::anyhow!("session registry poisoned"))?
        .get(session)
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("unknown session"))?;
    ensure!(!context.closed.is_cancelled(), "closed session");
    let frame = Frame::decode(bytes)?;
    let (Frame::Request { epoch, id, .. } | Frame::Snapshot { epoch, id, .. }) = &frame else {
        return Err(anyhow::anyhow!("not a request"));
    };
    ensure!(epoch == &context.epoch, "stale observer epoch");
    ensure!(
        moli_courtier::identifier(id) && id.len() <= 32,
        "request ID bound"
    );
    {
        let mut used = context
            .used
            .lock()
            .map_err(|_| anyhow::anyhow!("session poisoned"))?;
        ensure!(
            used.len() < 128 && used.insert(id.clone()),
            "duplicate/request bound"
        );
    }
    match frame {
        Frame::Snapshot { id, .. } => snapshot(dispatch, &context, session, &id),
        frame @ Frame::Request { .. } => {
            dispatch_request(dispatch, tasks, session, &context, frame)
        }
        _ => Err(anyhow::anyhow!("not a request")),
    }
}

fn snapshot(
    dispatch: &Dispatch<'_>,
    context: &SessionState,
    session: &str,
    id: &str,
) -> Result<()> {
    let Dispatch {
        hub,
        owners,
        publisher,
        rank,
        ..
    } = *dispatch;
    #[cfg(any(test, feature = "facade-contract-test"))]
    let _probe_step = owners
        .values()
        .find_map(|owner| super::probe::step(&owner.spec.source_ref));
    for owner in owners.values() {
        #[cfg(any(test, feature = "facade-contract-test"))]
        super::health::probe_snapshot(owner, id, "before");
        if let Some(description) = &owner.description {
            for (index, chunk) in owner.installed_parts.iter().enumerate() {
                publish(
                    publisher,
                    "meta",
                    &owner.spec.id,
                    &Frame::Describe {
                        v: 1,
                        module: owner.spec.id.clone(),
                        generation: owner
                            .generation
                            .lock()
                            .ok()
                            .and_then(|g| g.clone())
                            .unwrap_or_default(),
                        catalogue: owner.catalogue.load(Ordering::Acquire),
                        index: u16::try_from(index)?,
                        total: u16::try_from(owner.installed_parts.len())?,
                        bytes: chunk.clone(),
                    },
                )?;
            }
            if let Some(metadata) = &owner.metadata {
                metadata.cancel.cancel();
            }
            owner.metadata_incomplete.store(false, Ordering::Release);
            // Schema admission is independent from successful state completion.
            owner.metadata_ready.store(true, Ordering::Release);
            for device in &description.devices {
                for spec in &device.points {
                    let point = PointId::new(&device.id, &spec.key);
                    if !context.context.permit.allows(&point) {
                        continue;
                    }
                    if let Some((value, stamp)) = hub.module_present(&point) {
                        if owner
                            .generation
                            .lock()
                            .ok()
                            .and_then(|g| g.clone())
                            .as_deref()
                            != Some(stamp.generation.as_str())
                        {
                            continue;
                        }
                        let position = next_rank(rank)?;
                        owner.last_rank.store(position, Ordering::Release);
                        publish(
                            publisher,
                            "val",
                            &owner.spec.id,
                            &Official {
                                v: 1,
                                rank: position,
                                point,
                                value,
                                stamp,
                                available: super::health::available(
                                    owner,
                                    &device.id,
                                    std::time::Instant::now(),
                                ),
                            },
                        )?;
                    }
                }
            }
        }
    }
    #[cfg(any(test, feature = "facade-contract-test"))]
    for owner in owners.values() {
        super::health::probe_snapshot(owner, id, "after");
    }
    publish(
        publisher,
        "res",
        session,
        &serde_json::json!({"v":1,"request_id":id,"epoch":context.epoch,"status":"snapshot","rank":rank.load(Ordering::Acquire)}),
    )
}

fn dispatch_request(
    dispatch: &Dispatch<'_>,
    tasks: &mut JoinSet<()>,
    session: &str,
    context: &SessionState,
    frame: Frame,
) -> Result<()> {
    let Dispatch {
        hub,
        owners,
        publisher,
        gateway,
        ..
    } = *dispatch;
    let Frame::Request {
        id,
        point,
        value,
        generation,
        catalogue,
        ..
    } = frame
    else {
        unreachable!()
    };
    ensure!(tasks.len() < 64, "request capacity");
    let (device, _) = point
        .split()
        .ok_or_else(|| anyhow::anyhow!("invalid point"))?;
    let instance = device
        .as_str()
        .split_once(':')
        .map(|(id, _)| id)
        .ok_or_else(|| anyhow::anyhow!("invalid device"))?;
    let owner = owners
        .get(instance)
        .ok_or_else(|| anyhow::anyhow!("request outside fixture scope"))?;
    ensure!(
        catalogue == owner.catalogue.load(Ordering::Acquire)
            && owner.active.load(Ordering::Acquire)
            && owner
                .generation
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .as_deref()
                == Some(generation.as_str()),
        "stale request generation/catalogue"
    );
    let permit = request_permit(owner, context, &generation);
    let correlation = moli_modules::wire::nonce()?;
    {
        let mut routes = gateway
            .routes
            .lock()
            .map_err(|_| anyhow::anyhow!("route registry poisoned"))?;
        reserve_route(
            &mut routes,
            correlation.clone(),
            Route {
                emitted: false,
                session: session.to_owned(),
                epoch: context.epoch.clone(),
                id: id.clone(),
            },
        )?;
    }
    let routes = gateway.routes.clone();
    let epoch = context.epoch.clone();
    let origin = context.context.origin;
    let actor = context.context.actor.clone();
    let hub = hub.clone();
    let publisher = publisher.clone();
    let session = session.to_owned();
    tasks.spawn(async move {
        // The existing Hub performs validation, guard, approval and
        // local durable G18 operations. Only registered external owners
        // have a MQTT CommandRequest endpoint; no fictitious Hub adapter.
        let result=hub.command_correlated_with_permit(&point,value,origin,Some(actor),Some(correlation.clone()),permit).await;
        let held = matches!(&result, Err(CommandError::NeedsApproval { .. }));
        let route = if let Ok(mut routes) = routes.lock() {
            if held {
                if !routes.contains_key(&correlation) { return; }
                None
            } else { let Some(route) = routes.remove(&correlation) else { return; }; Some(route) }
        } else { return; };
        let emitted = route.is_some_and(|route| route.emitted);
        let body = match result {
            Err(CommandError::NeedsApproval { id: approval, .. }) => serde_json::json!({"v":1,"request_id":id,"epoch":epoch,"status":"retenue","approval":approval,"sent":false,"state_confirmed":false}),
            _ if emitted => serde_json::json!({"v":1,"request_id":id,"epoch":epoch,"status":"incertain","reason":"outcome_missing","sent":null,"state_confirmed":false}),
            Err(CommandError::AccessDenied | CommandError::UnknownPoint | CommandError::ReadOnly | CommandError::Invalid(_)) => serde_json::json!({"v":1,"request_id":id,"epoch":epoch,"status":"refuse","reason":"refused","sent":false,"state_confirmed":false}),
            _ => serde_json::json!({"v":1,"request_id":id,"epoch":epoch,"status":"non_envoye","reason":"not_sent","sent":false,"state_confirmed":false}),
        };
        let _ = publish(&publisher,"res",&session,&body);
    });
    Ok(())
}

pub(super) fn refuse(gateway: &Gateway, publisher: &LinkPublisher, session: &str, bytes: &[u8]) {
    let Some(context) = gateway
        .sessions
        .lock()
        .ok()
        .and_then(|sessions| sessions.get(session).cloned())
    else {
        return;
    };
    let Ok(frame) = Frame::decode(bytes) else {
        return;
    };
    let (Frame::Request { id, epoch, .. } | Frame::Snapshot { id, epoch, .. }) = frame else {
        return;
    };
    if epoch != context.epoch || context.closed.is_cancelled() {
        return;
    }
    let admission = enqueue(
        publisher,
        "res",
        session,
        &serde_json::json!({"v":1,"request_id":id,"epoch":epoch,"status":"refuse","reason":"refused","sent":false,"state_confirmed":false}),
    );
    if admission != moli_modules::link::Publication::Admitted {
        context.closed.cancel();
    }
}

#[cfg(test)]
#[path = "requests_tests.rs"]
mod tests;

fn request_permit(owner: &Owner, context: &SessionState, generation: &str) -> CommandPermit {
    let generation_guard = owner.generation.clone();
    let active_guard = owner.active.clone();
    let admission = owner.admission.clone();
    let admitted = admission.load(Ordering::Acquire);
    let expected = generation.to_owned();
    let guard = context.context.permit.clone();
    let closed = context.closed.clone();
    CommandPermit::new(move |point| {
        !closed.is_cancelled()
            && admission.load(Ordering::Acquire) == admitted
            && active_guard.load(Ordering::Acquire)
            && generation_guard
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .as_deref()
                == Some(expected.as_str())
            && guard.allows(point)
    })
}
