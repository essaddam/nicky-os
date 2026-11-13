//! Reolink cameras and doorbells behind a Home Hub (or one camera/NVR),
//! through the HTTPS API: motion, AI detections (person, vehicle, animal,
//! package) and the doorbell button. A camera with a speaker (a doorbell)
//! also says what Moli writes to its `say` point (`talk.rs`).
//!
//! Credentials come from the encrypted secret store (`username`,
//! `password`). The station's self-signed certificate is pinned on first
//! contact, *before* any credential is sent. Events are polled once a
//! second on a kept-alive connection; one session (token) is kept across
//! driver restarts, since stations cap concurrent sessions.

mod door;
mod listen;
#[cfg(test)]
mod order_tests;
mod orders;
mod rtsp;
mod talk;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context as _, bail};
use moli_core::{Access, Device, DeviceId, Kind, PointSpec, Semantic, Value};
use moli_net::{Method, PIN_MISMATCH, PinnedHttps};
use moli_runtime::media::{Image, SnapshotSource};
use moli_runtime::{BoxFuture, CommandRequest, Driver, DriverCtx};
use serde::Deserialize;
use serde_json::{Value as Json, json};
use tokio::time::Instant;

const USERNAME: &str = "username";
const PASSWORD: &str = "password";
const CERT: &str = "cert";
const POLL: Duration = Duration::from_secs(1);
/// Channel list and names refresh.
const RESCAN: Duration = Duration::from_secs(300);
const BACKOFF_MAX: Duration = Duration::from_secs(60);
/// Renew the token this long before its lease ends.
const LEASE_MARGIN: Duration = Duration::from_secs(60);
/// What a doorbell may say at once.
const MAX_SAY: usize = 500;
/// Reolink session errors: « please login first », « login failed ».
const LOGIN_CODES: [i64; 2] = [-6, -7];

/// Event kinds as the API names them, and how Moli shows them (the key of
/// the label in the catalogue).
const EVENTS: [(&str, &str, &str); 6] = [
    ("md", "motion", "pilotes.reolink.mouvement"),
    ("people", "person", "pilotes.reolink.personne"),
    ("vehicle", "vehicle", "pilotes.reolink.vehicule"),
    ("dog_cat", "animal", "pilotes.reolink.animal"),
    ("package", "package", "pilotes.reolink.colis"),
    ("visitor", "doorbell", "pilotes.reolink.sonnette"),
];

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    /// The station's RTSP server: the doorbell's speaker is reached there.
    #[serde(default = "default_rtsp_port")]
    pub rtsp_port: u16,
    /// The doorbell answers when someone rings (absent: it does not).
    #[serde(default)]
    pub interphone: Option<door::Interphone>,
}

fn default_port() -> u16 {
    443
}

fn default_rtsp_port() -> u16 {
    554
}

/// A session token and when it must be renewed. Never printed.
#[derive(Clone)]
struct Token {
    name: String,
    renew_at: Instant,
}

#[derive(Debug)]
pub struct Reolink {
    config: Config,
    /// Survives driver restarts: one session, not one per restart.
    token: Arc<Mutex<Option<Token>>>,
}

impl Reolink {
    #[must_use]
    pub fn new(config: Config) -> Self {
        Self {
            config,
            token: Arc::new(Mutex::new(None)),
        }
    }
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Token(<redacted>)")
    }
}

impl Driver for Reolink {
    fn kind(&self) -> &'static str {
        "reolink"
    }

    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(run(&self.config, Arc::clone(&self.token), ctx))
    }
}

/// A logged-in session with the station.
struct Session {
    #[cfg(test)]
    wire: Option<Arc<order_tests::Wire>>,
    http: PinnedHttps,
    username: String,
    password: String,
    token: Arc<Mutex<Option<Token>>>,
}

/// The answer of one command in a batch, or why it failed.
fn value(answer: &Json) -> Result<&Json, String> {
    if answer["code"].as_i64().unwrap_or(0) == 0 {
        Ok(&answer["value"])
    } else {
        Err(answer["error"]["detail"]
            .as_str()
            .unwrap_or("error")
            .to_owned())
    }
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("station", &self.http.host())
            .finish_non_exhaustive()
    }
}

/// One camera's images, through the station's session.
#[derive(Debug)]
struct ChannelImages {
    session: Arc<Session>,
    channel: u64,
}

impl SnapshotSource for ChannelImages {
    fn snapshot(&self) -> BoxFuture<'_, anyhow::Result<Image>> {
        Box::pin(self.session.snap(self.channel))
    }
}

impl Session {
    /// A JPEG from one channel. A refusal (expired token…) logs in again
    /// once. The token travels in the URL: no error ever quotes the URL.
    async fn snap(&self, channel: u64) -> anyhow::Result<Image> {
        #[cfg(test)]
        anyhow::ensure!(self.wire.is_some(), "snapshot fixture required before I/O");
        #[cfg(test)]
        if self.wire.is_some() {
            return Ok(order_tests::Wire::snapshot());
        }
        for attempt in 0..2 {
            let token = match self.current() {
                Some(token) => token,
                None => self.login().await?,
            };
            let path = format!(
                "/cgi-bin/api.cgi?cmd=Snap&channel={channel}&rs=moli{}&token={token}",
                moli_core::now_ms()
            );
            let request = moli_net::empty(self.http.request(Method::GET, &path))?;
            // A battery camera wakes up first: up to ~10 s.
            let (status, bytes) = self
                .http
                .send_slow(request, Duration::from_secs(14))
                .await?;
            if status.is_success() && bytes.starts_with(&[0xFF, 0xD8]) {
                return Ok(Image {
                    content_type: "image/jpeg".into(),
                    bytes: bytes.to_vec(),
                });
            }
            if attempt == 0 {
                *self.token.lock().unwrap_or_else(PoisonError::into_inner) = None;
            }
        }
        bail!(moli_i18n::tr!("pilotes.reolink.aucune_image"))
    }

    fn current(&self) -> Option<String> {
        let token = self.token.lock().unwrap_or_else(PoisonError::into_inner);
        token
            .as_ref()
            .filter(|t| Instant::now() < t.renew_at)
            .map(|t| t.name.clone())
    }

    /// One batch; the per-command answers (each may hold its own error).
    async fn call(&self, cmd: &str, body: &Json) -> anyhow::Result<Vec<Json>> {
        let token = match self.current() {
            Some(token) => token,
            None => self.login().await?,
        };
        match self.raw(cmd, body, Some(&token)).await {
            Err(e) if e.to_string().contains("new login") => {
                // The station forgot us (restart): once more.
                let token = self.login().await?;
                self.raw(cmd, body, Some(&token)).await
            }
            other => other,
        }
    }

    async fn raw(&self, cmd: &str, body: &Json, token: Option<&str>) -> anyhow::Result<Vec<Json>> {
        #[cfg(test)]
        anyhow::ensure!(self.wire.is_some(), "HTTP fixture required before I/O");
        #[cfg(test)]
        if let Some(wire) = &self.wire {
            return wire.http(cmd, body).await;
        }
        let mut path = format!("/api.cgi?cmd={cmd}");
        if let Some(token) = token {
            path.push_str("&token=");
            path.push_str(token);
        }
        let request = moli_net::json_body(self.http.request(Method::POST, &path), body)?;
        let (status, bytes) = if cmd == "Login" {
            self.http.send_once(request).await?
        } else {
            self.http.send(request).await?
        };
        if !status.is_success() {
            bail!("station answered {status}");
        }
        let answers: Vec<Json> = serde_json::from_slice(&bytes).context("station answer")?;
        if answers
            .iter()
            .any(|a| LOGIN_CODES.contains(&a["error"]["rspCode"].as_i64().unwrap_or(0)))
        {
            bail!("station wants a new login");
        }
        Ok(answers)
    }

    async fn login(&self) -> anyhow::Result<String> {
        *self.token.lock().unwrap_or_else(PoisonError::into_inner) = None;
        let body = json!([{ "cmd": "Login", "action": 0, "param": { "User": {
            "Version": "0", "userName": self.username, "password": self.password } } }]);
        let answers = self.raw("Login", &body, None).await.context("login")?;
        let token = answers
            .first()
            .map(value)
            .context("login: empty answer")?
            .map_err(|e| anyhow::anyhow!("login refused: {e}"))?;
        let name = token["Token"]["name"]
            .as_str()
            .context("login: no token")?
            .to_owned();
        let lease = Duration::from_secs(token["Token"]["leaseTime"].as_u64().unwrap_or(3600));
        *self.token.lock().unwrap_or_else(PoisonError::into_inner) = Some(Token {
            name: name.clone(),
            renew_at: Instant::now() + lease.saturating_sub(LEASE_MARGIN),
        });
        Ok(name)
    }
}

/// One camera (or doorbell) channel of the station.
#[derive(Clone, Debug, PartialEq)]
struct Channel {
    number: u64,
    /// The camera's own UID: its identity, whatever channel it is plugged
    /// into. Empty on firmwares that do not report it.
    uid: String,
    name: String,
    online: bool,
    /// API event names this channel supports.
    events: Vec<&'static str>,
    /// It has a speaker Moli can talk through (`None`: not asked yet).
    talks: Option<bool>,
}

fn point(key: &str, label: &str) -> PointSpec {
    PointSpec {
        key: key.into(),
        label: label.into(),
        kind: Kind::Binary,
        access: Access {
            read: true,
            write: false,
        },
        unit: None,
        semantic: Semantic::infer(key, None),
    }
}

fn channel_id(ctx: &DriverCtx, channel: &Channel) -> DeviceId {
    if channel.uid.is_empty() {
        ctx.device_id(&format!("ch{}", channel.number))
    } else {
        ctx.device_id(&channel.uid)
    }
}

fn channel_device(ctx: &DriverCtx, model: &str, channel: &Channel) -> Device {
    Device {
        id: channel_id(ctx, channel),
        instance: ctx.instance().clone(),
        native_name: channel.name.as_str().into(),
        manufacturer: Some("Reolink".into()),
        model: Some(model.into()),
        description: None,
        native_room: None,
        members: Vec::new(),
        points: EVENTS
            .iter()
            .filter(|(api, _, _)| channel.events.contains(api))
            .map(|(_, key, label)| point(key, &moli_i18n::tr(label)))
            .chain((channel.talks == Some(true)).then(|| PointSpec {
                kind: Kind::Text,
                access: Access {
                    read: true,
                    write: true,
                },
                semantic: Semantic::Other,
                ..point("say", &moli_i18n::tr!("pilotes.reolink.dire"))
            }))
            .collect(),
    }
}

/// Which events a `GetEvents` answer says the channel supports, and their
/// states (`md`/`visitor` at the top, AI kinds under `ai`).
fn read_events(value: &Json) -> Vec<(&'static str, bool, bool)> {
    EVENTS
        .iter()
        .filter_map(|(api, _, _)| {
            let e = value.get(*api).or_else(|| value["ai"].get(*api))?;
            Some((
                *api,
                e["support"].as_i64() == Some(1),
                e["alarm_state"].as_i64() == Some(1),
            ))
        })
        .collect()
}

/// The station's model and channels (named or online ones).
/// The device and its channels. `verbose`: say what each slot holds (the
/// first scan, so that a missing camera can be explained from the log).
async fn scan(session: &Session, verbose: bool) -> anyhow::Result<(String, Vec<Channel>)> {
    let info = session
        .call(
            "GetDevInfo",
            &json!([{ "cmd": "GetDevInfo", "action": 0, "param": {} }]),
        )
        .await?;
    let model = info
        .first()
        .and_then(|a| value(a).ok())
        .and_then(|v| v["DevInfo"]["model"].as_str())
        .unwrap_or("Reolink")
        .to_owned();
    let status = session
        .call(
            "GetChannelstatus",
            &json!([{ "cmd": "GetChannelstatus", "action": 0, "param": {} }]),
        )
        .await?;
    let status = status
        .first()
        .map(value)
        .context("no channel status")?
        .map_err(|e| anyhow::anyhow!("channel status: {e}"))?;
    let mut channels = Vec::new();
    for ch in status["status"].as_array().into_iter().flatten() {
        let number = ch["channel"].as_u64().unwrap_or(0);
        let online = ch["online"].as_i64() == Some(1);
        let name = ch["name"].as_str().filter(|n| !n.is_empty());
        let uid = ch["uid"].as_str().filter(|u| !u.is_empty());
        if verbose {
            tracing::info!(
                number,
                online,
                sleeping = ch["sleep"].as_i64() == Some(1),
                named = name.is_some(),
                camera = uid.is_some(),
                "reolink channel"
            );
        }
        // An empty slot has neither name nor camera; an offline camera
        // (battery, unplugged) still has its uid.
        if !online && name.is_none() && uid.is_none() {
            continue;
        }
        let events = if online {
            let answers = session
                .call(
                    "GetEvents",
                    &json!([{ "cmd": "GetEvents", "action": 0, "param": { "channel": number } }]),
                )
                .await?;
            answers
                .first()
                .and_then(|a| value(a).ok())
                .map(|v| {
                    read_events(v)
                        .into_iter()
                        .filter(|(_, support, _)| *support)
                        .map(|(api, _, _)| api)
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        channels.push(Channel {
            number,
            uid: ch["uid"].as_str().unwrap_or_default().to_owned(),
            name: name.map_or_else(
                || moli_i18n::tr!("pilotes.reolink.camera", number = number),
                str::to_owned,
            ),
            online,
            events,
            talks: None,
        });
    }
    Ok((model, channels))
}

#[derive(Default)]
struct Seam {
    #[cfg(test)]
    wire: Option<Arc<order_tests::Wire>>,
}
fn fixture_allowed(seam: &Seam) -> bool {
    #[cfg(test)]
    {
        seam.wire.is_some()
    }
    #[cfg(not(test))]
    {
        let _ = seam;
        true
    }
}
async fn next_command(ctx: &mut DriverCtx, station: &rtsp::Station) -> Option<CommandRequest> {
    #[cfg(test)]
    {
        return station
            .wire
            .as_ref()
            .expect("fixture before command receive")
            .next(ctx)
            .await;
    }
    #[cfg(not(test))]
    {
        let _ = station;
        ctx.next_command().await
    }
}
async fn run(
    config: &Config,
    token: Arc<Mutex<Option<Token>>>,
    ctx: &mut DriverCtx,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        fixture_allowed(&Seam::default()),
        "synthetic fixture required before configuration I/O"
    );
    let (Some(username), Some(password)) = (ctx.secret(USERNAME), ctx.secret(PASSWORD)) else {
        ctx.wait_for(moli_i18n::tr!(
            "pilotes.reolink.identifiants_manquants",
            instance = ctx.instance(),
            username = USERNAME,
            password = PASSWORD
        ));
        while let Some(command) = ctx.next_command().await {
            command.reply(Err(orders::unsent()));
        }
        return Ok(());
    };
    let setup = bootstrap(
        config.clone(),
        token,
        ctx.scoped_secrets(),
        ctx.instance().to_string(),
        username,
        password,
    );
    tokio::pin!(setup);
    let (session, doors) = loop {
        tokio::select! {
            command=ctx.next_command()=>{let Some(command)=command else{return Ok(());};command.reply(Err(orders::unsent()));},
            result=&mut setup=>break result?,
        }
    };
    serve(ctx, &session, &doors).await
}
async fn bootstrap(
    config: Config,
    token: Arc<Mutex<Option<Token>>>,
    secrets: moli_runtime::ScopedSecrets,
    instance: String,
    username: String,
    password: String,
) -> anyhow::Result<(Arc<Session>, Arc<door::Doors>)> {
    let pin = if let Some(pin) = secrets.get(CERT) {
        pin
    } else {
        first_pin(&config, &secrets, &instance).await?
    };
    let station = rtsp::Station {
        host: config.host.clone(),
        port: config.rtsp_port,
        user: username.clone(),
        password: password.clone(),
        #[cfg(test)]
        wire: None,
    };
    let session = Arc::new(Session {
        http: PinnedHttps::new(&config.host, config.port, Some(pin))?,
        username,
        password,
        token,
        #[cfg(test)]
        wire: None,
    });
    Ok((
        session,
        Arc::new(door::Doors::new(station, config.interphone)),
    ))
}
/// Same bare handshake/store ordering; owned secrets keep receive unborrowed.
async fn first_pin(
    config: &Config,
    secrets: &moli_runtime::ScopedSecrets,
    instance: &str,
) -> anyhow::Result<String> {
    if !secrets.available() {
        bail!("cannot pin the station's certificate: the secret store is unavailable");
    }
    let probe = PinnedHttps::new(&config.host, config.port, None)?;
    probe.handshake().await.context("first contact")?;
    let seen = probe.seen_fingerprint().context("no certificate seen")?;
    secrets.store(CERT, &seen).await?;
    tracing::info!(%instance,"reolink certificate pinned");
    Ok(seen)
}
enum Reading {
    Scan(String, Vec<Channel>),
    Events(Vec<Channel>, Vec<Json>),
}

async fn serve(
    ctx: &mut DriverCtx,
    session: &Arc<Session>,
    doors: &Arc<door::Doors>,
) -> anyhow::Result<()> {
    let mut last = BTreeMap::new();
    let mut channels = BTreeMap::new();
    let mut backoff = Duration::from_secs(2);
    let mut retry_at = Some(Instant::now());
    let mut rescan_at = Instant::now();
    let mut ready = false;
    let mut closing = false;
    let mut waiting = false;
    let mut fatal = None;
    let mut media = orders::Work::new(Arc::clone(doors), ctx.media_publisher());
    let mut readings = orders::Tasks::new("read", doors);
    let mut poll = tokio::time::interval(POLL);
    poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        media.tick();
        if !closing && !waiting {
            media.schedule();
        }
        if closing && media.empty() && readings.is_empty() {
            break;
        }
        let has_media = media.has_jobs();
        let has_read = !readings.is_empty();
        tokio::select! {
            command=next_command(ctx,doors.station()),if !closing=>{
                if let Some(command)=command{if waiting{command.reply(Err(orders::unsent()));}else{match speak(ctx,&channels,&command){Ok(speech)=>media.push(command,speech),Err(error)=>command.reply(Err(error))}}}
                else{closing=true;media.stop();readings.abort_all();}
            },
            ()=tokio::time::sleep(orders::TICK),if !media.empty()=>{},
            event=media.receiver.recv()=>{if let Some(event)=event{media.event(event);}},
            joined=media.jobs.join_next_with_id(),if has_media=>media.completed(joined),
            joined=readings.join_next(),if has_read=>{
                if let Some(joined)=joined{
                    #[cfg(test)]doors.station().wire.as_ref().expect("fixture read join").collected("read",joined.as_ref().err(),closing);
                    match joined{
                        Ok(result) if !closing=>match result{
                            Ok(reading)=>{
                                match reading{
                                    Reading::Scan(found_model,found)=>{apply_scan(ctx,session,&mut media,&found_model,&mut channels,found);rescan_at=Instant::now()+RESCAN;},
                                    Reading::Events(online,answers)=>{let risen=apply_events(ctx,&online,&answers,&mut last);#[cfg(test)]doors.station().wire.as_ref().expect("fixture poll applied").poll_applied();at_the_door(ctx,doors,&channels,&risen,&mut media);},
                                }
                                retry_at=None;backoff=Duration::from_secs(2);
                                if !ready{ready=true;ctx.ready();#[cfg(test)]doors.station().wire.as_ref().expect("fixture ready").became_ready();}
                            }
                            Err(error)=>{waiting=read_failed(ctx,&channels,&error,&mut retry_at,&mut backoff);if waiting{media.stop();}},
                        },
                        Err(error) if !closing=>{fatal=Some(anyhow::anyhow!("Reolink read task join: {error}"));closing=true;media.stop();readings.abort_all();},
                        _=>{},
                    }
                }
            },
            _=poll.tick(),if !closing&&!waiting&&!has_read=>{
                if retry_at.is_some_and(|at|Instant::now()<at){continue;}
                let session=Arc::clone(session);let station=doors.station().clone();let known=channels.clone();let instance=ctx.instance().to_string();
                let scan=retry_at.is_some()||Instant::now()>=rescan_at;
                readings.spawn(async move{if scan{let(model,found)=collect_scan(&session,&station,&known,&instance).await?;Ok(Reading::Scan(model,found))}else{let(online,answers)=collect_events(&session,&known).await?;Ok(Reading::Events(online,answers))}});
            },
        }
    }
    if let Some(error) = fatal {
        return Err(error);
    }
    Ok(())
}
fn read_failed(
    ctx: &DriverCtx,
    channels: &BTreeMap<u64, Channel>,
    error: &anyhow::Error,
    retry_at: &mut Option<Instant>,
    backoff: &mut Duration,
) -> bool {
    unavailable(ctx, channels);
    if format!("{error:#}").contains(PIN_MISMATCH) {
        ctx.wait_for(moli_i18n::tr!(
            "pilotes.reolink.certificat_change",
            instance = ctx.instance(),
            key = CERT
        ));
        return true;
    }
    tracing::warn!(instance=%ctx.instance(),error=%error,retry_in=?backoff,"reolink station unreachable");
    *retry_at = Some(Instant::now() + *backoff);
    *backoff = (*backoff * 2).min(BACKOFF_MAX);
    false
}

/// Station down: nothing is known any more — no stale « person seen ».
fn unavailable(ctx: &DriverCtx, channels: &BTreeMap<u64, Channel>) {
    for channel in channels.values() {
        let id = channel_id(ctx, channel);
        ctx.set_availability(&id, false);
        for (api, key, _) in EVENTS {
            if channel.events.contains(&api) {
                ctx.set_state(&id, key, Value::Null);
            }
        }
    }
}

async fn collect_scan(
    session: &Session,
    station: &rtsp::Station,
    known: &BTreeMap<u64, Channel>,
    instance: &str,
) -> anyhow::Result<(String, Vec<Channel>)> {
    let (model, found) = scan(session, known.is_empty()).await?;
    let mut channels = Vec::new();
    for channel in found {
        let old = known.get(&channel.number);
        let mut channel = match old {
            Some(old) if !channel.online => Channel {
                events: old.events.clone(),
                ..channel
            },
            _ => channel,
        };
        channel.talks = old
            .filter(|old| old.uid == channel.uid)
            .and_then(|old| old.talks);
        if channel.talks.is_none() && channel.online {
            match talk::offers(station, channel.number).await {
                Ok(talks) => {
                    tracing::info!(%instance,channel=channel.number,talks,"reolink speaker");
                    channel.talks = Some(talks);
                }
                Err(error) => {
                    tracing::debug!(%instance,channel=channel.number,error=%error,"reolink back channel not asked");
                }
            }
        }
        channels.push(channel);
    }
    Ok((model, channels))
}
fn apply_scan(
    ctx: &DriverCtx,
    session: &Arc<Session>,
    media: &mut orders::Work,
    model: &str,
    channels: &mut BTreeMap<u64, Channel>,
    found: Vec<Channel>,
) {
    for channel in found {
        let known = channels.get(&channel.number);
        if let Some(old) = known
            && channel_id(ctx, old) != channel_id(ctx, &channel)
        {
            media.invalidate(old.number, &channel_id(ctx, old).to_string());
        }
        if known != Some(&channel) {
            ctx.upsert_device(channel_device(ctx, model, &channel));
            ctx.provide_snapshots(
                &channel_id(ctx, &channel),
                Arc::new(ChannelImages {
                    session: Arc::clone(session),
                    channel: channel.number,
                }),
            );
        }
        ctx.set_availability(&channel_id(ctx, &channel), channel.online);
        channels.insert(channel.number, channel);
    }
}

/// Validate the sentence; the owned lane alone decides when it is handed over.
fn speak(
    ctx: &DriverCtx,
    channels: &BTreeMap<u64, Channel>,
    command: &CommandRequest,
) -> Result<orders::Speech, String> {
    if &*command.key != "say" {
        return Err(moli_i18n::tr!("pilotes.reolink.lecture_seule"));
    }
    let channel = channels
        .values()
        .find(|c| c.talks == Some(true) && channel_id(ctx, c) == command.device.id)
        .ok_or_else(|| moli_i18n::tr!("pilotes.reolink.sans_haut_parleur"))?;
    let text = match &command.value {
        Value::Text(text) if !text.trim().is_empty() && text.trim().chars().count() <= MAX_SAY => {
            text.trim().to_owned()
        }
        _ => return Err(moli_i18n::tr!("pilotes.reolink.phrase")),
    };
    let brain = ctx
        .voice_brain()
        .ok_or_else(|| moli_i18n::tr!("pilotes.reolink.sans_voix"))?;
    Ok(orders::Speech {
        brain,
        channel: channel.number,
        door: channel_id(ctx, channel).to_string(),
        text,
    })
}

/// Someone rang, or is seen, at a door Moli can talk through: the visit
/// runs in the background (it takes seconds of speech and listening).
fn at_the_door(
    ctx: &DriverCtx,
    doors: &Arc<door::Doors>,
    channels: &BTreeMap<u64, Channel>,
    risen: &[(u64, &'static str)],
    media: &mut orders::Work,
) {
    for (number, api) in risen {
        let Some(channel) = channels.get(number).filter(|c| c.talks == Some(true)) else {
            continue;
        };
        let rang = *api == "visitor";
        let wanted = if rang {
            doors.answers()
        } else {
            *api == "people" && doors.by_name()
        };
        if wanted && let Some(brain) = ctx.voice_brain() {
            media.visit(brain, channel_id(ctx, channel).to_string(), *number, rang);
        }
    }
}

/// The events of every online channel, set on their devices; the ones that
/// just became active (none on a first reading).
async fn collect_events(
    session: &Session,
    channels: &BTreeMap<u64, Channel>,
) -> anyhow::Result<(Vec<Channel>, Vec<Json>)> {
    let online: Vec<_> = channels.values().filter(|c| c.online).cloned().collect();
    if online.is_empty() {
        return Ok((online, Vec::new()));
    }
    let body: Vec<Json> = online
        .iter()
        .map(|c| json!({"cmd":"GetEvents","action":0,"param":{"channel":c.number}}))
        .collect();
    let answers = session.call("GetEvents", &Json::Array(body)).await?;
    Ok((online, answers))
}
fn apply_events(
    ctx: &DriverCtx,
    online: &[Channel],
    answers: &[Json],
    last: &mut BTreeMap<(u64, &'static str), bool>,
) -> Vec<(u64, &'static str)> {
    let mut risen = Vec::new();
    for (channel, answer) in online.iter().zip(answers) {
        let id = channel_id(ctx, channel);
        let Ok(value) = value(answer) else {
            // This channel only: the others still count.
            ctx.set_availability(&id, false);
            continue;
        };
        ctx.set_availability(&id, true);
        for (api, support, active) in read_events(value) {
            if support && let Some((_, key, _)) = EVENTS.iter().find(|(a, _, _)| *a == api) {
                ctx.set_state(&id, key, Value::Bool(active));
                let was = last.insert((channel.number, api), active).unwrap_or(active);
                if active && !was {
                    risen.push((channel.number, api));
                }
            }
        }
    }
    risen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_read_from_both_levels() {
        // As the Home Hub answered for the doorbell (2026-10-03).
        let value = serde_json::json!({
            "ai": {"cry": {"alarm_state": 0, "support": 0}, "dog_cat": {"alarm_state": 0, "support": 1},
                   "people": {"alarm_state": 1, "support": 1}, "package": {"alarm_state": 0, "support": 1},
                   "vehicle": {"alarm_state": 0, "support": 1}},
            "channel": 1, "md": {"alarm_state": 1, "support": 1}, "visitor": {"alarm_state": 0, "support": 1}
        });
        let events = read_events(&value);
        assert!(events.contains(&("md", true, true)));
        assert!(events.contains(&("people", true, true)));
        assert!(events.contains(&("visitor", true, false)));
        assert_eq!(events.len(), 6);
    }

    #[test]
    fn per_command_errors_stay_per_command() {
        let ok = json!({"cmd": "GetEvents", "code": 0, "value": {"md": {}}});
        let failed = json!({"cmd": "GetEvents", "code": 1, "error": {"detail": "not support", "rspCode": -9}});
        assert!(value(&ok).is_ok());
        assert_eq!(value(&failed), Err("not support".to_owned()));
        assert!(
            format!(
                "{:?}",
                Token {
                    name: "secret".into(),
                    renew_at: Instant::now()
                }
            )
            .contains("redacted")
        );
    }
}
