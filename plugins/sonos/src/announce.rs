//! Spoken announcements: text → speech (a local Piper server) → a sound Moli
//! publishes for a few minutes → played by the speaker as an *audio clip*,
//! over what it was playing (the music dips, then comes back by itself).
//!
//! The audio clip goes through the speaker's local WebSocket API (port 1443,
//! the public key every local client uses): the household id, then the group
//! list to find this player, then `loadAudioClip`.

use moli_runtime::SendPermit;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context as _, bail, ensure};
use moli_net::PinnedTls;
use moli_net::ws::WebSocket;
use moli_runtime::MediaPublisher;
use moli_runtime::media::Image;
use serde::Deserialize;
use serde_json::{Value, json};

const WS_PORT: u16 = 1443;
const WS_PATH: &str = "/websocket/api";
/// The local API's public key (the same for every local client).
const API_KEY: &str = "123e4567-e89b-12d3-a456-426655440000";
const PROTOCOL: &str = "v1.api.smartspeaker.audio";
/// An announcement is a sentence or two, not a speech.
pub const MAX_TEXT: usize = 500;

/// `[driver.options.announce]`
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Moli as the speaker reaches it (`http://192.168.0.62:8790`): the
    /// speaker fetches the sound from there.
    pub media_base: String,
    /// The Wyoming speech server (Piper), `host:port`.
    #[serde(default = "default_tts")]
    pub tts: String,
    /// Piper voice (default: the server's).
    #[serde(default)]
    pub voice: Option<String>,
    /// Volume of the announcement, 0–100 (the speaker's own volume comes
    /// back afterwards). Home Assistant's script used 35.
    #[serde(default = "default_volume")]
    pub volume: u8,
}

fn default_tts() -> String {
    "127.0.0.1:10200".into()
}

fn default_volume() -> u8 {
    35
}

#[derive(Debug)]
pub struct Announcer {
    host: String,
    /// This player's id (`RINCON_…`, the UDN).
    player: String,
    config: Config,
    /// The speaker's certificate, pinned at first contact.
    pin: Option<String>,
    publisher: MediaPublisher,
    epoch: AtomicU64,
    active: AtomicBool,
    #[cfg(test)]
    wire: Option<Arc<super::announce_tests::Wire>>,
}

/// Announcements waiting at most: past it, a new one is refused (a burst
/// of alerts must not keep the speaker talking for minutes).
pub const MAX_WAITING: usize = 3;
/// An announcement that could not start within this delay is dropped: it
/// is no longer news.
pub const STALE_AFTER: Duration = Duration::from_secs(30);

impl Announcer {
    pub fn new(
        host: &str,
        player: &str,
        config: Config,
        pin: Option<String>,
        publisher: MediaPublisher,
    ) -> Arc<Self> {
        Arc::new(Self {
            host: host.to_owned(),
            player: player.to_owned(),
            config,
            pin,
            publisher,
            epoch: AtomicU64::new(0),
            active: AtomicBool::new(true),
            #[cfg(test)]
            wire: None,
        })
    }

    #[cfg(test)]
    pub(super) fn with_wire(
        mut announcer: Arc<Self>,
        wire: Arc<super::announce_tests::Wire>,
    ) -> Arc<Self> {
        Arc::get_mut(&mut announcer)
            .expect("new fixture announcer must have one owner")
            .wire = Some(wire);
        announcer
    }
    #[cfg(test)]
    pub(super) fn admitted(&self) {
        if let Some(wire) = &self.wire {
            wire.admitted.add_permits(1);
        }
    }
    pub(super) fn epoch(&self) -> u64 {
        self.epoch.load(Ordering::Acquire)
    }
    pub(super) fn silence(&self) {
        self.epoch.fetch_add(1, Ordering::AcqRel);
    }
    pub(super) fn stop(&self) {
        self.active.store(false, Ordering::Release);
        self.silence();
    }
    fn wanted(&self, live: &Live) -> bool {
        self.active.load(Ordering::Acquire)
            && self.epoch() == live.epoch
            && live.started.elapsed() < STALE_AFTER
            && live.permit.wanted()
    }
    async fn before<T>(
        &self,
        live: &Live,
        limit: Duration,
        work: impl std::future::Future<Output = anyhow::Result<T>>,
    ) -> anyhow::Result<T> {
        ensure!(
            self.wanted(live),
            moli_i18n::tr!("pilotes.ordres.non_envoye")
        );
        let until = live
            .permit
            .deadline()
            .min(live.started + STALE_AFTER)
            .min(Instant::now() + limit);
        let result = tokio::time::timeout_at(until.into(), work)
            .await
            .map_err(|_| anyhow::anyhow!(moli_i18n::tr!("pilotes.ordres.non_envoye")))??;
        ensure!(
            self.wanted(live),
            moli_i18n::tr!("pilotes.ordres.non_envoye")
        );
        Ok(result)
    }
    pub(super) async fn execute(&self, text: &str, live: &Live) -> Result<(), String> {
        self.announce(text, live)
            .await
            .map_err(|e| format!("{e:#}"))
    }
    async fn announce(&self, text: &str, live: &Live) -> anyhow::Result<()> {
        let (tts_host, tts_port) = self
            .config
            .tts
            .rsplit_once(':')
            .and_then(|(h, p)| Some((h, p.parse::<u16>().ok()?)))
            .context("tts must be host:port")?;
        let wav = self
            .before(
                live,
                Duration::from_secs(30),
                self.synthesize(
                    tts_host,
                    tts_port,
                    self.config.voice.as_deref(),
                    text,
                    Duration::from_secs(30),
                ),
            )
            .await?;
        ensure!(
            self.wanted(live),
            moli_i18n::tr!("pilotes.ordres.non_envoye")
        );
        let name = self
            .publisher
            .publish(
                "wav",
                Image {
                    content_type: "audio/wav".into(),
                    bytes: wav,
                },
            )
            .context("no random name for the sound")?;
        let url = format!(
            "{}/api/media/{name}",
            self.config.media_base.trim_end_matches('/')
        );
        let mut ws = self
            .before(live, Duration::from_secs(12), self.connect())
            .await?;
        self.play_on(&mut ws, &url, live).await
    }

    async fn connect(&self) -> anyhow::Result<Socket> {
        #[cfg(test)]
        if let Some(wire) = &self.wire {
            return Ok(Socket::Synthetic(wire.connect().await));
        }
        #[cfg(test)]
        ensure!(
            self.host != "127.0.0.1",
            "synthetic owner has no WS transport"
        );
        let tls = PinnedTls::new(self.pin.clone())?;
        Ok(Socket::Network(Box::new(
            WebSocket::connect(
                &self.host,
                WS_PORT,
                WS_PATH,
                &[
                    ("X-Sonos-Api-Key", API_KEY),
                    ("Sec-WebSocket-Protocol", PROTOCOL),
                ],
                &tls,
            )
            .await?,
        )))
    }

    async fn synthesize(
        &self,
        host: &str,
        port: u16,
        voice: Option<&str>,
        text: &str,
        limit: Duration,
    ) -> anyhow::Result<Vec<u8>> {
        #[cfg(test)]
        if let Some(wire) = &self.wire {
            return wire.synthesize(text).await;
        }
        moli_net::wyoming::synthesize(host, port, voice, text, limit).await
    }

    async fn play_on(&self, ws: &mut Socket, url: &str, live: &Live) -> anyhow::Result<()> {
        // An empty request: the speaker answers with an error, but its
        // header carries the household id (what sonos-websocket does too).
        let (header, _) = self
            .before(live, Duration::from_secs(10), exchange(ws, json!([{}, {}])))
            .await?;
        let household = header
            .get("householdId")
            .and_then(Value::as_str)
            .context("no household id")?
            .to_owned();
        let (_,groups)=self.before(live,Duration::from_secs(10),ask(ws,json!([{ "namespace":"groups:1","command":"getGroups","householdId":household},{}]))).await?;
        let player = player_id(&groups, &self.player, &self.host)
            .context("this speaker is not in its household's player list")?;
        // Subscription stays best effort, but permission is checked again at load.
        let (subscription_header,subscription_body)=self.before(live,Duration::from_secs(10),exchange(ws,json!([{ "namespace":"audioClip:1","command":"subscribe","playerId":player},{}]))).await?;
        // An attributed refusal is best effort. Transport/shape failures leave an
        // unresolved command: close this socket before a load can ever be sent.
        if let Err(error) = refused(&subscription_header, &subscription_body) {
            tracing::debug!(error=%error,"audio clip events not subscribed");
        }
        let request = json!([
            {"namespace":"audioClip:1","command":"loadAudioClip","playerId":player},
            {"name":"Moli","appId":"local.moli.os","streamUrl":url,"volume":self.config.volume.min(100)}
        ]);
        let request_text = request.to_string();
        let allowed = || self.wanted(live) && live.permit.begin_send();
        let sent = tokio::time::timeout_at(
            live.permit.deadline().into(),
            ws.send_text_if(&request_text, allowed),
        )
        .await
        .map_err(|_| anyhow::anyhow!(issue(&live.permit)))?
        .map_err(|_| anyhow::anyhow!(issue(&live.permit)))?;
        ensure!(sent, moli_i18n::tr!("pilotes.ordres.non_envoye"));
        // After handoff retain the bounded answer, even if caller/policy leaves.
        let (header, body) = response(ws, &request[0])
            .await
            .map_err(|_| anyhow::anyhow!(issue(&live.permit)))?;
        refused(&header, &body)?;
        live.progress.accepted.store(true, Ordering::Release);
        live.progress.changed.notify_one();
        tracing::info!("announcement accepted by the speaker; playback not yet confirmed");
        let clip = body
            .get("audioClipId")
            .or_else(|| body.get("id"))
            .and_then(Value::as_str);
        follow(ws, clip).await
    }
}

#[derive(Debug, Default)]
pub(super) struct Progress {
    pub accepted: AtomicBool,
    pub changed: tokio::sync::Notify,
}
pub(super) struct Live {
    pub permit: SendPermit,
    pub epoch: u64,
    pub started: Instant,
    pub progress: Arc<Progress>,
}
pub(super) fn issue(permit: &SendPermit) -> String {
    if permit.emitted() {
        moli_i18n::tr!("pilotes.sonos.annonce_non_confirmee")
    } else {
        moli_i18n::tr!("pilotes.ordres.non_envoye")
    }
}

enum Socket {
    Network(Box<WebSocket>),
    #[cfg(test)]
    Synthetic(super::announce_tests::Session),
}
impl Socket {
    async fn send_text(&mut self, text: &str) -> anyhow::Result<()> {
        match self {
            Self::Network(ws) => ws.send_text(text).await,
            #[cfg(test)]
            Self::Synthetic(ws) => {
                ws.send(text, || true).await?;
                Ok(())
            }
        }
    }
    async fn send_text_if(
        &mut self,
        text: &str,
        allowed: impl Fn() -> bool + Send + Sync,
    ) -> anyhow::Result<bool> {
        match self {
            Self::Network(ws) => ws.send_text_if(text, allowed).await,
            #[cfg(test)]
            Self::Synthetic(ws) => ws.send(text, allowed).await,
        }
    }
    async fn recv_text(&mut self, limit: Duration) -> anyhow::Result<String> {
        match self {
            Self::Network(ws) => Box::pin(ws.recv_text(limit)).await,
            #[cfg(test)]
            Self::Synthetic(ws) => ws.recv(limit).await,
        }
    }
}

/// Listens to the clip a little: a speaker that cannot fetch or play the
/// sound says so only there.
async fn follow(ws: &mut Socket, clip_id: Option<&str>) -> anyhow::Result<()> {
    let clip_id = clip_id.context(moli_i18n::tr!("pilotes.sonos.annonce_non_confirmee"))?;
    let until = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let left = until.saturating_duration_since(tokio::time::Instant::now());
        if left.is_zero() {
            bail!(moli_i18n::tr!("pilotes.sonos.annonce_non_confirmee"));
        }
        let text = ws
            .recv_text(left)
            .await
            .map_err(|_| anyhow::anyhow!(moli_i18n::tr!("pilotes.sonos.annonce_non_confirmee")))?;
        let event: Value = serde_json::from_str(&text).unwrap_or_default();
        let clips = event
            .get(1)
            .and_then(|b| b.get("audioClips"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for clip in &clips {
            if clip
                .get("id")
                .or_else(|| clip.get("audioClipId"))
                .and_then(Value::as_str)
                != Some(clip_id)
            {
                continue;
            }
            let status = clip.get("status").and_then(Value::as_str).unwrap_or("");
            tracing::info!(status, clip = %clip, "announcement status");
            match status {
                "ERROR" => bail!(moli_i18n::tr!(
                    "pilotes.sonos.lecture_impossible",
                    reason = clip.get("errorCode").and_then(Value::as_str).map_or_else(
                        || moli_i18n::tr!("pilotes.sonos.sans_raison"),
                        str::to_owned
                    )
                )),
                "DONE" => return Ok(()),
                "DISMISSED" => bail!(moli_i18n::tr!("pilotes.sonos.annonce_non_confirmee")),
                _ => {}
            }
        }
    }
}

/// One request, one answer: `[header, body]`, a refusal being an error.
async fn ask(ws: &mut Socket, request: Value) -> anyhow::Result<(Value, Value)> {
    let (header, body) = exchange(ws, request).await?;
    refused(&header, &body)?;
    Ok((header, body))
}

/// One request, one answer, whatever it says.
async fn exchange(ws: &mut Socket, request: Value) -> anyhow::Result<(Value, Value)> {
    ws.send_text(&request.to_string()).await?;
    response(ws, &request[0]).await
}
async fn response(ws: &mut Socket, expected: &Value) -> anyhow::Result<(Value, Value)> {
    let reading = async {
        loop {
            let answer: Value = serde_json::from_str(&ws.recv_text(Duration::from_secs(10)).await?)
                .context("the speaker's answer is not JSON")?;
            let invalid = || anyhow::anyhow!(moli_i18n::tr!("pilotes.sonos.annonce_non_confirmee"));
            let packet = answer
                .as_array()
                .filter(|packet| packet.len() == 2)
                .ok_or_else(invalid)?;
            ensure!(
                packet[0].is_object() && packet[1].is_object(),
                moli_i18n::tr!("pilotes.sonos.annonce_non_confirmee")
            );
            let header = packet[0].clone();
            let body = packet[1].clone();
            if header.get("type").and_then(Value::as_str) == Some("event")
                || body.get("audioClips").is_some()
            {
                continue;
            }
            // Local WS permits bare ACKs. Attribution also relies on exactly one
            // outstanding command; an ambiguous preparation never reuses a socket.
            let global_refusal = header.get("success") == Some(&Value::Bool(false))
                && body.get("_objectType").and_then(Value::as_str) == Some("globalError");
            if ["namespace", "command", "playerId", "householdId"]
                .into_iter()
                .any(|key| {
                    if key == "namespace" && global_refusal {
                        return false;
                    }
                    header
                        .get(key)
                        .zip(expected.get(key))
                        .is_some_and(|(actual, wanted)| actual != wanted)
                })
            {
                continue;
            }
            if expected.as_object().is_some_and(serde_json::Map::is_empty) {
                ensure!(
                    header
                        .get("householdId")
                        .and_then(Value::as_str)
                        .is_some_and(|value| !value.is_empty()),
                    moli_i18n::tr!("pilotes.sonos.annonce_non_confirmee")
                );
            } else {
                let success = header
                    .get("success")
                    .and_then(Value::as_bool)
                    .ok_or_else(invalid)?;
                if success && expected.get("command").and_then(Value::as_str) == Some("getGroups") {
                    ensure!(
                        body.get("players").and_then(Value::as_array).is_some(),
                        moli_i18n::tr!("pilotes.sonos.annonce_non_confirmee")
                    );
                }
            }
            return Ok((header, body));
        }
    };
    tokio::time::timeout(Duration::from_secs(10), reading)
        .await
        .context(moli_i18n::tr!("pilotes.sonos.annonce_non_confirmee"))?
}

/// The speaker's way of saying no.
fn refused(header: &Value, body: &Value) -> anyhow::Result<()> {
    let error = header.get("success") == Some(&Value::Bool(false))
        || body.get("_objectType").and_then(Value::as_str) == Some("globalError");
    if error {
        bail!(moli_i18n::tr!(
            "pilotes.sonos.refus_enceinte",
            reason = body
                .get("errorCode")
                .or_else(|| body.get("reason"))
                .and_then(Value::as_str)
                .map_or_else(
                    || moli_i18n::tr!("pilotes.sonos.erreur_inconnue"),
                    str::to_owned
                )
        ));
    }
    Ok(())
}

/// This player in `getGroups`: by id (the UDN), else by its websocket URL.
fn player_id(groups: &Value, udn: &str, host: &str) -> Option<String> {
    let players = groups.get("players")?.as_array()?;
    let url = format!("wss://{host}:{WS_PORT}{WS_PATH}");
    players
        .iter()
        .find(|p| p.get("id").and_then(Value::as_str) == Some(udn))
        .or_else(|| {
            players
                .iter()
                .find(|p| p.get("websocketUrl").and_then(Value::as_str) == Some(url.as_str()))
        })
        .and_then(|p| p.get("id").and_then(Value::as_str))
        .map(str::to_owned)
}

pub fn check_text(text: &str) -> anyhow::Result<&str> {
    let text = text.trim();
    ensure!(
        !text.is_empty(),
        moli_i18n::tr!("pilotes.sonos.rien_a_dire")
    );
    ensure!(
        text.chars().count() <= MAX_TEXT,
        moli_i18n::tr!("pilotes.sonos.annonce_longueur", max = MAX_TEXT)
    );
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_this_player_and_reads_refusals() {
        let groups = json!({ "players": [
            { "id": "RINCON_AAA01400", "websocketUrl": "wss://192.168.0.10:1443/websocket/api" },
            { "id": "RINCON_BBB01400", "websocketUrl": "wss://192.168.0.11:1443/websocket/api" }
        ]});
        assert_eq!(
            player_id(&groups, "RINCON_BBB01400", "x").as_deref(),
            Some("RINCON_BBB01400")
        );
        assert_eq!(
            player_id(&groups, "other", "192.168.0.10").as_deref(),
            Some("RINCON_AAA01400")
        );
        assert_eq!(player_id(&groups, "other", "192.168.0.99"), None);
        assert!(refused(&json!({"success": true}), &json!({})).is_ok());
        let no = refused(
            &json!({"success": false}),
            &json!({"_objectType": "globalError", "errorCode": "ERROR_INVALID_PARAMETER"}),
        );
        assert!(format!("{no:?}").contains("ERROR_INVALID_PARAMETER"));
        assert!(check_text("  ").is_err());
        assert!(check_text(&"a".repeat(MAX_TEXT + 1)).is_err());
        assert_eq!(check_text(" Quelqu'un sonne ").unwrap(), "Quelqu'un sonne");
    }
}
