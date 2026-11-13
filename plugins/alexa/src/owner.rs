//! Alexa's owned session cycle, command FIFO and coalesced maintenance.
use crate::client::{Backend, Client, Epoch, Operation};
use crate::{
    Config, Home,
    api::{Failure, Session},
    auth,
    echo::Echo,
};
use moli_core::{DeviceId, PointId, RequestId, Value};
use moli_runtime::orders::MIN_LEFT;
use moli_runtime::{BoxFuture, CommandRequest, DriverCtx, DriverShutdown, ScopedSecrets};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use tokio::task::JoinSet;
use tokio::time::{Instant as TokioInstant, MissedTickBehavior};
const CAPACITY: usize = 64;
const TICK: Duration = Duration::from_millis(20);
// Snapshots belong to the test observer; production keeps its structured log.
#[cfg(test)]
#[derive(Clone, Debug)]
pub(crate) struct Observed {
    pub point: PointId,
    pub correlation: Option<String>,
    pub accepted: bool,
    pub rpc_accepted: bool,
    pub completed: bool,
    pub transport: ObservedTransport,
}
#[cfg(test)]
#[derive(Clone, Debug, Default)]
pub(crate) struct ObservedTransport {
    pub effect_entered: bool,
    pub native_full: bool,
    pub transport_terminal: bool,
}
#[derive(Clone)]
pub(crate) struct Feedback {
    #[cfg(test)]
    pub emit: Arc<dyn Fn(Observed) + Send + Sync>,
}

pub(crate) trait Vault: Send + Sync {
    fn get(&self, key: &str) -> Option<String>;
    fn store<'a>(&'a self, key: &'a str, value: &'a str) -> BoxFuture<'a, std::io::Result<()>>;
    fn forget<'a>(&'a self, key: &'a str) -> BoxFuture<'a, std::io::Result<bool>>;
}
struct ScopedVault(ScopedSecrets);
impl Vault for ScopedVault {
    fn get(&self, key: &str) -> Option<String> {
        self.0.get(key)
    }
    fn store<'a>(&'a self, key: &'a str, value: &'a str) -> BoxFuture<'a, std::io::Result<()>> {
        Box::pin(self.0.store(key, value))
    }
    fn forget<'a>(&'a self, key: &'a str) -> BoxFuture<'a, std::io::Result<bool>> {
        Box::pin(self.0.forget(key))
    }
}
#[derive(Clone)]
pub(crate) struct Order {
    pub device: DeviceId,
    pub key: Arc<str>,
    pub value: Value,
}
impl From<&CommandRequest> for Order {
    fn from(c: &CommandRequest) -> Self {
        Self {
            device: c.device.id.clone(),
            key: Arc::clone(&c.key),
            value: c.value.clone(),
        }
    }
}
fn unsent() -> String {
    moli_i18n::tr!("pilotes.ordres.non_envoye")
}
fn uncertain() -> String {
    moli_i18n::tr!("pilotes.ordres.liaison_perdue")
}
struct Pending {
    request: Option<CommandRequest>,
    pub operation: Arc<Operation>,
    point: PointId,
    request_id: Option<RequestId>,
    #[cfg(test)]
    correlation: Option<String>,
    #[cfg(test)]
    observer: Option<Feedback>,
}
impl Pending {
    fn new(request: CommandRequest, epoch: Arc<Epoch>, observer: Option<&Feedback>) -> Self {
        #[cfg(not(test))]
        let _ = observer;
        let operation = Operation::command(&request, epoch);
        Self {
            point: request.point.clone(),
            request_id: request.metadata.request_id.clone(),
            #[cfg(test)]
            correlation: request.metadata.correlation.clone(),
            request: Some(request),
            operation,
            #[cfg(test)]
            observer: observer.cloned(),
        }
    }
    fn tick(&mut self) {
        if self.request.as_ref().is_some_and(CommandRequest::abandoned) && !self.operation.full() {
            self.operation.retire();
        }
        if self
            .operation
            .reply_by()
            .is_some_and(|by| Instant::now() >= by)
        {
            if self.operation.accepted()
                && self.operation.full()
                && self.operation.transport_terminal()
            {
                if let Some(c) = self.request.take() {
                    c.reply(Ok(()));
                }
            } else {
                self.operation.retire();
                // A terminal transport has stable progress even without Full.
                // Release the reply, keeping the persistence task and its credit.
                if self.operation.transport_terminal() {
                    let error = if self.operation.emitted() {
                        uncertain()
                    } else {
                        unsent()
                    };
                    if let Some(c) = self.request.take() {
                        c.reply(Err(error));
                    }
                }
            }
        }
    }
    fn reply_stopped(&mut self) {
        if self.request.is_none() {
            return;
        }
        self.operation.retire();
        // The transport has relinquished its IO, even if vault work still owns
        // this Pending/credit. Never classify an in-flight native counter.
        if self.operation.transport_terminal()
            && let Some(command) = self.request.take()
        {
            let result = if self.operation.accepted() && self.operation.full() {
                Ok(())
            } else {
                Err(if self.operation.emitted() {
                    uncertain()
                } else {
                    unsent()
                })
            };
            command.reply(result);
        }
    }
    fn finish(mut self, result: Result<(), String>, ctx: &DriverCtx) {
        self.operation.after_join();
        #[cfg(test)]
        if let Some(observer) = &self.observer {
            (observer.emit)(Observed {
                point: self.point.clone(),
                correlation: self.correlation.clone(),
                accepted: result.is_ok(),
                rpc_accepted: self.operation.accepted(),
                completed: true,
                transport: ObservedTransport {
                    effect_entered: self.operation.emitted(),
                    native_full: self.operation.full(),
                    transport_terminal: self.operation.transport_terminal(),
                },
            });
        }
        tracing::info!(point=%self.point,request_id=?self.request_id,rpc_ok=self.operation.accepted(),reply_ok=result.is_ok(),http_status=?self.operation.status(),native_full=self.operation.full(),"Alexa owned outcome acquired");
        if let Some(c) = self.request.take() {
            if c.abandoned()
                && let Err(e) = &result
            {
                ctx.media_publisher().tell("alexa", e.clone());
            }
            c.reply(result);
        } else if let Err(e) = result {
            ctx.media_publisher().tell("alexa", e);
        }
    }
}
struct Waiting {
    pending: Pending,
    home: Home,
    order: Order,
}
struct Sent {
    epoch: u64,
    result: Result<(), Failure>,
}
struct Outbox {
    waiting: VecDeque<Waiting>,
    active: Option<Pending>,
    tasks: JoinSet<Sent>,
    observer: Option<Feedback>,
}
impl Outbox {
    fn new(observer: Option<Feedback>) -> Self {
        Self {
            waiting: VecDeque::new(),
            active: None,
            tasks: JoinSet::new(),
            observer,
        }
    }
    fn admit(&mut self, request: CommandRequest, home: &Home, epoch: Arc<Epoch>, ctx: &DriverCtx) {
        let pending = Pending::new(request, epoch, self.observer.as_ref());
        let by = pending.operation.reply_by().unwrap();
        if self.waiting.len() + usize::from(self.active.is_some()) >= CAPACITY {
            pending.finish(Err(moli_i18n::tr!("pilotes.ordres.trop")), ctx);
            return;
        }
        if !pending.operation.wanted() || Instant::now() + MIN_LEFT >= by {
            pending.finish(Err(unsent()), ctx);
            return;
        }
        let order = Order::from(pending.request.as_ref().unwrap());
        #[cfg(test)]
        let admitted = Observed {
            point: pending.point.clone(),
            correlation: pending.correlation.clone(),
            accepted: false,
            rpc_accepted: false,
            completed: false,
            transport: ObservedTransport::default(),
        };
        self.waiting.push_back(Waiting {
            pending,
            home: home.clone(),
            order,
        });
        #[cfg(test)]
        if let Some(observer) = &self.observer {
            (observer.emit)(admitted);
        }
    }
    fn tick(&mut self, ctx: &DriverCtx) {
        let mut kept = VecDeque::new();
        for waiting in self.waiting.drain(..) {
            if waiting.pending.operation.wanted()
                && waiting.pending.operation.epoch.live()
                && waiting
                    .pending
                    .operation
                    .reply_by()
                    .is_some_and(|r| Instant::now() + MIN_LEFT < r)
            {
                kept.push_back(waiting);
            } else {
                waiting.pending.finish(Err(unsent()), ctx);
            }
        }
        self.waiting = kept;
        if let Some(active) = &mut self.active {
            active.tick();
        }
    }
    fn dispatch(&mut self, backend: Arc<dyn Backend>) {
        if self.active.is_some() {
            return;
        }
        let Some(waiting) = self.waiting.pop_front() else {
            return;
        };
        if !waiting.pending.operation.wanted() {
            self.waiting.push_front(waiting);
            return;
        }
        let scope = Arc::clone(&waiting.pending.operation);
        let epoch = scope.epoch.id;
        self.active = Some(waiting.pending);
        self.tasks.spawn(async move {
            let client = Client::new(backend, Arc::clone(&scope));
            let result = crate::send(&waiting.home, &client, &waiting.order).await;
            if result.is_ok() {
                scope.publish_accepted();
            }
            Sent { epoch, result }
        });
    }
    fn complete(
        &mut self,
        result: Result<Sent, tokio::task::JoinError>,
        ctx: &DriverCtx,
    ) -> Option<u64> {
        let pending = self.active.take()?;
        let (expired, result) = match result {
            Ok(Sent {
                epoch,
                result: Err(Failure::Expired),
            }) => (
                Some(epoch),
                Err(moli_i18n::tr!(
                    "pilotes.alexa.echec",
                    why = Failure::Expired
                )),
            ),
            Ok(Sent { result: Ok(()), .. }) if pending.operation.full() => (None, Ok(())),
            Ok(Sent {
                result: Err(Failure::Other(e)),
                ..
            }) if e.downcast_ref::<moli_net::owned_http::Error>().is_some() => (
                None,
                Err(if pending.operation.emitted() {
                    uncertain()
                } else {
                    unsent()
                }),
            ),
            Ok(Sent { result: Err(e), .. }) => {
                (None, Err(moli_i18n::tr!("pilotes.alexa.echec", why = e)))
            }
            _ => (
                None,
                Err(if pending.operation.emitted() {
                    uncertain()
                } else {
                    unsent()
                }),
            ),
        };
        pending.finish(result, ctx);
        expired
    }
    fn retire(&mut self, ctx: &DriverCtx) {
        for w in self.waiting.drain(..) {
            w.pending.finish(Err(unsent()), ctx);
        }
        if let Some(p) = &self.active {
            p.operation.retire();
        }
    }
}

struct Boot {
    session: Arc<Session>,
    music: String,
    devices: Vec<Echo>,
}
enum SignError {
    Register(anyhow::Error),
    Store(u8, std::io::Error),
    Retired,
}
enum AuthValue {
    Boot(anyhow::Result<Boot>),
    Registered(Result<(), SignError>),
    Forgot(std::io::Result<bool>),
    Retired,
}
struct AuthDone {
    epoch: u64,
    value: AuthValue,
}
struct AuthWork {
    tasks: JoinSet<AuthDone>,
    scope: Option<Arc<Operation>>,
    pending: Option<Pending>,
}
impl AuthWork {
    fn new() -> Self {
        Self {
            tasks: JoinSet::new(),
            scope: None,
            pending: None,
        }
    }
}
#[derive(Clone, Copy)]
enum ReadKind {
    Playing,
    Volumes,
    Devices,
}
enum ReadValue {
    Playing(DeviceId, Result<crate::api::Playing, Failure>),
    Volumes(Result<Vec<(String, f64)>, Failure>),
    Devices(Result<serde_json::Value, Failure>),
}
struct ReadDone {
    epoch: u64,
    value: ReadValue,
}
enum ReadDisposition {
    Keep,
    Renew,
    Failed(String),
}
struct ReadWork {
    tasks: JoinSet<ReadDone>,
    scope: Option<Arc<Operation>>,
    due: [bool; 3],
    next: usize,
    players: VecDeque<(DeviceId, Echo)>,
}
impl ReadWork {
    fn new() -> Self {
        Self {
            tasks: JoinSet::new(),
            scope: None,
            due: [false; 3],
            next: 0,
            players: VecDeque::new(),
        }
    }
    fn take_kind(&mut self) -> Option<ReadKind> {
        for shift in 0..3 {
            let n = (self.next + shift) % 3;
            if self.due[n] {
                self.due[n] = false;
                self.next = (n + 1) % 3;
                return Some([ReadKind::Playing, ReadKind::Volumes, ReadKind::Devices][n]);
            }
        }
        None
    }
}
struct State {
    config: Config,
    backend: Arc<dyn Backend>,
    vault: Arc<dyn Vault>,
    epoch: Arc<Epoch>,
    home: Option<Home>,
    shutdown: DriverShutdown,
    page: Option<Arc<auth::SignIn>>,
    refresh: Option<String>,
    unreadable: HashSet<String>,
    outbox: Outbox,
    auth: AuthWork,
    reads: ReadWork,
    retry: Option<TokioInstant>,
    pause: Duration,
    started: TokioInstant,
    observer: Option<Feedback>,
    stop: Option<Arc<Notify>>,
    poll_now: Option<Arc<Notify>>,
}
impl Drop for State {
    fn drop(&mut self) {
        self.epoch.close();
    }
}
impl State {
    fn new(
        config: Config,
        backend: Arc<dyn Backend>,
        vault: Arc<dyn Vault>,
        observer: Option<Feedback>,
        stop: Option<Arc<Notify>>,
        poll_now: Option<Arc<Notify>>,
        shutdown: DriverShutdown,
    ) -> Self {
        let refresh = vault.get(crate::REFRESH);
        Self {
            config,
            backend,
            vault,
            epoch: Epoch::new(1, shutdown.clone()),
            shutdown,
            home: None,
            page: None,
            refresh,
            unreadable: HashSet::new(),
            outbox: Outbox::new(observer.clone()),
            auth: AuthWork::new(),
            reads: ReadWork::new(),
            retry: None,
            pause: crate::RETRY_MIN,
            started: TokioInstant::now(),
            observer,
            stop,
            poll_now,
        }
    }
    fn renew(&mut self, ctx: &DriverCtx) {
        if let Some(home) = &self.home {
            for id in home.speakers.keys() {
                ctx.set_availability(id, false);
            }
        }
        self.epoch.close();
        self.outbox.retire(ctx);
        if let Some(scope) = &self.reads.scope {
            scope.retire();
        }
        self.reads.due = [false; 3];
        self.reads.players.clear();
        self.home = None;
        self.unreadable.clear();
        self.retry = None;
        self.epoch = Epoch::new(self.epoch.id + 1, self.shutdown.clone());
    }
    fn page(&mut self, ctx: &DriverCtx, account: &DeviceId) -> anyhow::Result<()> {
        let (_, language) = self.config.languages();
        let page = Arc::new(auth::SignIn::new(language)?);
        crate::set_text(ctx, account, "sign_in_url", &page.url);
        crate::set_text(ctx, account, "status", "sign_in");
        ctx.wait_for(moli_i18n::tr!("pilotes.alexa.a_connecter"));
        self.page = Some(page);
        Ok(())
    }
    fn start_boot(&mut self, ctx: &DriverCtx, account: &DeviceId) -> anyhow::Result<()> {
        if self.shutdown.requested()
            || self.home.is_some()
            || !self.auth.tasks.is_empty()
            || self.retry.is_some_and(|t| TokioInstant::now() < t)
        {
            return Ok(());
        }
        let Some(refresh) = self.refresh.clone() else {
            if self.page.is_none() {
                self.page(ctx, account)?;
            }
            return Ok(());
        };
        crate::set_text(ctx, account, "status", "connecting");
        self.started = TokioInstant::now();
        let scope = Operation::technical(Arc::clone(&self.epoch));
        self.auth.scope = Some(Arc::clone(&scope));
        let client = Client::new(Arc::clone(&self.backend), scope);
        let config = self.config.clone();
        let epoch = self.epoch.id;
        self.auth.tasks.spawn(async move {
            let value = async {
                let (locale, _) = config.languages();
                let session =
                    Arc::new(Session::open(&client, &refresh, &config.domain, locale).await?);
                let music = if config.music.is_empty() {
                    session
                        .default_music(&client)
                        .await
                        .unwrap_or_else(|| "AMAZON_MUSIC".into())
                } else {
                    config.music
                };
                let answer = session
                    .devices(&client)
                    .await
                    .map_err(|e| anyhow::anyhow!("{e}"))?;
                Ok(Boot {
                    session,
                    music,
                    devices: crate::echo::speakers(&answer),
                })
            }
            .await;
            AuthDone {
                epoch,
                value: AuthValue::Boot(value),
            }
        });
        Ok(())
    }
    fn command(&mut self, ctx: &DriverCtx, account: &DeviceId, command: CommandRequest) {
        if self.shutdown.requested() {
            command.reply(Err(unsent()));
            return;
        }
        if command.device.id == *account && &*command.key == "sign_in" && self.page.is_some() {
            self.sign_in(ctx, command);
            return;
        }
        if let Some(home) = &self.home {
            self.outbox
                .admit(command, home, Arc::clone(&self.epoch), ctx);
        } else {
            command.reply(Err(moli_i18n::tr!("pilotes.alexa.pas_connecte")));
        }
    }
    fn sign_in(&mut self, ctx: &DriverCtx, command: CommandRequest) {
        if !self.auth.tasks.is_empty() {
            command.reply(Err(moli_i18n::tr!("pilotes.ordres.trop")));
            return;
        }
        let Value::Text(pasted) = &command.value else {
            command.reply(Err(moli_i18n::tr!("pilotes.alexa.adresse_fausse")));
            return;
        };
        let code = match auth::code_of(pasted) {
            Ok(c) => c,
            Err(auth::Pasted::NotTheEnd) => {
                command.reply(Err(moli_i18n::tr!("pilotes.alexa.adresse_fausse")));
                return;
            }
            Err(auth::Pasted::NoCode) => {
                command.reply(Err(moli_i18n::tr!("pilotes.alexa.adresse_sans_code")));
                return;
            }
        };
        let pending = Pending::new(command, Arc::clone(&self.epoch), self.observer.as_ref());
        if !pending.operation.wanted()
            || pending
                .operation
                .reply_by()
                .is_none_or(|r| Instant::now() + MIN_LEFT >= r)
        {
            pending.finish(Err(unsent()), ctx);
            return;
        }
        let scope = Arc::clone(&pending.operation);
        self.auth.scope = Some(Arc::clone(&scope));
        self.auth.pending = Some(pending);
        let page = Arc::clone(self.page.as_ref().unwrap());
        let vault = Arc::clone(&self.vault);
        let shutdown = self.shutdown.clone();
        let client = Client::new(Arc::clone(&self.backend), Arc::clone(&scope));
        let epoch = self.epoch.id;
        self.auth.tasks.spawn(async move {
            let value = async {
                let registered = auth::register(&client, &page, &code)
                    .await
                    .map_err(SignError::Register)?;
                // Admission linearizes at this direct cancellation read, with
                // NO await before creation of the first store future. Admission
                // includes waiting for its lock; it is not proof of disk IO.
                if shutdown.requested() {
                    return Err(SignError::Retired);
                }
                let first_store = vault.store(crate::REFRESH, &registered.refresh_token);
                first_store
                    .await
                    .map_err(|error| SignError::Store(1, error))?;
                // Owner-approved drain of the admitted TWO-step local sequence.
                // SERIAL may start after cancel, under the same auth credit.
                vault
                    .store(crate::SERIAL, &page.serial)
                    .await
                    .map_err(|error| SignError::Store(2, error))?;
                scope.publish_accepted();
                Ok(())
            }
            .await;
            AuthDone {
                epoch,
                value: AuthValue::Registered(value),
            }
        });
        let _ = ctx; // No request value/code is formatted or logged here.
    }
    fn declare(&mut self, ctx: &DriverCtx, devices: Vec<Echo>) {
        if self.home.is_none() {
            return;
        }
        let mut speakers = HashMap::new();
        for echo in devices {
            speakers.insert(ctx.device_id(&echo.serial), echo);
        }
        let had_view = self
            .home
            .as_ref()
            .is_some_and(|home| !home.speakers.is_empty());
        let changed = self
            .home
            .as_ref()
            .is_some_and(|home| home.speakers.as_ref() != &speakers);
        if changed {
            // A queued target/group snapshot cannot survive a routing revision.
            // Cookies may remain valid; only this operation epoch is retired.
            self.epoch.close();
            self.outbox.retire(ctx);
            self.epoch = Epoch::new(self.epoch.id + 1, self.shutdown.clone());
            self.reads.players.clear();
            self.reads.due[0] = had_view;
        }
        for (id, echo) in &speakers {
            ctx.upsert_device(crate::echo::device(ctx, id, echo));
            ctx.set_availability(id, echo.online);
        }
        if let Some(home) = &mut self.home {
            home.speakers = Arc::new(speakers);
        }
    }
    fn start_read(&mut self) {
        if self.shutdown.requested() || !self.reads.tasks.is_empty() {
            return;
        }
        let Some(home) = self.home.clone() else {
            return;
        };
        if !self.reads.players.is_empty() {
            self.reads.due[0] = true;
        }
        let Some(kind) = self.reads.take_kind() else {
            return;
        };
        let player = if matches!(kind, ReadKind::Playing) {
            if self.reads.players.is_empty() {
                self.reads.players.extend(
                    home.speakers
                        .iter()
                        .filter(|(_, e)| e.online)
                        .map(|(id, e)| (id.clone(), e.clone())),
                );
            }
            let Some(player) = self.reads.players.pop_front() else {
                return;
            };
            self.reads.due[0] = !self.reads.players.is_empty();
            Some(player)
        } else {
            None
        };
        let scope = Operation::technical(Arc::clone(&self.epoch));
        self.reads.scope = Some(Arc::clone(&scope));
        let epoch = self.epoch.id;
        let client = Client::new(Arc::clone(&self.backend), scope);
        self.reads.tasks.spawn(async move {
            let value = match kind {
                ReadKind::Playing => {
                    let (id, e) = player.unwrap();
                    ReadValue::Playing(id, home.session.playing(&client, &e).await)
                }
                ReadKind::Volumes => ReadValue::Volumes(home.session.volumes(&client).await),
                ReadKind::Devices => ReadValue::Devices(home.session.devices(&client).await),
            };
            ReadDone { epoch, value }
        });
    }
    fn read_done(&mut self, ctx: &DriverCtx, done: ReadDone) -> ReadDisposition {
        if self.shutdown.requested() || done.epoch != self.epoch.id {
            return ReadDisposition::Keep;
        }
        match done.value {
            ReadValue::Devices(Ok(answer)) => self.declare(ctx, crate::echo::speakers(&answer)),
            ReadValue::Devices(Err(Failure::Expired))
            | ReadValue::Volumes(Err(Failure::Expired)) => return ReadDisposition::Renew,
            ReadValue::Volumes(Ok(all)) => {
                if let Some(home) = &self.home {
                    for (id, e) in home.speakers.iter() {
                        if let Some((_, v)) = all.iter().find(|(s, _)| *s == e.serial) {
                            ctx.set_state(id, "volume", Value::Float(*v));
                        }
                    }
                }
            }
            ReadValue::Playing(id, result) => match result {
                Ok(p) => {
                    ctx.set_state(&id, "playing", Value::Bool(p.state == "PLAYING"));
                    crate::set_text(ctx, &id, "state", &p.state.to_lowercase());
                    crate::set_text(ctx, &id, "title", &p.title);
                    crate::set_text(ctx, &id, "artist", &p.artist);
                    if let Some(home) = &self.home
                        && let Some(e) = home.speakers.get(&id)
                        && let (Some(v), false) = (p.volume, e.group)
                    {
                        ctx.set_state(&id, "volume", Value::Float(v));
                    }
                }
                Err(Failure::Expired) => return ReadDisposition::Renew,
                Err(Failure::Other(e)) => {
                    if self.unreadable.insert(id.to_string()) {
                        tracing::warn!(point=%id,error=%e,"alexa player state");
                    }
                }
            },
            ReadValue::Devices(Err(e)) => return ReadDisposition::Failed(e.to_string()),
            ReadValue::Volumes(Err(e)) => tracing::warn!(error=%e,"alexa volumes"),
        }
        ReadDisposition::Keep
    }
}
impl State {
    fn auth_done(
        &mut self,
        ctx: &DriverCtx,
        account: &DeviceId,
        result: Result<AuthDone, tokio::task::JoinError>,
        publish: bool,
    ) -> anyhow::Result<bool> {
        if let Some(scope) = self.auth.scope.take() {
            scope.after_join();
        }
        let done = match result {
            Ok(done) => done,
            Err(error) => {
                if let Some(p) = self.auth.pending.take() {
                    let error = if p.operation.emitted() {
                        uncertain()
                    } else {
                        unsent()
                    };
                    p.finish(Err(error), ctx);
                }
                return Err(error.into());
            }
        };
        let current = done.epoch == self.epoch.id
            && self.epoch.live()
            && publish
            && !self.shutdown.requested();
        match done.value {
            AuthValue::Registered(result) => {
                self.registered(ctx, account, result, current)?;
            }
            AuthValue::Boot(Ok(boot)) if current => {
                self.home = Some(Home {
                    session: boot.session,
                    speakers: Arc::new(HashMap::new()),
                    music: boot.music,
                });
                self.declare(ctx, boot.devices);
                crate::set_text(ctx, account, "status", "connected");
                ctx.ready();
                return Ok(true);
            }
            AuthValue::Boot(Err(error)) if current => {
                if format!("{error:#}").contains(auth::SIGN_IN_AGAIN) {
                    let vault = Arc::clone(&self.vault);
                    let epoch = self.epoch.id;
                    let shutdown = self.shutdown.clone();
                    self.auth.scope = Some(Operation::technical(Arc::clone(&self.epoch)));
                    self.auth.tasks.spawn(async move {
                        let value = if shutdown.requested() {
                            AuthValue::Retired
                        } else {
                            AuthValue::Forgot(vault.forget(crate::REFRESH).await)
                        };
                        AuthDone { epoch, value }
                    });
                } else {
                    tracing::warn!(error=%format!("{error:#}"),"alexa unreachable");
                    crate::set_text(ctx, account, "status", "error");
                    if self.started.elapsed() > crate::RETRY_MAX {
                        self.pause = crate::RETRY_MIN;
                    }
                    self.retry = Some(TokioInstant::now() + self.pause);
                    self.pause = (self.pause * 2).min(crate::RETRY_MAX);
                }
            }
            AuthValue::Forgot(result) => {
                // Ok(false) is the same no-op result as the old Hub delegate,
                // not a claim that any secret was successfully removed.
                match result {
                    Ok(removed) => {
                        tracing::info!(
                            removed,
                            phase = "ForgotCollected",
                            "Alexa vault outcome acquired"
                        );
                        if current {
                            self.refresh = None;
                            self.page(ctx, account)?;
                        }
                    }
                    Err(error) => {
                        tracing::warn!(kind=?error.kind(),phase="ForgotCollected","Alexa vault error acquired");
                        if current {
                            return Err(error.into());
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(false)
    }
    fn registered(
        &mut self,
        ctx: &DriverCtx,
        account: &DeviceId,
        result: Result<(), SignError>,
        current: bool,
    ) -> anyhow::Result<()> {
        match &result {
            Ok(()) => tracing::info!(
                succeeded_steps = 2,
                phase = "RegisterStoreCollected",
                "Alexa local sequence acquired"
            ),
            Err(SignError::Store(step, error)) => {
                tracing::warn!(failed_step=step,succeeded_steps=step.saturating_sub(1),kind=?error.kind(),phase="RegisterStoreCollected","Alexa local sequence incomplete");
            }
            _ => {}
        }
        let error = match &result {
            Ok(()) => None,
            Err(SignError::Register(e)) => Some(moli_i18n::tr!(
                "pilotes.alexa.refuse",
                why = format!("{e:#}")
            )),
            Err(SignError::Store(_, e)) => Some(moli_i18n::tr!("pilotes.alexa.coffre", why = e)),
            Err(SignError::Retired) => Some(
                if self
                    .auth
                    .pending
                    .as_ref()
                    .is_some_and(|p| p.operation.emitted())
                {
                    uncertain()
                } else {
                    unsent()
                },
            ),
        };
        if let Some(p) = self.auth.pending.take() {
            let reply = if let Some(error) = error {
                Err(error)
            } else if p.operation.full() {
                Ok(())
            } else {
                Err(if p.operation.emitted() {
                    uncertain()
                } else {
                    unsent()
                })
            };
            p.finish(reply, ctx);
        }
        if !current {
            return Ok(());
        }
        match result {
            Ok(()) => {
                self.refresh = self.vault.get(crate::REFRESH);
                self.page = None;
                crate::set_text(ctx, account, "sign_in_url", "");
                ctx.ready();
            }
            Err(SignError::Register(_)) => {
                self.page(ctx, account)?;
            }
            Err(SignError::Store(_, e)) => return Err(e.into()),
            Err(SignError::Retired) => {}
        }
        Ok(())
    }
    async fn shutdown(&mut self, ctx: &mut DriverCtx, account: &DeviceId) {
        self.epoch.close();
        self.outbox.retire(ctx);
        let mut reception_closed = ctx.close_commands_on_shutdown();
        ctx.set_availability(account, false);
        if let Some(home) = &self.home {
            for id in home.speakers.keys() {
                ctx.set_availability(id, false);
            }
        }
        if let Some(scope) = &self.reads.scope {
            scope.retire();
        }
        if let Some(scope) = &self.auth.scope {
            scope.retire();
        }
        // Net driver futures are inline, not detached children. No caller reply
        // is classified from a mutable progress counter before task collection.
        let mut tick = tokio::time::interval(TICK);
        loop {
            if !reception_closed {
                reception_closed = ctx.close_commands_on_shutdown();
            }
            let owned = self.outbox.tasks.len() + self.reads.tasks.len() + self.auth.tasks.len();
            ctx.record_shutdown_work(
                owned,
                usize::from(!self.auth.tasks.is_empty() || self.auth.pending.is_some()),
            );
            if owned == 0 {
                break;
            }
            if let Some(p) = &mut self.outbox.active {
                p.tick();
                p.reply_stopped();
            }
            if let Some(p) = &mut self.auth.pending {
                p.tick();
                p.reply_stopped();
            }
            tokio::select! {
                result=self.outbox.tasks.join_next(),if !self.outbox.tasks.is_empty()=>{
                    if let Some(result)=result{self.outbox.complete(result,ctx);}
                }
                result=self.reads.tasks.join_next(),if !self.reads.tasks.is_empty()=>{
                    if let Some(scope)=self.reads.scope.take(){scope.after_join();}
                    if let Some(Err(error))=result{tracing::warn!(%error,"alexa read task stopped");}
                }
                result=self.auth.tasks.join_next(),if !self.auth.tasks.is_empty()=>{
                    if let Some(result)=result && let Err(error)=self.auth_done(ctx,account,result,false){tracing::warn!(kind=%error,"alexa account task stopped");}
                }
                _=tick.tick()=>{}
            }
        }
        ctx.shutdown_collected();
    }
}

pub(crate) async fn run(
    config: &Config,
    ctx: &mut DriverCtx,
    backend: Arc<dyn Backend>,
) -> anyhow::Result<()> {
    let vault = Arc::new(ScopedVault(ctx.scoped_secrets()));
    run_using(config, ctx, backend, vault, None, None, None).await
}
pub(crate) async fn run_using(
    config: &Config,
    ctx: &mut DriverCtx,
    backend: Arc<dyn Backend>,
    vault: Arc<dyn Vault>,
    observer: Option<Feedback>,
    stop: Option<Arc<Notify>>,
    poll_now: Option<Arc<Notify>>,
) -> anyhow::Result<()> {
    if ctx.shutdown_signal().requested() {
        ctx.close_commands_on_shutdown();
        ctx.shutdown_collected();
        return Ok(());
    }
    let account = ctx.device_id("account");
    ctx.upsert_device(crate::account_device(ctx, &account));
    ctx.set_availability(&account, true);
    let mut state = State::new(
        config.clone(),
        backend,
        vault,
        observer,
        stop,
        poll_now,
        ctx.shutdown_signal(),
    );
    let result = drive(&mut state, ctx, &account).await;
    state.shutdown(ctx, &account).await;
    result
}
async fn drive(state: &mut State, ctx: &mut DriverCtx, account: &DeviceId) -> anyhow::Result<()> {
    let mut tick = tokio::time::interval(TICK);
    let mut poll = tokio::time::interval(crate::POLL);
    let mut volumes = tokio::time::interval(crate::VOLUMES);
    let mut devices = tokio::time::interval(crate::DEVICES);
    for timer in [&mut poll, &mut volumes, &mut devices] {
        timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
        timer.reset();
    }
    let mut renew_at = TokioInstant::now() + crate::SESSION;
    loop {
        if state.shutdown.requested() {
            return Ok(());
        }
        state.start_boot(ctx, account)?;
        state.outbox.tick(ctx);
        if let Some(p) = &mut state.auth.pending {
            p.tick();
        }
        state.outbox.dispatch(Arc::clone(&state.backend));
        state.start_read();
        let stop = state.stop.clone();
        let poll_now = state.poll_now.clone();
        tokio::select! {
            ()=async {if let Some(poke)=poll_now{poke.notified().await}else{std::future::pending::<()>().await}}=>{if state.home.is_some(){state.reads.due[0]=true;}},
            ()=async {if let Some(stop)=stop{stop.notified().await}else{std::future::pending::<()>().await}}=>return Ok(()),
            command=ctx.next_command()=>{let Some(command)=command else{return Ok(());};state.command(ctx,account,command);}
            result=state.outbox.tasks.join_next(),if !state.outbox.tasks.is_empty()=>{
                if let Some(result)=result && state.outbox.complete(result,ctx)==Some(state.epoch.id){state.renew(ctx);}
                poll.reset_after(Duration::from_secs(3));
            }
            result=state.auth.tasks.join_next(),if !state.auth.tasks.is_empty()=>{
                if let Some(result)=result && state.auth_done(ctx,account,result,true)?{
                    poll.reset();volumes.reset();devices.reset();renew_at=TokioInstant::now()+crate::SESSION;
                }
            }
            result=state.reads.tasks.join_next(),if !state.reads.tasks.is_empty()=>{
                if let Some(scope)=state.reads.scope.take(){scope.after_join();}
                if let Some(result)=result{match result{Ok(done)=>{match state.read_done(ctx,done){
                    ReadDisposition::Keep=>{},ReadDisposition::Renew=>state.renew(ctx),
                    ReadDisposition::Failed(error)=>{state.renew(ctx);tracing::warn!(%error,"alexa discovery");crate::set_text(ctx,account,"status","error");if state.started.elapsed()>crate::RETRY_MAX{state.pause=crate::RETRY_MIN;}state.retry=Some(TokioInstant::now()+state.pause);state.pause=(state.pause*2).min(crate::RETRY_MAX);}
                }},Err(e)=>tracing::warn!(error=%e,"alexa read task")}}
            }
            _=poll.tick(),if state.home.is_some()=>state.reads.due[0]=true,
            _=volumes.tick(),if state.home.is_some()=>state.reads.due[1]=true,
            _=devices.tick(),if state.home.is_some()=>state.reads.due[2]=true,
            ()=tokio::time::sleep_until(renew_at),if state.home.is_some()=>state.renew(ctx),
            _=tick.tick()=>{}
        }
    }
}
