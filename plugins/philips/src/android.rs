//! Philips Remote commands retain their live caller to the final write.
//! Cast media and Remote share one bounded caller line, with owned connections.
#[cfg(test)]
use anyhow::Context as _;
use moli_androidtv::{
    cast, remote,
    tracked::{Delivery, TrackedOrder},
};
use moli_core::{DeviceId, Value};
use moli_net::PinnedTls;
use moli_runtime::{BoxFuture, CommandRequest, DriverCtx, SendPermit, orders::OrderLine};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use std::time::Duration;
use tokio::sync::{Notify, broadcast, mpsc};
use tokio::time::Instant;

pub(crate) const ATV_CERT: &str = "atv_cert";
pub(crate) const ATV_KEY: &str = "atv_key";
const ATV_PIN: &str = "atv_pin";
const CAST_PIN: &str = "cast_pin";
const RETRY_MIN: Duration = Duration::from_secs(5);
const RETRY_MAX: Duration = Duration::from_secs(60);
/// Silence after transport delivery means no explicit refusal, not an app observation.
const SETTLE: Duration = Duration::from_secs(1);

pub(crate) enum Up {
    Remote(u64, remote::Event),
    Cast(u64, cast::Event),
}
#[derive(Default)]
struct RemoteState {
    epoch: AtomicU64,
    ready: AtomicBool,
    closed: AtomicBool,
    stop: Notify,
    #[cfg(test)]
    admitted: std::sync::atomic::AtomicUsize,
    #[cfg(test)]
    before_packet: std::sync::Mutex<Option<Arc<order_tests::BeforePacket>>>,
}
impl RemoteState {
    fn current(&self, epoch: u64) -> bool {
        !self.closed.load(Ordering::Acquire)
            && self.ready.load(Ordering::Acquire)
            && self.epoch.load(Ordering::Acquire) == epoch
    }
    fn invalidate(&self) {
        self.ready.store(false, Ordering::Release);
        self.epoch.fetch_add(1, Ordering::AcqRel);
    }
    fn close(&self) {
        self.closed.store(true, Ordering::Release);
        self.invalidate();
        self.stop.notify_one();
    }
}
#[derive(Clone)]
struct RemoteEvent {
    epoch: u64,
    event: remote::Event,
}
struct RemoteSide {
    orders: mpsc::Sender<TrackedOrder<remote::Order>>,
    tls: PinnedTls,
    pinned: bool,
    pin_needed: bool,
    state: Arc<RemoteState>,
    events: broadcast::Sender<RemoteEvent>,
    nudge: Arc<Notify>,
    parent: Option<BoxFuture<'static, ()>>,
    #[cfg(test)]
    pin_probe: Option<BoxFuture<'static, (u64, bool)>>,
}
struct CastSide {
    orders: mpsc::Sender<TrackedOrder<cast::ReceiverOrder>>,
    tls: PinnedTls,
    pinned: bool,
    pin_needed: bool,
    state: Arc<RemoteState>,
    media: Arc<AtomicU64>,
    nudge: Arc<Notify>,
    parent: Option<BoxFuture<'static, ()>>,
    #[cfg(test)]
    pin_probe: Option<BoxFuture<'static, (u64, bool)>>,
}
enum Action {
    Launch(String),
    Text(String),
    Media(cast::Order, u64),
}
struct Request {
    action: Action,
    epoch: u64,
}
pub(crate) struct Waiting {
    command: CommandRequest,
    prior: Option<SendPermit>,
}
impl Waiting {
    pub(crate) fn order(command: CommandRequest) -> Self {
        Self {
            command,
            prior: None,
        }
    }
    /// Only the owner of the completed previous step supplies this pair.
    pub(crate) fn continued(command: CommandRequest, permit: SendPermit) -> Self {
        Self {
            command,
            prior: Some(permit),
        }
    }
    fn refuse(self, reason: String) {
        let reason = if self.prior.as_ref().is_some_and(SendPermit::emitted) {
            moli_i18n::tr!("pilotes.ordres.sans_reponse")
        } else {
            reason
        };
        self.command.reply(Err(reason));
    }
}

pub(crate) struct Android {
    remote: Option<RemoteSide>,
    cast: Option<CastSide>,
    playing: Option<cast::Playing>,
    line: OrderLine<Request>,
    sending_deadline: Option<std::time::Instant>,
    tv_was_online: bool,
    nudged: Option<Instant>,
}
impl Android {
    pub(crate) fn start(ctx: &DriverCtx, host: &str) -> (Self, mpsc::Receiver<Up>) {
        let (up, ups) = mpsc::channel(32);
        let remote = match (ctx.secret(ATV_CERT), ctx.secret(ATV_KEY)) {
            (Some(cert), Some(key)) => {
                let pin = ctx.secret(ATV_PIN);
                match PinnedTls::with_client_cert(pin.clone(), &cert, &key) {
                    Ok(tls) => Some(remote_side(host, tls, up.clone(), pin.is_some())),
                    Err(error) => {
                        tracing::warn!(error=%format!("{error:#}"),"android tv pairing unusable");
                        None
                    }
                }
            }
            _ => None,
        };
        let pin = ctx.secret(CAST_PIN);
        let cast = match PinnedTls::new(pin.clone()) {
            Ok(tls) => Some(cast_side(host, tls, up, pin.is_some())),
            Err(error) => {
                tracing::warn!(error=%format!("{error:#}"),"cast unusable");
                None
            }
        };
        (
            Self {
                remote,
                cast,
                playing: None,
                line: OrderLine::new(4),
                sending_deadline: None,
                tv_was_online: false,
                nudged: None,
            },
            ups,
        )
    }
    pub(crate) fn knows_the_app(&self) -> bool {
        self.remote.is_some()
    }
    pub(crate) fn can_launch(&self) -> bool {
        self.remote.is_some()
    }
    pub(crate) fn launch(&mut self, target: &str, waiting: Waiting) {
        if target.trim().is_empty() {
            waiting.refuse(moli_i18n::tr!("pilotes.philips.quelle_appli"));
            return;
        }
        self.admit(waiting, Action::Launch(target.trim().to_owned()));
    }
    pub(crate) fn write_order(&mut self, command: CommandRequest) {
        let Value::Text(text) = &command.value else {
            command.reply(Err(moli_i18n::tr!(
                "pilotes.philips.ne_se_regle_pas",
                point = "text"
            )));
            return;
        };
        let text = text.to_string();
        self.admit(Waiting::order(command), Action::Text(text));
    }
    fn admit(&mut self, waiting: Waiting, action: Action) {
        self.line.due();
        let Some(side) = &self.remote else {
            waiting.refuse(moli_i18n::tr!("pilotes.philips.appairage"));
            return;
        };
        let epoch = side.state.epoch.load(Ordering::Acquire);
        if !side.state.current(epoch) {
            waiting.refuse(moli_i18n::tr!("pilotes.philips.pas_de_telecommande"));
            return;
        }
        let state = Arc::clone(&side.state);
        self.enqueue(waiting, action, epoch, &state);
    }
    fn enqueue(&mut self, waiting: Waiting, action: Action, epoch: u64, state: &Arc<RemoteState>) {
        if !state.current(epoch) {
            waiting.refuse(moli_i18n::tr!("pilotes.ordres.non_envoye"));
            return;
        }
        // An expired sending slot still owns its Delivery receiver and counts.
        let retained = usize::from(
            self.line.sending()
                && self
                    .sending_deadline
                    .is_some_and(|at| std::time::Instant::now() >= at),
        );
        if self.line.len() + retained >= 4 {
            waiting.refuse(moli_i18n::tr!("pilotes.ordres.trop"));
            return;
        }
        #[cfg(test)]
        let before = self.line.len();
        let Waiting { command, prior } = waiting;
        let request = Request { action, epoch };
        if let Some(permit) = prior {
            if let Err(rejected) = self.line.push_continued(command, request, permit) {
                let (command, _, _) = *rejected;
                // Never use a foreign permit's effect to classify this request.
                command.reply(Err(moli_i18n::tr!("pilotes.philips.pas_de_telecommande")));
            }
        } else {
            self.line.push(command, request);
        }
        #[cfg(test)]
        if self.line.len() > before {
            state.admitted.fetch_add(1, Ordering::AcqRel);
        }
    }
    pub(crate) fn due(&mut self) -> Option<Instant> {
        self.line.due().map(Into::into)
    }
    pub(crate) fn settle(&mut self) {
        self.line.due();
    }
    pub(crate) fn take_parent(&mut self) -> Option<BoxFuture<'static, ()>> {
        self.remote.as_mut()?.parent.take()
    }
    pub(crate) fn take_work(&mut self) -> Option<BoxFuture<'static, Result<(), String>>> {
        let (request, permit) = self.line.to_send()?;
        self.sending_deadline = Some(permit.deadline());
        if let Action::Media(operation, generation) = request.action {
            return Some(if let Some(side) = &self.cast {
                Box::pin(media_packet(
                    operation,
                    generation,
                    request.epoch,
                    permit,
                    side.orders.clone(),
                    Arc::clone(&side.state),
                    Arc::clone(&side.media),
                ))
            } else {
                Box::pin(async move { Err(issue(&permit)) })
            });
        }
        let Some(side) = self.remote.as_ref() else {
            return Some(Box::pin(async move { Err(issue(&permit)) }));
        };
        let orders = side.orders.clone();
        let state = Arc::clone(&side.state);
        let events = side.events.subscribe();
        Some(Box::pin(execute(request, permit, orders, state, events)))
    }
    pub(crate) fn complete(&mut self, answer: Result<(), String>, ctx: &DriverCtx) {
        self.sending_deadline = None;
        if let Some(command) = self.line.sent() {
            if command.abandoned()
                && let Err(error) = &answer
            {
                ctx.media_publisher().tell("philips", error.clone());
            }
            command.reply(answer);
        } else if let Err(error) = answer {
            ctx.media_publisher().tell("philips", error);
        }
    }
    pub(crate) fn close_admission(&mut self) {
        if let Some(side) = &self.remote {
            side.state.close();
            side.nudge.notify_one();
        }
        if let Some(side) = &self.cast {
            side.state.close();
            side.nudge.notify_one();
        }
        self.line.close();
    }
    pub(crate) fn drop_sender(&mut self) {
        self.remote = None;
        self.cast = None;
    }
    pub(crate) fn pin_work(&mut self, ctx: &DriverCtx) -> Option<BoxFuture<'static, (u64, bool)>> {
        let side = self.remote.as_mut()?;
        #[cfg(test)]
        if let Some(probe) = side.pin_probe.take() {
            return Some(probe);
        }
        if !side.pin_needed || side.pinned {
            return None;
        }
        side.pin_needed = false;
        let fingerprint = side.tls.pinned_fingerprint()?;
        let secrets = ctx.scoped_secrets();
        let epoch = side.state.epoch.load(Ordering::Acquire);
        Some(Box::pin(async move {
            let ok =
                tokio::time::timeout(Duration::from_secs(4), secrets.store(ATV_PIN, &fingerprint))
                    .await
                    .is_ok_and(|answer| answer.is_ok());
            (epoch, ok)
        }))
    }
    pub(crate) fn pin_finished(&mut self, (epoch, ok): (u64, bool)) {
        if let Some(side) = &mut self.remote
            && side.state.epoch.load(Ordering::Acquire) == epoch
        {
            side.pinned |= ok;
        }
    }
    pub(crate) fn tick(&mut self, tv_online: bool) {
        let back = tv_online && !self.tv_was_online;
        self.tv_was_online = tv_online;
        if tv_online && (back || self.nudged.is_none_or(|at| at.elapsed() >= RETRY_MAX)) {
            let mut nudged = false;
            if let Some(side) = &self.remote
                && !side.state.ready.load(Ordering::Acquire)
            {
                side.nudge.notify_one();
                nudged = true;
            }
            if let Some(side) = self
                .cast
                .as_ref()
                .filter(|s| !s.state.ready.load(Ordering::Acquire))
            {
                side.nudge.notify_one();
                nudged = true;
            }
            if nudged {
                self.nudged = Some(Instant::now());
            }
        }
    }
    pub(crate) fn control_order(&mut self, command: CommandRequest) {
        let operation = match &command.value {
            Value::Text(word) if &**word == "play" => cast::Order::Play,
            Value::Text(word) if &**word == "pause" => cast::Order::Pause,
            Value::Text(word) if &**word == "stop" => cast::Order::Stop,
            _ => {
                let error = moli_i18n::tr!(
                    "pilotes.philips.play_pause_stop",
                    word = format!("{:?}", command.value)
                );
                command.reply(Err(error));
                return;
            }
        };
        self.line.due();
        let waiting = Waiting::order(command);
        let Some(side) = &self.cast else {
            waiting.refuse(moli_i18n::tr!("pilotes.philips.cast_indisponible"));
            return;
        };
        let epoch = side.state.epoch.load(Ordering::Acquire);
        if !side.state.current(epoch) || self.playing.as_ref().is_none_or(|p| p.state.is_none()) {
            waiting.refuse(moli_i18n::tr!("pilotes.philips.rien_ne_joue"));
            return;
        }
        let generation = side.media.load(Ordering::Acquire);
        let state = Arc::clone(&side.state);
        self.enqueue(waiting, Action::Media(operation, generation), epoch, &state);
    }
    pub(crate) fn take_cast_parent(&mut self) -> Option<BoxFuture<'static, ()>> {
        self.cast.as_mut()?.parent.take()
    }
    pub(crate) fn cast_pin_work(
        &mut self,
        ctx: &DriverCtx,
    ) -> Option<BoxFuture<'static, (u64, bool)>> {
        let side = self.cast.as_mut()?;
        #[cfg(test)]
        if let Some(probe) = side.pin_probe.take() {
            return Some(probe);
        }
        if side.pinned || !side.pin_needed {
            return None;
        }
        side.pin_needed = false;
        let fingerprint = side.tls.pinned_fingerprint()?;
        let secrets = ctx.scoped_secrets();
        let epoch = side.state.epoch.load(Ordering::Acquire);
        Some(Box::pin(async move {
            let ok = tokio::time::timeout(
                Duration::from_secs(4),
                secrets.store(CAST_PIN, &fingerprint),
            )
            .await
            .is_ok_and(|result| result.is_ok());
            (epoch, ok)
        }))
    }
    pub(crate) fn cast_pin_finished(&mut self, (epoch, ok): (u64, bool)) {
        if let Some(side) = &mut self.cast
            && side.state.epoch.load(Ordering::Acquire) == epoch
        {
            side.pinned |= ok;
        }
    }

    pub(crate) fn on(&mut self, up: Up, ctx: &DriverCtx, id: &DeviceId) {
        match up {
            Up::Remote(epoch, event) => {
                let Some(side) = &mut self.remote else {
                    return;
                };
                if side.state.epoch.load(Ordering::Acquire) != epoch {
                    return;
                }
                match event {
                    remote::Event::Ready => {
                        side.pin_needed = !side.pinned;
                    }
                    remote::Event::App(app) => ctx.set_state(id, "app", Value::Text(app.into())),
                    remote::Event::Power(false) => ctx.set_state(id, "app", Value::Null),
                    remote::Event::Lost
                    | remote::Event::Refused(_)
                    | remote::Event::Power(true)
                    | remote::Event::Volume { .. } => {}
                }
            }
            Up::Cast(epoch, event) => {
                let Some(side) = self.cast.as_mut() else {
                    return;
                };
                if side.state.epoch.load(Ordering::Acquire) != epoch {
                    return;
                }
                let playing = match event {
                    cast::Event::Playing(playing) => {
                        side.pin_needed = !side.pinned;
                        playing
                    }
                    cast::Event::Lost => cast::Playing::default(),
                };
                if self.playing.as_ref() == Some(&playing) {
                    return;
                }
                for (key, value) in media_values(&playing) {
                    ctx.set_state(id, key, value);
                }
                self.playing = Some(playing);
            }
        }
    }
}

fn text(v: Option<&String>) -> Value {
    v.map_or(Value::Null, |s| Value::Text(s.as_str().into()))
}

fn number(v: Option<f64>) -> Value {
    v.map_or(Value::Null, Value::Float)
}

pub(crate) fn media_values(p: &cast::Playing) -> [(&'static str, Value); 7] {
    [
        ("media_app", text(p.app.as_ref())),
        ("media_state", text(p.state.as_ref())),
        ("media_title", text(p.title.as_ref())),
        ("media_subtitle", text(p.subtitle.as_ref())),
        ("media_image", text(p.image.as_ref())),
        ("media_duration", number(p.duration)),
        ("media_position", number(p.position)),
    ]
}

/// The wait before the next connection, cut short by a nudge (the TV is
/// back): then the wait starts small again.
async fn wait(pause: &mut Duration, nudge: &Notify) {
    tokio::select! {
        () = tokio::time::sleep(*pause) => {}
        () = nudge.notified() => *pause = RETRY_MIN,
    }
}

/// A connection that lasted starts again quickly; one that keeps failing
/// waits longer and longer.
fn next_pause(pause: Duration, started: Instant) -> Duration {
    if started.elapsed() > RETRY_MAX {
        RETRY_MIN
    } else {
        (pause * 2).min(RETRY_MAX)
    }
}

#[cfg(test)]
#[path = "android_order_tests.rs"]
mod order_tests;

fn issue(permit: &SendPermit) -> String {
    if permit.emitted() {
        moli_i18n::tr!("pilotes.ordres.sans_reponse")
    } else {
        moli_i18n::tr!("pilotes.ordres.non_envoye")
    }
}
async fn packet(
    payload: remote::Order,
    permit: &SendPermit,
    orders: &mpsc::Sender<TrackedOrder<remote::Order>>,
    state: &Arc<RemoteState>,
    epoch: u64,
) -> Result<(), String> {
    #[cfg(test)]
    {
        let barrier = { state.before_packet.lock().unwrap().take() };
        if let Some(barrier) = barrier {
            barrier
                .prior_effect
                .store(permit.emitted(), Ordering::Release);
            barrier.entered.add_permits(1);
            barrier.release.acquire().await.unwrap().forget();
        }
    }
    let abandoned = permit.clone();
    let live = permit.clone();
    let gate = Arc::clone(state);
    let (order, result) = TrackedOrder::new_guarded(
        payload,
        permit.deadline().into(),
        Arc::new(move || !abandoned.wanted()),
        Arc::new(move || gate.current(epoch) && live.begin_send()),
    );
    orders.try_send(order).map_err(|_| issue(permit))?;
    // Keep this receiver even when its caller leaves after the first byte.
    match tokio::time::timeout_at(permit.deadline().into(), result).await {
        Ok(Ok(Delivery::Sent | Delivery::Acknowledged)) => Ok(()),
        _ => Err(issue(permit)),
    }
}
async fn execute(
    request: Request,
    permit: SendPermit,
    orders: mpsc::Sender<TrackedOrder<remote::Order>>,
    state: Arc<RemoteState>,
    mut events: broadcast::Receiver<RemoteEvent>,
) -> Result<(), String> {
    match request.action {
        Action::Media(_, _) => Err(issue(&permit)),
        Action::Text(text) => {
            let (text, enter) = text
                .strip_suffix('\n')
                .map_or((text.as_str(), false), |text| (text, true));
            if !text.is_empty() {
                packet(
                    remote::Order::Text(text.to_owned()),
                    &permit,
                    &orders,
                    &state,
                    request.epoch,
                )
                .await?;
            }
            if enter {
                packet(
                    remote::Order::Key(remote::ENTER),
                    &permit,
                    &orders,
                    &state,
                    request.epoch,
                )
                .await?;
            }
            Ok(())
        }
        Action::Launch(target) => {
            let mut links = remote::app_links(&target).into_iter();
            let mut link = links.next().ok_or_else(|| issue(&permit))?;
            loop {
                packet(
                    remote::Order::Launch(link.clone()),
                    &permit,
                    &orders,
                    &state,
                    request.epoch,
                )
                .await?;
                let settle = Instant::now() + SETTLE;
                loop {
                    tokio::select! {
                        ()=tokio::time::sleep_until(permit.deadline().into())=>return Err(issue(&permit)),
                        ()=tokio::time::sleep_until(settle)=>return if state.current(request.epoch){Ok(())}else{Err(issue(&permit))},
                        event=events.recv()=>{
                            let event=event.map_err(|_|issue(&permit))?;
                            if event.epoch!=request.epoch{continue;}
                            match event.event {
                                remote::Event::Lost=>return Err(issue(&permit)),
                                remote::Event::Refused(what) if what=="an order (not said which)"||what=="an order"=>return Err(issue(&permit)),
                                remote::Event::App(app) if target==app||remote::package_of(&target)==Some(app.as_str())=>return Ok(()),
                                remote::Event::Refused(what) if what.strip_prefix("app link ")==Some(link.as_str())=>{
                                    if !permit.wanted()||!state.current(request.epoch){return Err(issue(&permit));}
                                    let Some(next)=links.next() else{return Err(moli_i18n::tr!("pilotes.philips.appli_refusee",app=target));};
                                    link=next;break;
                                }
                                _=>{},
                            }
                        }
                    }
                }
            }
        }
    }
}

trait RemoteStream: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send {}
impl<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send> RemoteStream for S {}
type Connector =
    Arc<dyn Fn() -> BoxFuture<'static, anyhow::Result<Box<dyn RemoteStream>>> + Send + Sync>;
fn remote_side(host: &str, tls: PinnedTls, up: mpsc::Sender<Up>, pinned: bool) -> RemoteSide {
    let host = host.to_owned();
    let connection_tls = tls.clone();
    let connect: Connector = Arc::new(move || {
        let host = host.clone();
        let tls = connection_tls.clone();
        Box::pin(async move {
            Ok(Box::new(tls.connect(&host, remote::PORT).await?) as Box<dyn RemoteStream>)
        })
    });
    connected_side(tls, up, pinned, connect)
}
fn connected_side(
    tls: PinnedTls,
    up: mpsc::Sender<Up>,
    pinned: bool,
    connect: Connector,
) -> RemoteSide {
    let (orders, rx) = mpsc::channel(1);
    let (events, _) = broadcast::channel(32);
    let state = Arc::new(RemoteState::default());
    let nudge = Arc::new(Notify::new());
    let parent = Box::pin(remote_parent(
        connect,
        rx,
        up,
        events.clone(),
        Arc::clone(&state),
        Arc::clone(&nudge),
    ));
    RemoteSide {
        orders,
        tls,
        pinned,
        pin_needed: false,
        state,
        events,
        nudge,
        parent: Some(parent),
        #[cfg(test)]
        pin_probe: None,
    }
}
fn reject(orders: &mut mpsc::Receiver<TrackedOrder<remote::Order>>) {
    // No private complete API: dropping resolves the retained receiver as unavailable.
    while orders.try_recv().is_ok() {}
}
async fn publish(up: &mpsc::Sender<Up>, epoch: u64, event: remote::Event, state: &RemoteState) {
    if state.closed.load(Ordering::Acquire) {
        return;
    }
    tokio::select! { _=up.send(Up::Remote(epoch,event))=>{},()=state.stop.notified()=>{} }
}
async fn remote_parent(
    connect: Connector,
    mut orders: mpsc::Receiver<TrackedOrder<remote::Order>>,
    up: mpsc::Sender<Up>,
    broadcast: broadcast::Sender<RemoteEvent>,
    state: Arc<RemoteState>,
    nudge: Arc<Notify>,
) {
    let mut pause = RETRY_MIN;
    while !state.closed.load(Ordering::Acquire) && !orders.is_closed() {
        state.invalidate();
        let epoch = state.epoch.load(Ordering::Acquire);
        reject(&mut orders);
        let started = Instant::now();
        let connected = tokio::select! {
            result=connect()=>result,
            ()=state.stop.notified()=>break,
        };
        reject(&mut orders);
        if let Ok(stream) = connected {
            let (events, mut received) = mpsc::channel(16);
            let session = remote::tracked_stream(stream, &mut orders, &events);
            tokio::pin!(session);
            loop {
                tokio::select! {
                    _=&mut session=>break,
                    Some(event)=received.recv()=>{
                        if matches!(event,remote::Event::Ready)&&!state.closed.load(Ordering::Acquire){state.ready.store(true,Ordering::Release);}
                        let _=broadcast.send(RemoteEvent{epoch,event:event.clone()});
                        publish(&up,epoch,event,&state).await;
                    }
                }
            }
            // Session returned normally: ReaderTask::close has awaited its reader.
        }
        state.invalidate();
        let _ = broadcast.send(RemoteEvent {
            epoch,
            event: remote::Event::Lost,
        });
        publish(
            &up,
            state.epoch.load(Ordering::Acquire),
            remote::Event::Lost,
            &state,
        )
        .await;
        if state.closed.load(Ordering::Acquire) || orders.is_closed() {
            break;
        }
        pause = next_pause(pause, started);
        tokio::select! { ()=wait(&mut pause,&nudge)=>{},()=state.stop.notified()=>break }
    }
    state.invalidate();
    reject(&mut orders);
}

impl Drop for Android {
    fn drop(&mut self) {
        self.close_admission();
    }
}

#[cfg(test)]
#[path = "cast_order_tests.rs"]
mod cast_order_tests;

async fn media_packet(
    operation: cast::Order,
    generation: u64,
    epoch: u64,
    permit: SendPermit,
    orders: mpsc::Sender<TrackedOrder<cast::ReceiverOrder>>,
    state: Arc<RemoteState>,
    media: Arc<AtomicU64>,
) -> Result<(), String> {
    #[cfg(test)]
    {
        let barrier = { state.before_packet.lock().unwrap().take() };
        if let Some(barrier) = barrier {
            barrier
                .prior_effect
                .store(permit.emitted(), Ordering::Release);
            barrier.entered.add_permits(1);
            barrier.release.acquire().await.unwrap().forget();
        }
    }
    let abandoned = permit.clone();
    let live = permit.clone();
    let (order, result) = TrackedOrder::new_guarded(
        cast::ReceiverOrder::Media(operation),
        permit.deadline().into(),
        Arc::new(move || !abandoned.wanted()),
        Arc::new(move || {
            state.current(epoch) && media.load(Ordering::Acquire) == generation && live.begin_send()
        }),
    );
    orders.try_send(order).map_err(|_| issue(&permit))?;
    match tokio::time::timeout_at(permit.deadline().into(), result).await {
        Ok(Ok(Delivery::Acknowledged)) => Ok(()),
        Ok(Ok(Delivery::Refused)) => Err(moli_i18n::tr!("pilotes.androidtv.refusee")),
        _ => Err(issue(&permit)),
    }
}
fn cast_side(host: &str, tls: PinnedTls, up: mpsc::Sender<Up>, pinned: bool) -> CastSide {
    let host = host.to_owned();
    let connection_tls = tls.clone();
    let connect: Connector = Arc::new(move || {
        let host = host.clone();
        let tls = connection_tls.clone();
        Box::pin(async move {
            Ok(Box::new(tls.connect(&host, cast::PORT).await?) as Box<dyn RemoteStream>)
        })
    });
    connected_cast_side(tls, up, pinned, connect)
}
fn connected_cast_side(
    tls: PinnedTls,
    up: mpsc::Sender<Up>,
    pinned: bool,
    connect: Connector,
) -> CastSide {
    let (orders, rx) = mpsc::channel(1);
    let state = Arc::new(RemoteState::default());
    let media = Arc::new(AtomicU64::new(0));
    let nudge = Arc::new(Notify::new());
    let parent = Box::pin(cast_parent(
        connect,
        rx,
        up,
        Arc::clone(&state),
        Arc::clone(&media),
        Arc::clone(&nudge),
    ));
    CastSide {
        orders,
        tls,
        pinned,
        pin_needed: false,
        state,
        media,
        nudge,
        parent: Some(parent),
        #[cfg(test)]
        pin_probe: None,
    }
}
async fn cast_publish(up: &mpsc::Sender<Up>, epoch: u64, event: cast::Event, state: &RemoteState) {
    if state.closed.load(Ordering::Acquire) {
        return;
    }
    tokio::select! {_=up.send(Up::Cast(epoch,event))=>{},()=state.stop.notified()=>{}}
}
async fn cast_parent(
    connect: Connector,
    mut orders: mpsc::Receiver<TrackedOrder<cast::ReceiverOrder>>,
    up: mpsc::Sender<Up>,
    state: Arc<RemoteState>,
    media: Arc<AtomicU64>,
    nudge: Arc<Notify>,
) {
    let mut pause = RETRY_MIN;
    while !state.closed.load(Ordering::Acquire) && !orders.is_closed() {
        state.invalidate();
        let epoch = state.epoch.load(Ordering::Acquire);
        while orders.try_recv().is_ok() {}
        let started = Instant::now();
        let connected = tokio::select! {result=connect()=>result,()=state.stop.notified()=>break};
        while orders.try_recv().is_ok() {}
        if let Ok(stream) = connected {
            let (events, mut incoming) = mpsc::channel(16);
            let (volumes, mut observations) = mpsc::channel(8);
            let session = cast::tracked_receiver_stream(
                stream,
                &mut orders,
                &events,
                &volumes,
                Arc::clone(&media),
            );
            tokio::pin!(session);
            loop {
                tokio::select! {
                    _=&mut session=>break,
                    Some(_)=observations.recv()=>{}, // drain only: JointSpace owns volume/mute
                    Some(event)=incoming.recv()=>{
                        if matches!(event,cast::Event::Playing(_))&&!state.closed.load(Ordering::Acquire){state.ready.store(true,Ordering::Release);}
                        cast_publish(&up,epoch,event,&state).await;
                    }
                }
            }
            // The native session returned and awaited ReaderTask::close.
        }
        state.invalidate();
        cast_publish(
            &up,
            state.epoch.load(Ordering::Acquire),
            cast::Event::Lost,
            &state,
        )
        .await;
        if state.closed.load(Ordering::Acquire) || orders.is_closed() {
            break;
        }
        pause = next_pause(pause, started);
        tokio::select! {()=wait(&mut pause,&nudge)=>{},()=state.stop.notified()=>break}
    }
    state.invalidate();
    while orders.try_recv().is_ok() {}
}
