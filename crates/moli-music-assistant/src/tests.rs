//! The driver's session against a server in memory and the real hub:
//! orders one at a time and on time, never late, searches that never play
//! late, the guard over a group's members, a link that drops.

use std::sync::{Arc, Mutex};

use moli_core::{Event, InstanceId, Origin, PointId, Value};
use moli_runtime::guard::GuardPolicy;
use moli_runtime::{Hub, HubOptions, LabelPatch, spawn_driver};
use serde_json::{Value as Json, json};

use super::*;

const INSTANCE: &str = "musique";

/// How the server answers an order.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Answer {
    Now,
    After(Duration),
    Refuse,
    Never,
    /// Closes the connection on receipt.
    Hang,
}

#[derive(Debug)]
struct Server {
    players: Json,
    answer: Mutex<Answer>,
    /// A late refusal after `After`/`Never`… : sent this long after.
    late_refusal: Option<Duration>,
    search: Answer,
    /// The fixture's events, sent once the start is over.
    events: bool,
    /// Every command received (auth and lists excepted), with when.
    got: Mutex<Vec<(String, Json, Instant)>>,
}

impl Server {
    fn new() -> Self {
        Self {
            players: fixture("players-all.json")["result"].clone(),
            answer: Mutex::new(Answer::Now),
            late_refusal: None,
            search: Answer::Now,
            events: false,
            got: Mutex::new(Vec::new()),
        }
    }

    fn commands(&self) -> Vec<String> {
        self.got
            .lock()
            .unwrap()
            .iter()
            .map(|(c, ..)| c.clone())
            .collect()
    }

    async fn serve(self: Arc<Self>, mut from: mpsc::Receiver<String>, to: mpsc::Sender<String>) {
        let _ = to.send(fixture("server-info.json").to_string()).await;
        let mut tasks = JoinSet::new();
        while let Some(text) = from.recv().await {
            let raw: Json = serde_json::from_str(&text).unwrap();
            let id = raw["message_id"].as_str().unwrap().to_owned();
            let command = raw["command"].as_str().unwrap().to_owned();
            let reply = |result: Json| json!({ "message_id": id, "result": result }).to_string();
            let refusal =
                json!({ "message_id": id, "error_code": 999, "details": "player is off" })
                    .to_string();
            let answer = match command.as_str() {
                "auth" => {
                    assert_eq!(raw["args"]["token"], "t0ken");
                    let _ = to
                        .send(reply(json!({ "user": { "username": "moli" } })))
                        .await;
                    continue;
                }
                "players/all" => {
                    // An event before the answer is older than it: ignored.
                    let _ = to
                        .send(
                            json!({ "event": "player_removed", "object_id": "cast-0001" })
                                .to_string(),
                        )
                        .await;
                    let _ = to.send(reply(self.players.clone())).await;
                    continue;
                }
                "player_queues/all" => {
                    let _ = to
                        .send(reply(fixture("player-queues-all.json")["result"].clone()))
                        .await;
                    if self.events {
                        for event in fixture("events.json").as_array().unwrap() {
                            let _ = to.send(event.to_string()).await;
                        }
                    }
                    continue;
                }
                "info" => {
                    let _ = to.send(reply(json!({}))).await;
                    continue;
                }
                "music/search" => self.search,
                _ => *self.answer.lock().unwrap(),
            };
            self.got
                .lock()
                .unwrap()
                .push((command.clone(), raw["args"].clone(), Instant::now()));
            let result = if command == "music/search" {
                reply(fixture("search.json")["result"].clone())
            } else {
                reply(Json::Null)
            };
            let to = to.clone();
            let late = self.late_refusal;
            match answer {
                Answer::Now => {
                    let _ = to.send(result).await;
                }
                Answer::After(delay) => {
                    tasks.spawn(async move {
                        tokio::time::sleep(delay).await;
                        let _ = to.send(result).await;
                    });
                }
                Answer::Refuse => {
                    let _ = to.send(refusal).await;
                }
                Answer::Never => {
                    if let Some(delay) = late {
                        tasks.spawn(async move {
                            tokio::time::sleep(delay).await;
                            let _ = to.send(refusal).await;
                        });
                    }
                }
                Answer::Hang => return,
            }
        }
    }
}

fn fixture(name: &str) -> Json {
    let path = format!(
        "{}/../../integrations/music-assistant/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[derive(Debug)]
struct Test(Arc<Server>);

impl Driver for Test {
    fn kind(&self) -> &'static str {
        "music-assistant"
    }

    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let (to_server, outgoing) = mpsc::channel(4);
            let (heard, from_server) = mpsc::channel(64);
            let mut server = JoinSet::new();
            server.spawn(Arc::clone(&self.0).serve(outgoing, heard));
            session(ctx, to_server, from_server, "t0ken").await
        })
    }
}

fn id(player: &str) -> DeviceId {
    DeviceId::new(&InstanceId::from(INSTANCE), player)
}

fn point(player: &str, key: &str) -> PointId {
    PointId::new(&id(player), key)
}

async fn start_with(server: Server, options: HubOptions) -> (Hub, Arc<Server>) {
    let hub = Hub::new(options).unwrap();
    let server = Arc::new(server);
    spawn_driver(
        &hub,
        InstanceId::from(INSTANCE),
        Arc::new(Test(Arc::clone(&server))),
        tokio_util::sync::CancellationToken::new(),
    );
    until(|| hub.state(&point("syncgroup_0001", "shuffle")).is_some()).await;
    (hub, server)
}

/// The hub waits one second for a driver here (five in a house).
fn quick() -> HubOptions {
    HubOptions {
        command_timeout: Duration::from_secs(1),
        ..HubOptions::default()
    }
}

async fn start(server: Server) -> (Hub, Arc<Server>) {
    start_with(server, quick()).await
}

async fn until(check: impl Fn() -> bool) {
    tokio::time::timeout(Duration::from_secs(3), async {
        while !check() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("in time");
}

async fn order(hub: &Hub, player: &str, key: &str, value: Value) -> Result<(), String> {
    hub.command(&point(player, key), value, Origin::Ui, None)
        .await
        .map_err(|e| e.to_string())
}

fn value(hub: &Hub, player: &str, key: &str) -> Option<Value> {
    hub.state(&point(player, key)).map(|s| s.value)
}

#[tokio::test]
async fn players_and_queues_show_in_the_house() {
    let (hub, _) = start(Server::new()).await;
    let kitchen = hub.device(&id("cast-0001")).unwrap();
    assert_eq!(kitchen.online, Some(true));
    assert_eq!(value(&hub, "cast-0001", "playing"), Some(Value::Bool(true)));
    assert_eq!(
        value(&hub, "cast-0001", "title"),
        Some(Value::Text("Clair de lune".into()))
    );
    assert_eq!(
        value(&hub, "syncgroup_0001", "volume"),
        Some(Value::Int(28))
    );
    assert_eq!(
        value(&hub, "syncgroup_0001", "repeat"),
        Some(Value::Text("all".into()))
    );
    let group = hub.device(&id("syncgroup_0001")).unwrap();
    assert_eq!(group.device.members, [id("cast-0001"), id("cast-0002")]);
    assert!(hub.device(&id("ap0a0b0c0d0e0f_raop")).is_none());
    assert!(hub.device(&id("display-0001")).is_none());
}

#[tokio::test]
async fn an_order_is_sent_once_and_answered() {
    let (hub, server) = start(Server::new()).await;
    assert_eq!(
        order(&hub, "cast-0001", "volume", Value::Int(42)).await,
        Ok(())
    );
    let got = server.got.lock().unwrap().clone();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0, "players/cmd/volume_set");
    assert_eq!(
        got[0].1,
        json!({ "player_id": "cast-0001", "volume_level": 42 })
    );
}

#[tokio::test]
async fn a_refusal_says_why() {
    let server = Server::new();
    *server.answer.lock().unwrap() = Answer::Refuse;
    let (hub, _) = start(server).await;
    let error = order(&hub, "ap0a0b0c0d0e0f", "power", Value::Bool(true))
        .await
        .unwrap_err();
    assert!(error.contains("player is off"), "{error}");
}

#[tokio::test]
async fn orders_leave_one_at_a_time_in_order() {
    let server = Server::new();
    *server.answer.lock().unwrap() = Answer::After(Duration::from_millis(150));
    let (hub, server) = start(server).await;
    let (a, b) = tokio::join!(
        order(&hub, "cast-0001", "playing", Value::Bool(true)),
        async {
            tokio::time::sleep(Duration::from_millis(20)).await;
            order(&hub, "cast-0001", "playing", Value::Bool(false)).await
        }
    );
    assert_eq!((a, b), (Ok(()), Ok(())));
    let got = server.got.lock().unwrap().clone();
    assert_eq!(got[0].0, "players/cmd/play");
    assert_eq!(got[1].0, "players/cmd/pause");
    // The second left only once the first was answered.
    assert!(
        got[1].2 - got[0].2 >= Duration::from_millis(140),
        "{:?}",
        got[1].2 - got[0].2
    );
}

#[tokio::test]
async fn a_silent_server_never_makes_the_hub_wait_and_a_late_failure_is_told() {
    let mut server = Server::new();
    *server.answer.lock().unwrap() = Answer::Never;
    server.late_refusal = Some(Duration::from_millis(1500));
    let (hub, server) = start(server).await;
    let mut events = hub.subscribe();
    let at = Instant::now();
    let error = order(&hub, "cast-0001", "volume", Value::Int(10))
        .await
        .unwrap_err();
    assert!(at.elapsed() < Duration::from_secs(1), "{:?}", at.elapsed());
    assert!(
        !error.contains("in time"),
        "answered by the driver, not the hub: {error}"
    );
    // Queued behind it: refused before its own deadline, never sent.
    let at = Instant::now();
    assert!(
        order(&hub, "cast-0001", "mute", Value::Bool(true))
            .await
            .is_err()
    );
    assert!(at.elapsed() < Duration::from_secs(1));
    let notice = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Ok(Event::Notice { notice }) = events.recv().await {
                return notice.message;
            }
        }
    })
    .await
    .expect("a notice");
    assert!(notice.contains("player is off"), "{notice}");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(server.commands(), ["players/cmd/volume_set"]);
}

#[tokio::test]
async fn a_search_plays_what_it_found() {
    let (hub, server) = start(Server::new()).await;
    assert_eq!(
        order(&hub, "cast-0001", "play", Value::Text("Daft Punk".into())).await,
        Ok(())
    );
    let got = server.got.lock().unwrap().clone();
    assert_eq!(got[0].0, "music/search");
    assert_eq!(got[1].0, "player_queues/play_media");
    assert_eq!(
        got[1].1,
        json!({ "queue_id": "cast-0001", "media": "library://artist/7" })
    );
}

#[tokio::test]
async fn a_search_too_slow_never_plays_late() {
    let mut server = Server::new();
    server.search = Answer::After(Duration::from_millis(1200));
    let (hub, server) = start(server).await;
    let error = order(&hub, "cast-0001", "play", Value::Text("Daft Punk".into())).await;
    assert!(error.is_err());
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(server.commands(), ["music/search"]);
    // The next order goes at once.
    assert_eq!(
        order(&hub, "cast-0001", "volume", Value::Int(5)).await,
        Ok(())
    );
}

#[tokio::test]
async fn an_address_to_fetch_is_never_handed_to_music_assistant() {
    let (hub, server) = start(Server::new()).await;
    let error = order(
        &hub,
        "cast-0001",
        "play",
        Value::Text("http://192.168.1.50/x.mp3".into()),
    )
    .await;
    assert!(error.is_err());
    assert!(server.commands().is_empty());
}

#[tokio::test]
async fn the_guard_judges_every_room_a_group_reaches() {
    let options = HubOptions {
        guard: GuardPolicy {
            protected_rooms: vec!["Chambre".into()],
            ..GuardPolicy::default()
        },
        ..quick()
    };
    let (hub, server) = start_with(Server::new(), options).await;
    for player in ["syncgroup_0001", "cast-0002"] {
        hub.set_label(
            &id(player),
            LabelPatch {
                name: None,
                room: Some("Salon".into()),
            },
            Origin::Ui,
            None,
        )
        .await
        .unwrap();
    }
    hub.set_label(
        &id("cast-0001"),
        LabelPatch {
            name: None,
            room: Some("Chambre".into()),
        },
        Origin::Ui,
        None,
    )
    .await
    .unwrap();
    // The group and the follower both reach the bedroom: an agent waits for a human.
    for player in ["syncgroup_0001", "cast-0002"] {
        let held = hub
            .command(&point(player, "volume"), Value::Int(80), Origin::Mcp, None)
            .await;
        assert!(
            matches!(held, Err(moli_runtime::CommandError::NeedsApproval { .. })),
            "{player}: {held:?}"
        );
    }
    assert!(server.commands().is_empty());
}

#[tokio::test]
async fn a_group_with_a_member_moli_does_not_know_is_refused() {
    let mut server = Server::new();
    server.players.as_array_mut().unwrap().push(json!({
        "player_id": "syncgroup_0002", "type": "group", "name": "Ailleurs", "available": true,
        "group_members": ["cast-0001", "ghost-0009"], "supported_features": ["volume_set"],
        "playback_state": "idle",
    }));
    let (hub, server) = start(server).await;
    let error = order(&hub, "syncgroup_0002", "playing", Value::Bool(true))
        .await
        .unwrap_err();
    assert!(!error.is_empty());
    assert!(server.commands().is_empty());
}

#[tokio::test]
async fn events_change_the_house() {
    let mut server = Server::new();
    server.events = true;
    let (hub, _) = start(server).await;
    until(|| value(&hub, "ap0a0b0c0d0e0f", "repeat") == Some(Value::Text("one".into()))).await;
    assert_eq!(
        value(&hub, "ap0a0b0c0d0e0f", "playing"),
        Some(Value::Bool(true))
    );
    assert_eq!(
        value(&hub, "ap0a0b0c0d0e0f", "title"),
        Some(Value::Text("Digital Love".into()))
    );
    assert_eq!(
        value(&hub, "ap0a0b0c0d0e0f", "shuffle"),
        Some(Value::Bool(true))
    );
    until(|| {
        hub.device(&id("cast-0002"))
            .is_some_and(|d| d.online == Some(false))
    })
    .await;
    // Its group now reaches a player Moli no longer knows.
    let group = hub.device(&id("syncgroup_0001")).unwrap();
    assert_eq!(group.device.members, [id("cast-0001")]);
    assert!(
        order(&hub, "syncgroup_0001", "volume", Value::Int(3))
            .await
            .is_err()
    );
    // The event sent before the players' list was older: ignored.
    assert_eq!(hub.device(&id("cast-0001")).unwrap().online, Some(true));
}

#[tokio::test]
async fn a_dropped_link_says_maybe_and_takes_the_players_offline() {
    let server = Server::new();
    *server.answer.lock().unwrap() = Answer::Hang;
    let (hub, _) = start(server).await;
    let error = order(&hub, "cast-0001", "volume", Value::Int(10))
        .await
        .unwrap_err();
    assert!(!error.is_empty());
    until(|| {
        hub.device(&id("cast-0001"))
            .is_some_and(|d| d.online == Some(false))
    })
    .await;
}
