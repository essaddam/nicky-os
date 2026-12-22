//! Music Assistant, kept as the house's music server: Moli drives its
//! players (play, pause, volume, next, a search to play) and shows what they
//! play. Music Assistant keeps its sources, its queues, its streams and its
//! synchronisation: nothing of that is redone here.
//!
//! One WebSocket (`ws://<host>:8095/ws`, its API), a token a human made in
//! Music Assistant and put in the vault. Players and queues come once, then
//! by events. Orders leave one at a time, in the order received, from a
//! bounded queue, never after their deadline; the loop that answers the hub
//! never waits on the network (a task beside it owns the socket).

mod model;

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use anyhow::{Context as _, bail};
use moli_core::{Device, DeviceId, InstanceId};
use moli_i18n::tr;
use moli_net::ws::WebSocket;
use moli_runtime::{BoxFuture, CommandRequest, Driver, DriverCtx};
use serde::Deserialize;
use serde_json::{Value as Json, json};
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::model::{Action, Incoming, Player, Queue};

const TOKEN: &str = "token";
/// Since this schema (Music Assistant 2.7), a connection says who it is.
const AUTH_SCHEMA: i64 = 28;
/// Orders waiting behind the one in flight.
const QUEUE: usize = 8;
/// Answered this long before the hub stops waiting.
const MARGIN: Duration = Duration::from_millis(300);
/// An order still unanswered after this: the link is dead.
const FLIGHT_MAX: Duration = Duration::from_secs(30);
/// Silence before asking the server whether it is still there.
const QUIET: Duration = Duration::from_secs(30);
/// The question unanswered this long: the link is dead.
const PROBE: Duration = Duration::from_secs(10);
/// Each step of the start (hello, auth, players, queues).
const START: Duration = Duration::from_secs(15);

fn default_port() -> u16 {
    8095
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The Music Assistant server (its address on the home network).
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
}

#[derive(Debug)]
pub struct MusicAssistant {
    config: Config,
}

impl MusicAssistant {
    #[must_use]
    pub fn new(config: Config) -> Self {
        Self { config }
    }
}

impl Driver for MusicAssistant {
    fn kind(&self) -> &'static str {
        "music-assistant"
    }

    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(run(&self.config, ctx))
    }
}

/// Devices off, the status says what a human must do, and nothing more
/// until Moli restarts (no retry in a loop against a refused token).
async fn park(ctx: &DriverCtx, reason: String) {
    for id in ctx.devices() {
        ctx.set_availability(&id, false);
    }
    ctx.wait_for(reason);
    ctx.cancelled().await;
}

async fn run(config: &Config, ctx: &mut DriverCtx) -> anyhow::Result<()> {
    let Some(token) = ctx.secret(TOKEN) else {
        let instance = ctx.instance().to_string();
        let reason = tr!("pilotes.music_assistant.jeton_absent", instance = instance);
        park(ctx, reason).await;
        return Ok(());
    };
    let host = config.host.trim();
    let ws = WebSocket::connect_plain(host, config.port, "/ws", &[])
        .await
        .with_context(|| format!("music assistant {host}:{}", config.port))?;
    let (to_server, outgoing) = mpsc::channel(4);
    let (heard, from_server) = mpsc::channel(64);
    // Dropped with this function: the socket closes with it.
    let mut io = JoinSet::new();
    io.spawn(pump(ws, outgoing, heard));
    session(ctx, to_server, from_server, &token).await
}

/// Owns the socket: writes what the loop sends, hands over what arrives.
async fn pump(
    mut ws: WebSocket,
    mut outgoing: mpsc::Receiver<String>,
    heard: mpsc::Sender<String>,
) {
    let error = loop {
        tokio::select! {
            out = outgoing.recv() => match out {
                Some(text) => if let Err(e) = ws.send_text(&text).await { break e },
                None => return,
            },
            text = ws.recv_text(Duration::from_secs(24 * 3600)) => match text {
                Ok(text) => if heard.send(text).await.is_err() { return },
                Err(e) => break e,
            },
        }
    };
    tracing::debug!(error = %format!("{error:#}"), "music assistant link closed");
}

/// One connection, from its hello to its end.
pub(crate) async fn session(
    ctx: &mut DriverCtx,
    to_server: mpsc::Sender<String>,
    mut from_server: mpsc::Receiver<String>,
    token: &str,
) -> anyhow::Result<()> {
    let mut start = Start {
        to_server: &to_server,
        from_server: &mut from_server,
        next_id: 0,
    };
    let schema = start.hello().await?;
    if schema >= AUTH_SCHEMA {
        match start.ask("auth", json!({ "token": token })).await? {
            Ok(result) if result.as_bool() != Some(false) && !result.is_null() => {}
            refused => {
                let cause = refused.err().unwrap_or_default();
                let reason = tr!("pilotes.music_assistant.jeton_refuse", cause = cause);
                park(ctx, reason).await;
                return Ok(());
            }
        }
    }
    let players = start.list("players/all").await?;
    let queues = start.list("player_queues/all").await?;
    let next_id = start.next_id;
    let mut house = House::new(ctx.instance().clone());
    for raw in players.iter().take(model::MAX_PLAYERS) {
        if let Some(player) = Player::parse(raw) {
            house.players.insert(player.id.clone(), player);
        }
    }
    for queue in queues.iter().filter_map(Queue::parse) {
        house.queues.insert(queue.id.clone(), queue);
    }
    house.publish(ctx);
    ctx.ready();
    tracing::info!(instance = %ctx.instance(), players = house.players.len(), "music assistant ready");
    let mut link = Link::new(to_server, next_id);
    let result = drive(ctx, &mut link, &mut house, &mut from_server).await;
    link.fail_all(ctx);
    result
}

/// The start of a session: one question at a time, events ignored (the
/// answers that follow are newer than them).
struct Start<'a> {
    to_server: &'a mpsc::Sender<String>,
    from_server: &'a mut mpsc::Receiver<String>,
    next_id: u64,
}

impl Start<'_> {
    async fn next(&mut self) -> anyhow::Result<Incoming> {
        let text = tokio::time::timeout(START, self.from_server.recv())
            .await
            .context("music assistant did not answer in time")?
            .context("music assistant closed the connection")?;
        Ok(Incoming::parse(&text))
    }

    async fn hello(&mut self) -> anyhow::Result<i64> {
        loop {
            if let Incoming::Hello { schema, min_schema } = self.next().await? {
                if min_schema > schema {
                    bail!("music assistant schema {schema} below its own minimum {min_schema}");
                }
                return Ok(schema);
            }
        }
    }

    /// The answer to `command`: its result, or the server's refusal.
    async fn ask(&mut self, command: &str, args: Json) -> anyhow::Result<Result<Json, String>> {
        self.next_id += 1;
        let id = self.next_id;
        self.to_server
            .send(model::command(id, command, &args))
            .await
            .context("music assistant connection lost")?;
        let mut parts: Vec<Json> = Vec::new();
        loop {
            match self.next().await? {
                Incoming::Done {
                    id: i,
                    result,
                    partial,
                } if i == id => {
                    if !partial && parts.is_empty() {
                        return Ok(Ok(result));
                    }
                    parts.extend(result.as_array().into_iter().flatten().cloned());
                    if parts.len() > model::MAX_PLAYERS * 4 {
                        bail!("music assistant: answer to {command} too long");
                    }
                    if !partial {
                        return Ok(Ok(Json::Array(parts)));
                    }
                }
                Incoming::Failed { id: i, cause, .. } if i == id => return Ok(Err(cause)),
                _ => {}
            }
        }
    }

    async fn list(&mut self, command: &str) -> anyhow::Result<Vec<Json>> {
        match self.ask(command, json!({})).await? {
            Ok(Json::Array(items)) => Ok(items),
            Ok(_) => bail!("music assistant: {command} is not a list"),
            Err(cause) => bail!("music assistant refused {command}: {cause}"),
        }
    }
}

/// The players as Music Assistant last told them, and what the house was
/// shown of them.
#[derive(Debug)]
struct House {
    instance: InstanceId,
    players: HashMap<String, Player>,
    queues: HashMap<String, Queue>,
    shown: HashMap<String, Shown>,
    by_device: HashMap<DeviceId, String>,
}

#[derive(Debug)]
struct Shown {
    device: Device,
    online: bool,
    /// An order to it may reach a player Moli does not know (whose room the
    /// guard cannot judge): refused.
    blind: bool,
}

impl House {
    fn new(instance: InstanceId) -> Self {
        Self {
            instance,
            players: HashMap::new(),
            queues: HashMap::new(),
            shown: HashMap::new(),
            by_device: HashMap::new(),
        }
    }

    /// Every device as it should be now: published again only when it
    /// changed (members included: the guard reads them at each order).
    fn publish(&mut self, ctx: &DriverCtx) {
        let mut ids: Vec<&String> = self.players.keys().collect();
        ids.sort();
        for player_id in ids {
            let player = &self.players[player_id];
            let reach = player.reach(&self.players);
            let blind = reach.iter().any(|r| !self.players.contains_key(r));
            let members = reach
                .iter()
                .filter(|r| self.players.contains_key(*r))
                .map(|r| DeviceId::new(&self.instance, r))
                .collect();
            let device = model::device(&self.instance, player, members);
            let id = device.id.clone();
            match self.shown.get_mut(player_id) {
                Some(shown) if shown.device == device => shown.blind = blind,
                Some(shown) => {
                    ctx.upsert_device(device.clone());
                    shown.device = device;
                    shown.blind = blind;
                }
                None => {
                    ctx.upsert_device(device.clone());
                    self.by_device.insert(id.clone(), player_id.clone());
                    self.shown.insert(
                        player_id.clone(),
                        Shown {
                            device,
                            online: !player.available,
                            blind,
                        },
                    );
                }
            }
            let shown = self.shown.get_mut(player_id).expect("just shown");
            if shown.online != player.available {
                shown.online = player.available;
                ctx.set_availability(&id, player.available);
            }
            for (key, value) in player.values() {
                ctx.set_state(&id, key, value);
            }
            if let Some(queue) = self.queues.get(player_id) {
                for (key, value) in queue.values() {
                    ctx.set_state(&id, key, value);
                }
            }
        }
        // Gone from the server: offline, labels and history kept.
        for (player_id, shown) in &mut self.shown {
            if !self.players.contains_key(player_id) && shown.online {
                shown.online = false;
                ctx.set_availability(&shown.device.id, false);
            }
        }
    }

    fn event(&mut self, ctx: &DriverCtx, event: &str, object: Option<&str>, data: &Json) {
        match event {
            "player_added" | "player_updated" => {
                match Player::parse(data) {
                    Some(player)
                        if self.players.len() < model::MAX_PLAYERS
                            || self.players.contains_key(&player.id) =>
                    {
                        self.players.insert(player.id.clone(), player);
                    }
                    Some(_) => return,
                    // No longer a speaker (disabled…): as if removed.
                    None => {
                        let id = data["player_id"].as_str().or(object);
                        if id.and_then(|id| self.players.remove(id)).is_none() {
                            return;
                        }
                    }
                }
                self.publish(ctx);
            }
            "player_removed" => {
                if object.and_then(|id| self.players.remove(id)).is_some() {
                    self.publish(ctx);
                }
            }
            "queue_added" | "queue_updated" => {
                if let Some(queue) = Queue::parse(data) {
                    if let Some(shown) = self.shown.get(&queue.id) {
                        for (key, value) in queue.values() {
                            ctx.set_state(&shown.device.id, key, value);
                        }
                    }
                    self.queues.insert(queue.id.clone(), queue);
                }
            }
            _ => {}
        }
    }
}

/// When a caller must have its answer: a little before the hub stops waiting.
fn early(deadline: Instant) -> Instant {
    deadline.checked_sub(MARGIN).unwrap_or(deadline)
}

/// An order waiting its turn.
#[derive(Debug)]
struct Order {
    command: CommandRequest,
    action: Action,
    queue: String,
}

#[derive(Debug)]
enum Step {
    /// The order itself: its answer ends it.
    Final,
    /// A search, then `play_media` on `queue` if still in time.
    Search { query: String, queue: String },
}

/// The order sent, until the server answers it.
#[derive(Debug)]
struct Flight {
    id: u64,
    /// `None` once its caller has been answered (the hub stopped waiting).
    caller: Option<CommandRequest>,
    deadline: Instant,
    sent: Instant,
    step: Step,
    /// What it was, for a notice if it fails after its caller left.
    device: String,
    order: String,
}

#[derive(Debug)]
struct Link {
    to_server: mpsc::Sender<String>,
    next_id: u64,
    queue: VecDeque<Order>,
    flight: Option<Flight>,
    heard: Instant,
    /// The keep-alive question asked, and when.
    probe: Option<(u64, Instant)>,
}

impl Link {
    fn new(to_server: mpsc::Sender<String>, next_id: u64) -> Self {
        Self {
            to_server,
            next_id,
            queue: VecDeque::new(),
            flight: None,
            heard: Instant::now(),
            probe: None,
        }
    }

    /// Hands a message to the socket's task, or `None` if it is gone.
    fn send(&mut self, command: &str, args: &Json) -> Option<u64> {
        self.next_id += 1;
        let id = self.next_id;
        self.to_server
            .try_send(model::command(id, command, args))
            .ok()
            .map(|()| id)
    }

    /// A new order: refused now if it cannot be, queued otherwise.
    fn take(&mut self, command: CommandRequest, house: &House) {
        let shown = house
            .by_device
            .get(&command.device.id)
            .and_then(|p| house.players.get(p).zip(house.shown.get(p)));
        let Some((player, shown)) = shown else {
            command.reply(Err(tr!("pilotes.music_assistant.lecteur_absent")));
            return;
        };
        if shown.blind {
            command.reply(Err(tr!("pilotes.music_assistant.membre_inconnu")));
            return;
        }
        let action = match model::action(player, &command.key, &command.value) {
            Ok(action) => action,
            Err(why) => {
                command.reply(Err(why));
                return;
            }
        };
        if self.queue.len() >= QUEUE {
            command.reply(Err(tr!("pilotes.music_assistant.file_pleine")));
            return;
        }
        self.queue.push_back(Order {
            command,
            action,
            queue: player.id.clone(),
        });
    }

    /// The next order leaves if nothing is in flight. One whose caller is
    /// gone, or too late to be answered, never leaves.
    fn launch(&mut self) {
        while self.flight.is_none() {
            let Some(order) = self.queue.pop_front() else {
                return;
            };
            if order.command.abandoned() || Instant::now() >= early(order.command.deadline) {
                order
                    .command
                    .reply(Err(tr!("pilotes.music_assistant.non_envoye")));
                continue;
            }
            let (command, args, step) = match order.action {
                Action::Send { command, args } => (command, args, Step::Final),
                Action::Search { query } => (
                    "music/search",
                    model::search(&query),
                    Step::Search {
                        query,
                        queue: order.queue,
                    },
                ),
            };
            let Some(id) = self.send(command, &args) else {
                order
                    .command
                    .reply(Err(tr!("pilotes.music_assistant.non_envoye")));
                continue;
            };
            let device = order.command.device.native_name.to_string();
            let what = format!("{} = {}", order.command.key, order.command.value.to_json());
            self.flight = Some(Flight {
                id,
                deadline: order.command.deadline,
                caller: Some(order.command),
                sent: Instant::now(),
                step,
                device,
                order: what,
            });
        }
    }

    /// The answer to message `id`.
    fn answered(&mut self, ctx: &DriverCtx, id: u64, result: Result<Json, String>) {
        if self.probe.is_some_and(|(p, _)| p == id) {
            self.probe = None;
            return;
        }
        let Some(flight) = self.flight.take_if(|f| f.id == id) else {
            return;
        };
        let Flight {
            caller,
            deadline,
            step,
            device,
            order,
            ..
        } = flight;
        match (step, result, caller) {
            (Step::Final, Ok(_), Some(caller)) => caller.reply(Ok(())),
            // Done after its caller left (the state comes by events), or a
            // search too slow (its caller already knows nothing plays).
            (Step::Final, Ok(_), None) | (Step::Search { .. }, _, None) => {}
            (_, Err(cause), Some(caller)) => {
                caller.reply(Err(tr!("pilotes.music_assistant.refus", cause = cause)));
            }
            // Its caller was told « no answer in time »: the house hears it failed.
            (Step::Final, Err(cause), None) => ctx.media_publisher().tell(
                ctx.instance().as_str(),
                tr!(
                    "pilotes.music_assistant.echec_tardif",
                    device = device,
                    order = order,
                    cause = cause
                ),
            ),
            (Step::Search { query, queue }, Ok(found), Some(caller)) => {
                let Some(uri) = model::best(&query, &found) else {
                    caller.reply(Err(tr!(
                        "pilotes.music_assistant.introuvable",
                        query = query
                    )));
                    return;
                };
                // Played only if its caller still waits and there is time.
                if caller.abandoned() || Instant::now() >= early(deadline) {
                    caller.reply(Err(tr!("pilotes.music_assistant.non_envoye")));
                    return;
                }
                let (command, args) = model::play(&queue, &uri);
                let Some(id) = self.send(command, &args) else {
                    caller.reply(Err(tr!("pilotes.music_assistant.non_envoye")));
                    return;
                };
                self.flight = Some(Flight {
                    id,
                    caller: Some(caller),
                    deadline,
                    sent: Instant::now(),
                    step: Step::Final,
                    device,
                    order: format!("{order} → {uri}"),
                });
            }
        }
    }

    /// When something is due: an answer, a refusal, a question, a verdict.
    fn due(&self) -> Instant {
        let mut due = if self.probe.is_none() {
            self.heard + QUIET
        } else {
            self.probe.map_or(self.heard, |(_, at)| at + PROBE)
        };
        if let Some(flight) = &self.flight {
            due = due.min(flight.sent + FLIGHT_MAX);
            if flight.caller.is_some() {
                due = due.min(early(flight.deadline));
            }
        }
        for order in &self.queue {
            due = due.min(early(order.command.deadline));
        }
        due
    }

    /// Callers answered before the hub gives up; a silent server is asked
    /// whether it is there, then given up.
    fn tick(&mut self, now: Instant) -> anyhow::Result<()> {
        let (late, waiting): (VecDeque<Order>, VecDeque<Order>) = self
            .queue
            .drain(..)
            .partition(|o| now >= early(o.command.deadline));
        self.queue = waiting;
        for order in late {
            order
                .command
                .reply(Err(tr!("pilotes.music_assistant.non_envoye")));
        }
        if let Some(flight) = &mut self.flight {
            if flight.caller.is_some() && now >= early(flight.deadline) {
                let caller = flight.caller.take().expect("some");
                if matches!(flight.step, Step::Search { .. }) {
                    // Nothing played yet, nothing will: the next order may go.
                    caller.reply(Err(tr!("pilotes.music_assistant.recherche_lente")));
                    self.flight = None;
                } else {
                    caller.reply(Err(tr!("pilotes.music_assistant.sans_reponse")));
                }
            } else if now >= flight.sent + FLIGHT_MAX {
                bail!("music assistant: no answer for {} s", FLIGHT_MAX.as_secs());
            }
        }
        match self.probe {
            Some((_, at)) if now >= at + PROBE => bail!("music assistant stopped answering"),
            None if now >= self.heard + QUIET => {
                self.probe = self.send("info", &json!({})).map(|id| (id, now));
            }
            _ => {}
        }
        Ok(())
    }

    /// The link is gone: whoever still waits is told what may have happened.
    fn fail_all(&mut self, ctx: &DriverCtx) {
        if let Some(caller) = self.flight.take().and_then(|f| f.caller) {
            caller.reply(Err(tr!("pilotes.music_assistant.liaison_perdue")));
        }
        for order in self.queue.drain(..) {
            order
                .command
                .reply(Err(tr!("pilotes.music_assistant.non_envoye")));
        }
        for id in ctx.devices() {
            ctx.set_availability(&id, false);
        }
    }
}

async fn drive(
    ctx: &mut DriverCtx,
    link: &mut Link,
    house: &mut House,
    from_server: &mut mpsc::Receiver<String>,
) -> anyhow::Result<()> {
    loop {
        link.launch();
        let due = link.due();
        tokio::select! {
            command = ctx.next_command() => {
                let Some(command) = command else { return Ok(()) };
                link.take(command, house);
            }
            text = from_server.recv() => {
                let Some(text) = text else { bail!("music assistant connection lost") };
                link.heard = Instant::now();
                match Incoming::parse(&text) {
                    Incoming::Done { id, result, .. } => link.answered(ctx, id, Ok(result)),
                    Incoming::Failed { id, cause, .. } => link.answered(ctx, id, Err(cause)),
                    Incoming::Event { event, object, data } => {
                        house.event(ctx, &event, object.as_deref(), &data);
                    }
                    Incoming::Hello { .. } | Incoming::Other => {}
                }
            }
            () = tokio::time::sleep_until(due.into()) => link.tick(Instant::now())?,
        }
    }
}

#[cfg(test)]
mod tests;
