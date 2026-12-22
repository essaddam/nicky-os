//! What Music Assistant says, read as the house sees it: players become
//! devices, a person's words become an order, a search becomes one thing to
//! play. Pure: no input or output, every value from the server bounded.

use std::collections::HashMap;
use std::sync::Arc;

use moli_core::{Access, Device, DeviceId, Kind, PointSpec, Semantic, Unit, Value};
use serde_json::{Value as Json, json};

/// Players taken from one server: far above a house (the reference one has
/// twenty), low enough that a hostile server cannot flood the hub.
pub const MAX_PLAYERS: usize = 128;
/// Longest player id kept (they become device ids).
const MAX_ID: usize = 96;
const MAX_NAME: usize = 64;
const MAX_TEXT: usize = 160;
/// Longest error from the server repeated to a person.
pub const MAX_CAUSE: usize = 160;
/// Longest search a person may ask for.
pub const MAX_QUERY: usize = 200;
const MAX_URI: usize = 512;

/// What the transport point does, besides play and pause.
pub const MOVES: [&str; 3] = ["next", "previous", "stop"];
pub const REPEATS: [&str; 3] = ["off", "one", "all"];

/// Text from the server, as a person may read it: no control character,
/// bounded, trimmed.
#[must_use]
pub fn clean(text: &str, max: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// A player id kept only if it can become a device id unchanged.
fn player_id(raw: &str) -> Option<&str> {
    let ok = !raw.is_empty()
        && raw.len() <= MAX_ID
        && raw
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c));
    ok.then_some(raw)
}

/// One player, as Music Assistant describes it.
#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // what it can do, one flag each
pub struct Player {
    pub id: String,
    pub name: String,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub group: bool,
    pub available: bool,
    /// `playing`, `paused`, `idle` (anything else: `unknown`).
    pub state: String,
    pub volume: Option<i64>,
    pub muted: Option<bool>,
    pub powered: Option<bool>,
    pub can_volume: bool,
    pub can_mute: bool,
    pub can_power: bool,
    pub can_pause: bool,
    /// Its own members (a group, or the leader of a sync group).
    pub members: Vec<String>,
    /// The leader it plays with, if it follows one.
    pub synced_to: Option<String>,
    /// The group player currently speaking for it, if any.
    pub active_group: Option<String>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub source: Option<String>,
}

/// Only what renders sound to a room: protocol players (wrapped by another
/// player), displays, lights, visualisers and capture sources are not.
const AUDIBLE: [&str; 3] = ["player", "stereo_pair", "group"];

fn text(value: &Json, max: usize) -> Option<String> {
    value
        .as_str()
        .map(|s| clean(s, max))
        .filter(|s| !s.is_empty())
}

fn control(value: &Json) -> bool {
    value.as_str().is_some_and(|c| !c.is_empty() && c != "none")
}

fn ids(value: &Json) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Json::as_str)
        .filter_map(player_id)
        .take(MAX_PLAYERS)
        .map(str::to_owned)
        .collect()
}

impl Player {
    /// A player of `players/all` or of an event, or `None` when it is not a
    /// speaker for the house (or not one Moli can name safely).
    #[must_use]
    pub fn parse(raw: &Json) -> Option<Self> {
        let id = player_id(raw["player_id"].as_str()?)?.to_owned();
        let kind = raw["type"].as_str().unwrap_or("player");
        if !AUDIBLE.contains(&kind) || raw["enabled"].as_bool() == Some(false) {
            return None;
        }
        let features: Vec<&str> = raw["supported_features"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Json::as_str)
            .collect();
        let has = |f: &str| features.contains(&f);
        let group = kind == "group";
        // Older servers say `state`, `display_name`, `group_childs`.
        let state = raw["playback_state"]
            .as_str()
            .or_else(|| raw["state"].as_str())
            .unwrap_or("unknown");
        let state = if ["playing", "paused", "idle"].contains(&state) {
            state
        } else {
            "unknown"
        };
        let name = text(&raw["name"], MAX_NAME)
            .or_else(|| text(&raw["display_name"], MAX_NAME))
            .unwrap_or_else(|| id.clone());
        let members = if raw.get("group_members").is_some() {
            &raw["group_members"]
        } else {
            &raw["group_childs"]
        };
        let (volume, muted) = if group {
            (&raw["group_volume"], &raw["group_volume_muted"])
        } else {
            (&raw["volume_level"], &raw["volume_muted"])
        };
        let media = &raw["current_media"];
        Some(Self {
            members: ids(members).into_iter().filter(|m| *m != id).collect(),
            synced_to: raw["synced_to"]
                .as_str()
                .and_then(player_id)
                .map(str::to_owned),
            active_group: raw["active_group"]
                .as_str()
                .and_then(player_id)
                .filter(|g| *g != id)
                .map(str::to_owned),
            name,
            manufacturer: text(&raw["device_info"]["manufacturer"], MAX_NAME),
            model: text(&raw["device_info"]["model"], MAX_NAME),
            group,
            available: raw["available"].as_bool().unwrap_or(false),
            state: state.to_owned(),
            volume: volume.as_i64().map(|v| v.clamp(0, 100)),
            muted: muted.as_bool(),
            powered: raw["powered"].as_bool(),
            can_volume: has("volume_set") || control(&raw["volume_control"]) || group,
            can_mute: has("volume_mute") || control(&raw["mute_control"]),
            can_power: has("power") || control(&raw["power_control"]),
            can_pause: has("pause"),
            title: text(&media["title"], MAX_TEXT),
            artist: text(&media["artist"], MAX_TEXT),
            album: text(&media["album"], MAX_TEXT),
            source: text(&raw["active_source"], MAX_TEXT),
            id,
        })
    }

    /// Every player an order on this one may reach, itself excluded: its
    /// members, the leader it follows and that leader's members, the group
    /// speaking for it and that group's members. The guard judges all their
    /// rooms (a « neutral » player must not reach a protected room).
    #[must_use]
    pub fn reach(&self, players: &HashMap<String, Self>) -> Vec<String> {
        let mut reach: Vec<String> = Vec::new();
        let mut add = |id: &str| {
            if id != self.id && !reach.iter().any(|r| r == id) {
                reach.push(id.to_owned());
            }
        };
        for member in &self.members {
            add(member);
        }
        for head in [&self.synced_to, &self.active_group].into_iter().flatten() {
            add(head);
            for member in players.get(head).map(|h| &h.members).into_iter().flatten() {
                add(member);
            }
        }
        reach.sort();
        reach
    }

    /// The values of its points (those of the queue apart).
    #[must_use]
    pub fn values(&self) -> Vec<(&'static str, Value)> {
        let text = |t: &Option<String>| t.as_deref().map_or(Value::Null, |t| Value::Text(t.into()));
        let mut values = vec![
            ("playing", Value::Bool(self.state == "playing")),
            ("state", Value::Text(self.state.as_str().into())),
            ("title", text(&self.title)),
            ("artist", text(&self.artist)),
            ("album", text(&self.album)),
            ("source", text(&self.source)),
        ];
        if let Some(volume) = self.volume {
            values.push(("volume", Value::Int(volume)));
        }
        if let Some(muted) = self.muted {
            values.push(("mute", Value::Bool(muted)));
        }
        if let Some(powered) = self.powered {
            values.push(("power", Value::Bool(powered)));
        }
        values
    }
}

/// A queue's own settings (its id is its player's).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Queue {
    pub id: String,
    pub shuffle: bool,
    pub repeat: &'static str,
}

impl Queue {
    #[must_use]
    pub fn parse(raw: &Json) -> Option<Self> {
        let id = player_id(raw["queue_id"].as_str()?)?.to_owned();
        let repeat = raw["repeat_mode"].as_str().unwrap_or("off");
        Some(Self {
            id,
            shuffle: raw["shuffle_enabled"].as_bool().unwrap_or(false),
            repeat: REPEATS
                .iter()
                .find(|r| **r == repeat)
                .copied()
                .unwrap_or("off"),
        })
    }

    #[must_use]
    pub fn values(&self) -> [(&'static str, Value); 2] {
        [
            ("shuffle", Value::Bool(self.shuffle)),
            ("repeat", Value::Text(self.repeat.into())),
        ]
    }
}

fn point(
    key: &str,
    label: &str,
    kind: Kind,
    access: (bool, bool),
    semantic: Semantic,
) -> PointSpec {
    PointSpec {
        key: key.into(),
        label: label.into(),
        kind,
        access: Access {
            read: access.0,
            write: access.1,
        },
        unit: None,
        semantic,
    }
}

fn texts(values: &[&str]) -> Kind {
    Kind::Enum {
        values: values.iter().map(|v| Arc::from(*v)).collect(),
    }
}

/// How `player` shows in the house: the points of any speaker (`playing`,
/// `volume`, `mute`, `title`, `artist`), then what Music Assistant adds.
#[must_use]
#[allow(clippy::too_many_lines)] // one entry per point
pub fn device(instance: &moli_core::InstanceId, player: &Player, members: Vec<DeviceId>) -> Device {
    use moli_i18n::tr;
    const READ: (bool, bool) = (true, false);
    const BOTH: (bool, bool) = (true, true);
    const WRITE: (bool, bool) = (false, true);
    let mut points = vec![
        point(
            "playing",
            &tr!("pilotes.music_assistant.lecture"),
            Kind::Binary,
            BOTH,
            Semantic::OnOff,
        ),
        point(
            "state",
            &tr!("pilotes.music_assistant.etat"),
            Kind::Text,
            READ,
            Semantic::Other,
        ),
        point(
            "title",
            &tr!("pilotes.music_assistant.titre"),
            Kind::Text,
            READ,
            Semantic::Other,
        ),
        point(
            "artist",
            &tr!("pilotes.music_assistant.artiste"),
            Kind::Text,
            READ,
            Semantic::Other,
        ),
        point(
            "album",
            &tr!("pilotes.music_assistant.album"),
            Kind::Text,
            READ,
            Semantic::Other,
        ),
        point(
            "source",
            &tr!("pilotes.music_assistant.source"),
            Kind::Text,
            READ,
            Semantic::Other,
        ),
        point(
            "transport",
            &tr!("pilotes.music_assistant.piste"),
            texts(&MOVES),
            WRITE,
            Semantic::Other,
        ),
        point(
            "shuffle",
            &tr!("pilotes.music_assistant.aleatoire"),
            Kind::Binary,
            BOTH,
            Semantic::Other,
        ),
        point(
            "repeat",
            &tr!("pilotes.music_assistant.repetition"),
            texts(&REPEATS),
            BOTH,
            Semantic::Other,
        ),
        point(
            "play",
            &tr!("pilotes.music_assistant.jouer"),
            Kind::Text,
            WRITE,
            Semantic::Other,
        ),
    ];
    if player.can_volume {
        points.push(PointSpec {
            unit: Some(Unit::Percent),
            ..point(
                "volume",
                &tr!("pilotes.music_assistant.volume"),
                Kind::Numeric {
                    min: Some(0.0),
                    max: Some(100.0),
                    step: Some(1.0),
                },
                BOTH,
                Semantic::infer("volume", None),
            )
        });
    }
    if player.can_mute {
        points.push(point(
            "mute",
            &tr!("pilotes.music_assistant.sourdine"),
            Kind::Binary,
            BOTH,
            Semantic::infer("mute", None),
        ));
    }
    if player.can_power {
        points.push(point(
            "power",
            &tr!("pilotes.music_assistant.allume"),
            Kind::Binary,
            BOTH,
            Semantic::Other,
        ));
    }
    Device {
        id: DeviceId::new(instance, &player.id),
        instance: instance.clone(),
        native_name: player.name.as_str().into(),
        manufacturer: player.manufacturer.as_deref().map(Into::into),
        model: player.model.as_deref().map(Into::into),
        description: None,
        native_room: None,
        members,
        points,
    }
}

/// What a write asks the server, before anything is sent.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// One command, sent once.
    Send { command: &'static str, args: Json },
    /// Find `query`, then play the best match (two commands, the second
    /// never after the deadline).
    Search { query: String },
}

/// The order a write makes, or why it makes none (in words).
pub fn action(player: &Player, key: &str, value: &Value) -> Result<Action, String> {
    use moli_i18n::tr;
    let id = player.id.as_str();
    let send = |command: &'static str, args: Json| Ok(Action::Send { command, args });
    match (key, value) {
        ("playing", Value::Bool(true)) => send("players/cmd/play", json!({ "player_id": id })),
        ("playing", Value::Bool(false)) if player.can_pause => {
            send("players/cmd/pause", json!({ "player_id": id }))
        }
        // A player that cannot pause (a radio stream…) stops.
        ("playing", Value::Bool(false)) => send("players/cmd/stop", json!({ "player_id": id })),
        ("volume", v) if player.can_volume => {
            #[allow(clippy::cast_possible_truncation)]
            let level = v
                .as_f64()
                .ok_or_else(|| tr!("pilotes.music_assistant.nombre"))?
                .round()
                .clamp(0.0, 100.0) as i64;
            send(
                "players/cmd/volume_set",
                json!({ "player_id": id, "volume_level": level }),
            )
        }
        ("mute", Value::Bool(muted)) if player.can_mute => send(
            "players/cmd/volume_mute",
            json!({ "player_id": id, "muted": muted }),
        ),
        ("power", Value::Bool(powered)) if player.can_power => send(
            "players/cmd/power",
            json!({ "player_id": id, "powered": powered }),
        ),
        ("transport", Value::Text(m)) => match &**m {
            "next" => send("players/cmd/next", json!({ "player_id": id })),
            "previous" => send("players/cmd/previous", json!({ "player_id": id })),
            "stop" => send("players/cmd/stop", json!({ "player_id": id })),
            _ => Err(tr!("pilotes.music_assistant.ne_se_regle_pas", point = key)),
        },
        ("shuffle", Value::Bool(on)) => send(
            "player_queues/shuffle",
            json!({ "queue_id": id, "shuffle_enabled": on }),
        ),
        ("repeat", Value::Text(mode)) if REPEATS.contains(&&**mode) => send(
            "player_queues/repeat",
            json!({ "queue_id": id, "repeat_mode": &**mode }),
        ),
        ("play", Value::Text(what)) => {
            let what = clean(what, MAX_QUERY + 1);
            if what.is_empty() {
                return Err(tr!("pilotes.music_assistant.rien_a_jouer"));
            }
            if what.chars().count() > MAX_QUERY {
                return Err(tr!("pilotes.music_assistant.trop_long", max = MAX_QUERY));
            }
            if what.contains("://") {
                let uri = library_uri(&what)
                    .ok_or_else(|| tr!("pilotes.music_assistant.adresse_refusee"))?;
                let (command, args) = play(id, uri);
                return Ok(Action::Send { command, args });
            }
            Ok(Action::Search { query: what })
        }
        _ => Err(tr!("pilotes.music_assistant.ne_se_regle_pas", point = key)),
    }
}

/// The command that plays `uri` on `queue`, as the server's settings say
/// (no queue option given: Music Assistant's own default applies).
#[must_use]
pub fn play(queue: &str, uri: &str) -> (&'static str, Json) {
    (
        "player_queues/play_media",
        json!({ "queue_id": queue, "media": uri }),
    )
}

/// The schemes that are addresses on a network or a disk, not an item of
/// the music library: Music Assistant would fetch them for whoever wrote
/// them, and an agent never chooses an address (D5).
const NOT_LIBRARY: [&str; 13] = [
    "http", "https", "ftp", "ftps", "file", "ws", "wss", "rtsp", "rtmp", "mms", "smb", "nfs",
    // Its built-in provider plays any address written after it.
    "builtin",
];

/// A library item's address (`spotify--x1y2://track/abc`, `library://album/12`),
/// or `None` for anything Music Assistant would go and fetch.
#[must_use]
pub fn library_uri(text: &str) -> Option<&str> {
    let (scheme, rest) = text.split_once("://")?;
    let scheme_ok = !scheme.is_empty()
        && scheme.len() <= 64
        && scheme
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
    let rest_ok = !rest.is_empty()
        && text.len() <= MAX_URI
        && !rest.contains("://")
        && !rest.contains(|c: char| c.is_whitespace() || c.is_control());
    (scheme_ok && rest_ok && !NOT_LIBRARY.contains(&scheme)).then_some(text)
}

/// What `music/search` asks for.
#[must_use]
pub fn search(query: &str) -> Json {
    json!({
        "search_query": query,
        "media_types": ["playlist", "artist", "album", "radio", "track"],
        "limit": 5,
    })
}

/// The one thing to play for `query` in a `music/search` answer: an item
/// named exactly so (a playlist first, then an artist, an album, a radio,
/// a track), else the best track, else the best of anything. Its address
/// comes from the server, still checked as a library item.
#[must_use]
pub fn best(query: &str, answer: &Json) -> Option<String> {
    const KINDS: [&str; 5] = ["playlists", "artists", "albums", "radio", "tracks"];
    let wanted = query.trim().to_lowercase();
    let items = |kind: &str| {
        answer[kind]
            .as_array()
            .into_iter()
            .flatten()
            .take(20)
            .filter_map(|item| {
                let uri = library_uri(item["uri"].as_str()?)?;
                Some((
                    clean(item["name"].as_str().unwrap_or_default(), MAX_TEXT),
                    uri.to_owned(),
                ))
            })
            .collect::<Vec<_>>()
    };
    let found: Vec<(&str, Vec<(String, String)>)> = KINDS.iter().map(|k| (*k, items(k))).collect();
    let exact = found
        .iter()
        .flat_map(|(_, items)| items)
        .find(|(name, _)| name.to_lowercase() == wanted);
    let first = |kind: &str| {
        found
            .iter()
            .find(|(k, _)| *k == kind)
            .and_then(|(_, i)| i.first())
    };
    exact
        .or_else(|| first("tracks"))
        .or_else(|| found.iter().find_map(|(_, items)| items.first()))
        .map(|(_, uri)| uri.clone())
}

/// A message from the server, sorted.
#[derive(Clone, Debug, PartialEq)]
pub enum Incoming {
    /// The first message: who answers.
    Hello {
        schema: i64,
        min_schema: i64,
    },
    Done {
        id: u64,
        result: Json,
        partial: bool,
    },
    Failed {
        id: u64,
        code: i64,
        cause: String,
    },
    Event {
        event: String,
        object: Option<String>,
        data: Json,
    },
    Other,
}

impl Incoming {
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let Ok(raw) = serde_json::from_str::<Json>(text) else {
            return Self::Other;
        };
        let id = raw["message_id"].as_str().and_then(|i| i.parse().ok());
        if let Some(event) = raw["event"].as_str() {
            return Self::Event {
                event: event.to_owned(),
                object: raw["object_id"].as_str().map(str::to_owned),
                data: raw["data"].clone(),
            };
        }
        if let Some(code) = raw["error_code"].as_i64() {
            return Self::Failed {
                id: id.unwrap_or(0),
                code,
                cause: redact(raw["details"].as_str().unwrap_or_default()),
            };
        }
        if let (Some(id), Some(result)) = (id, raw.get("result")) {
            return Self::Done {
                id,
                result: result.clone(),
                partial: raw["partial"].as_bool().unwrap_or(false),
            };
        }
        if let Some(schema) = raw["schema_version"].as_i64() {
            return Self::Hello {
                schema,
                min_schema: raw["min_supported_schema_version"].as_i64().unwrap_or(0),
            };
        }
        Self::Other
    }
}

/// A command as the server reads it.
#[must_use]
pub fn command(id: u64, command: &str, args: &Json) -> String {
    json!({ "message_id": id.to_string(), "command": command, "args": args }).to_string()
}

/// An error from the server, safe to repeat: bounded, and any long word
/// (a token, an address) cut out.
#[must_use]
pub fn redact(text: &str) -> String {
    const MAX_WORD: usize = 24;
    clean(text, MAX_CAUSE * 4)
        .split(' ')
        .map(|w| {
            if w.chars().count() > MAX_WORD {
                "…"
            } else {
                w
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_CAUSE)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Json {
        let path = format!(
            "{}/../../integrations/music-assistant/fixtures/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    fn players() -> HashMap<String, Player> {
        fixture("players-all.json")["result"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Player::parse)
            .map(|p| (p.id.clone(), p))
            .collect()
    }

    #[test]
    fn only_speakers_become_devices() {
        let players = players();
        let mut ids: Vec<&str> = players.keys().map(String::as_str).collect();
        ids.sort_unstable();
        // The protocol player (wrapped), the display and the disabled one stay out.
        assert_eq!(
            ids,
            ["ap0a0b0c0d0e0f", "cast-0001", "cast-0002", "syncgroup_0001"]
        );
        let tv = &players["ap0a0b0c0d0e0f"];
        assert_eq!(tv.name, "Apple TV");
        assert!(tv.can_power && tv.can_volume && !tv.can_mute);
        assert_eq!(tv.state, "idle");
        let kitchen = &players["cast-0001"];
        assert_eq!(kitchen.state, "playing");
        assert_eq!(kitchen.title.as_deref(), Some("Clair de lune"));
        assert_eq!(kitchen.volume, Some(30));
    }

    #[test]
    fn an_older_server_is_read_too() {
        let old = json!({
            "player_id": "old-1", "type": "player", "display_name": "Old\u{7}", "available": true,
            "state": "paused", "group_childs": ["old-1", "old-2"], "supported_features": ["pause"],
        });
        let player = Player::parse(&old).unwrap();
        assert_eq!(player.name, "Old");
        assert_eq!(player.state, "paused");
        assert_eq!(player.members, ["old-2"]);
    }

    #[test]
    fn names_and_ids_from_the_server_are_bounded() {
        let long = "x".repeat(500);
        let raw = json!({ "player_id": "ok", "type": "player", "name": long, "available": true,
                          "current_media": { "title": "a\nb" } });
        let player = Player::parse(&raw).unwrap();
        assert_eq!(player.name.chars().count(), MAX_NAME);
        assert_eq!(player.title.as_deref(), Some("ab"));
        for bad in ["a/b", "a b", "", &"y".repeat(MAX_ID + 1)] {
            assert!(
                Player::parse(&json!({ "player_id": bad, "type": "player" })).is_none(),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_group_reaches_its_members_and_a_follower_its_leader_s() {
        let players = players();
        assert_eq!(
            players["syncgroup_0001"].reach(&players),
            ["cast-0001", "cast-0002"]
        );
        // A follower: an order to it reaches the leader and the others.
        assert_eq!(
            players["cast-0002"].reach(&players),
            ["cast-0001", "syncgroup_0001"]
        );
        assert!(players["ap0a0b0c0d0e0f"].reach(&players).is_empty());
    }

    #[test]
    fn writes_become_commands() {
        let players = players();
        let tv = &players["ap0a0b0c0d0e0f"];
        assert_eq!(
            action(tv, "volume", &Value::Float(41.6)),
            Ok(Action::Send {
                command: "players/cmd/volume_set",
                args: json!({ "player_id": "ap0a0b0c0d0e0f", "volume_level": 42 }),
            })
        );
        // No pause on this one: it stops.
        assert!(matches!(
            action(tv, "playing", &Value::Bool(false)),
            Ok(Action::Send {
                command: "players/cmd/stop",
                ..
            })
        ));
        assert!(action(tv, "mute", &Value::Bool(true)).is_err());
        assert!(matches!(
            action(&players["cast-0001"], "playing", &Value::Bool(false)),
            Ok(Action::Send {
                command: "players/cmd/pause",
                ..
            })
        ));
        assert_eq!(
            action(tv, "play", &Value::Text("  Daft Punk ".into())),
            Ok(Action::Search {
                query: "Daft Punk".into()
            })
        );
        assert!(matches!(
            action(tv, "play", &Value::Text("library://album/12".into())),
            Ok(Action::Send {
                command: "player_queues/play_media",
                ..
            })
        ));
    }

    #[test]
    fn nothing_that_music_assistant_would_fetch_is_played() {
        for bad in [
            "http://192.168.1.10/a.mp3",
            "https://example.org/stream",
            "file:///etc/passwd",
            "builtin://track/a",
            "library://track/http://example.org",
            "spotify://track/a b",
            "SPOTIFY://track/1",
            "://x",
        ] {
            assert_eq!(library_uri(bad), None, "{bad}");
        }
        for good in [
            "library://album/12",
            "spotify--a1b2://track/6rqhFgbbKwnb9MLmUQDhG6",
            "tunein://radio/s1234",
        ] {
            assert_eq!(library_uri(good), Some(good));
        }
        let tv = &players()["ap0a0b0c0d0e0f"];
        assert!(action(tv, "play", &Value::Text("https://example.org/a.mp3".into())).is_err());
        assert!(action(tv, "play", &Value::Text("x".repeat(MAX_QUERY + 1).into())).is_err());
        assert!(action(tv, "play", &Value::Text(" \n ".into())).is_err());
    }

    #[test]
    fn a_search_plays_the_item_named_so_else_the_best_track() {
        let answer = fixture("search.json")["result"].clone();
        assert_eq!(
            best("daft punk", &answer).as_deref(),
            Some("library://artist/7")
        );
        assert_eq!(
            best("one more", &answer).as_deref(),
            Some("library://track/41")
        );
        // A result the server gives as an address to fetch is never played.
        let tricked = json!({ "tracks": [{ "name": "x", "uri": "http://example.org/x" }] });
        assert_eq!(best("x", &tricked), None);
        assert_eq!(best("x", &json!({})), None);
    }

    #[test]
    fn messages_are_sorted() {
        assert_eq!(
            Incoming::parse(
                r#"{"server_id":"s","server_version":"2.10.6","schema_version":32,"min_supported_schema_version":24}"#
            ),
            Incoming::Hello {
                schema: 32,
                min_schema: 24
            }
        );
        assert_eq!(
            Incoming::parse(r#"{"message_id":"7","result":true}"#),
            Incoming::Done {
                id: 7,
                result: json!(true),
                partial: false
            }
        );
        let failed = Incoming::parse(&format!(
            r#"{{"message_id":"8","error_code":20,"details":"bad token {}"}}"#,
            "t".repeat(40)
        ));
        assert_eq!(
            failed,
            Incoming::Failed {
                id: 8,
                code: 20,
                cause: "bad token …".into()
            }
        );
        assert!(matches!(
            Incoming::parse(r#"{"event":"player_updated","object_id":"cast-0001","data":{}}"#),
            Incoming::Event { .. }
        ));
        assert_eq!(Incoming::parse("not json"), Incoming::Other);
    }

    #[test]
    fn a_device_has_the_speaker_points() {
        let players = players();
        let instance = moli_core::InstanceId::from("musique");
        let device = device(&instance, &players["cast-0001"], Vec::new());
        for key in [
            "playing",
            "volume",
            "mute",
            "title",
            "artist",
            "play",
            "transport",
            "shuffle",
            "repeat",
        ] {
            assert!(device.point(key).is_some(), "{key}");
        }
        assert!(device.point("power").is_none());
        assert_eq!(device.id.as_str(), "musique:cast-0001");
    }
}
