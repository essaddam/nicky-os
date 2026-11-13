//! Philips Android TVs, through the JointSpace API (HTTPS 1926, digest
//! authentication with the pairing credentials): power, volume, mute,
//! current app. Turning on from standby also sends a Wake-on-LAN packet.
//! Their Android side ([`android`]) opens apps and says what plays.

mod android;
#[cfg(test)]
mod order_tests;
mod orders;

use std::time::Duration;

use anyhow::{Context as _, bail};
use md5::{Digest as _, Md5};
use moli_core::{Access, Device, DeviceId, Kind, PointSpec, Semantic, Unit, Value};
use moli_net::{Method, PIN_MISMATCH, PinnedHttps};
use moli_runtime::{BoxFuture, CommandRequest, Driver, DriverCtx, SendPermit};
use serde::Deserialize;
use serde_json::{Value as Json, json};
use tokio::sync::Mutex;

const USERNAME: &str = "username";
const PASSWORD: &str = "password";
const CERT: &str = "cert";
const PORT: u16 = 1926;
const POLL: Duration = Duration::from_secs(5);
/// Passive observation after a bounded wake request; never a new mandate.
const WAKING: Duration = Duration::from_secs(45);

/// Remote keys the JointSpace API accepts (a press each, never repeated).
pub const KEYS: [&str; 24] = [
    "CursorUp",
    "CursorDown",
    "CursorLeft",
    "CursorRight",
    "Confirm",
    "Back",
    "Home",
    "Options",
    "Info",
    "PlayPause",
    "Play",
    "Pause",
    "Stop",
    "Next",
    "Previous",
    "FastForward",
    "Rewind",
    "VolumeUp",
    "VolumeDown",
    "Mute",
    "ChannelStepUp",
    "ChannelStepDown",
    "Source",
    "WatchTV",
];

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub host: String,
    /// For Wake-on-LAN, `02:00:00:00:00:02`.
    #[serde(default)]
    pub mac: Option<String>,
    #[serde(default = "default_api")]
    pub api_version: u8,
    #[cfg(test)]
    #[serde(skip)]
    pub(crate) wake: Option<std::sync::Arc<order_tests::WakeHarness>>,
}

fn default_api() -> u8 {
    6
}

#[derive(Debug)]
pub struct Philips {
    config: Config,
}

impl Philips {
    #[must_use]
    pub fn new(config: Config) -> Self {
        Self { config }
    }
}

impl Driver for Philips {
    fn kind(&self) -> &'static str {
        "philips"
    }

    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(run(&self.config, ctx))
    }
}

fn hex_md5(input: &str) -> String {
    use std::fmt::Write as _;
    Md5::digest(input.as_bytes())
        .iter()
        .fold(String::with_capacity(32), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}

/// A digest challenge (`WWW-Authenticate: Digest …`).
#[derive(Clone, Debug, Default, PartialEq)]
struct Challenge {
    realm: String,
    nonce: String,
    opaque: Option<String>,
    qop: bool,
}

fn parse_challenge(header: &str) -> Option<Challenge> {
    let params = header.trim().strip_prefix("Digest")?.trim();
    let mut challenge = Challenge::default();
    // key="value" or key=value, comma separated (values may hold commas
    // only inside quotes).
    let mut rest = params;
    while !rest.is_empty() {
        let (key, after) = rest.split_once('=')?;
        let key = key.trim().trim_start_matches(',').trim();
        let (value, next) = if let Some(quoted) = after.strip_prefix('"') {
            let end = quoted.find('"')?;
            (&quoted[..end], &quoted[end + 1..])
        } else {
            after.split_once(',').unwrap_or((after, ""))
        };
        match key {
            "realm" => value.clone_into(&mut challenge.realm),
            "nonce" => value.clone_into(&mut challenge.nonce),
            "opaque" => challenge.opaque = Some(value.to_owned()),
            "qop" => challenge.qop = value.split(',').any(|q| q.trim() == "auth"),
            _ => {}
        }
        rest = next.trim_start_matches(',').trim();
    }
    (!challenge.nonce.is_empty()).then_some(challenge)
}

fn authorization(
    challenge: &Challenge,
    user: &str,
    password: &str,
    method: &str,
    uri: &str,
    nc: u32,
    cnonce: &str,
) -> String {
    let ha1 = hex_md5(&format!("{user}:{}:{password}", challenge.realm));
    let ha2 = hex_md5(&format!("{method}:{uri}"));
    let mut header = if challenge.qop {
        let response = hex_md5(&format!(
            "{ha1}:{}:{nc:08x}:{cnonce}:auth:{ha2}",
            challenge.nonce
        ));
        format!(
            r#"Digest username="{user}", realm="{}", nonce="{}", uri="{uri}", qop=auth, nc={nc:08x}, cnonce="{cnonce}", response="{response}", algorithm=MD5"#,
            challenge.realm, challenge.nonce
        )
    } else {
        let response = hex_md5(&format!("{ha1}:{}:{ha2}", challenge.nonce));
        format!(
            r#"Digest username="{user}", realm="{}", nonce="{}", uri="{uri}", response="{response}", algorithm=MD5"#,
            challenge.realm, challenge.nonce
        )
    };
    if let Some(opaque) = &challenge.opaque {
        let _ = std::fmt::Write::write_fmt(&mut header, format_args!(r#", opaque="{opaque}""#));
    }
    header
}

struct Tv {
    http: PinnedHttps,
    api: u8,
    username: String,
    password: String,
    /// Last challenge and request counter.
    auth: Mutex<(Option<Challenge>, u32)>,
    #[cfg(test)]
    synthetic: Option<std::sync::Arc<order_tests::Wire>>,
}

#[derive(Debug)]
enum WriteFault {
    NotSent,
    Uncertain,
    Refused(u16),
}
type WriteAnswer = (u16, moli_net::Body, Option<String>);
impl WriteFault {
    fn stage(stage: moli_net::OnceError) -> Self {
        match stage {
            moli_net::OnceError::BeforeSend => Self::NotSent,
            moli_net::OnceError::AfterSend => Self::Uncertain,
        }
    }
    fn message(self) -> String {
        match self {
            Self::NotSent => moli_i18n::tr!("pilotes.ordres.non_envoye"),
            Self::Uncertain => moli_i18n::tr!("pilotes.ordres.sans_reponse"),
            Self::Refused(status) => moli_i18n::tr!("pilotes.philips.tele_repond", status = status),
        }
    }
}

impl Tv {
    /// A request safe to repeat (reads, absolute settings).
    async fn request(
        &self,
        method: Method,
        path: &str,
        body: Option<&Json>,
    ) -> anyhow::Result<Json> {
        self.call(method, path, body, false).await
    }

    async fn press(&self, key: &str, permit: &SendPermit) -> Result<Json, WriteFault> {
        self.write("input/key", &json!({"key":key}), permit).await
    }

    async fn header(&self, method: &Method, uri: &str) -> Option<String> {
        let mut auth = self.auth.lock().await;
        let challenge = auth.0.clone()?;
        auth.1 += 1;
        let cnonce = format!(
            "{:016x}",
            moli_core::now_ms() ^ u64::from(auth.1).rotate_left(32)
        );
        Some(authorization(
            &challenge,
            &self.username,
            &self.password,
            method.as_str(),
            uri,
            auth.1,
            &cnonce,
        ))
    }

    async fn write(
        &self,
        path: &str,
        body: &Json,
        permit: &SendPermit,
    ) -> Result<Json, WriteFault> {
        self.write_if(path, body, permit, &|| true).await
    }

    async fn write_if(
        &self,
        path: &str,
        body: &Json,
        permit: &SendPermit,
        live: &(dyn Fn() -> bool + Send + Sync),
    ) -> Result<Json, WriteFault> {
        let exchange = async {
            if !permit.wanted() {
                return Err(WriteFault::NotSent);
            }
            let uri = format!("/{}/{path}", self.api);
            for attempt in 0..2 {
                if !permit.wanted() {
                    return Err(WriteFault::NotSent);
                }
                let header = self.header(&Method::POST, &uri).await;
                let mut builder = self.http.request(Method::POST, &uri);
                if let Some(header) = &header {
                    builder = builder.header("authorization", header);
                }
                let request =
                    moli_net::json_body(builder, body).map_err(|_| WriteFault::NotSent)?;
                let synthetic: Option<Result<WriteAnswer, WriteFault>> = None;
                #[cfg(test)]
                let synthetic = if let Some(wire) = &self.synthetic {
                    Some(wire.write(&uri, body, header, permit, live).await)
                } else {
                    synthetic
                };
                let (status, bytes, challenge) = match synthetic {
                    Some(result) => result?,
                    None => self
                        .http
                        .send_once_guarded_with_challenge(request, permit.deadline(), || {
                            live() && permit.begin_send()
                        })
                        .await
                        .map(|(status, bytes, challenge)| (status.as_u16(), bytes, challenge))
                        .map_err(WriteFault::stage)?,
                };
                // Only an explicit authentication rejection permits renewal.
                // An ambiguous transport failure never reaches another attempt.
                if status == 401 && attempt == 0 && permit.wanted() {
                    let challenge = challenge
                        .as_deref()
                        .and_then(parse_challenge)
                        .ok_or(WriteFault::Refused(401))?;
                    *self.auth.lock().await = (Some(challenge), 0);
                    continue;
                }
                if !(200..300).contains(&status) {
                    return Err(WriteFault::Refused(status));
                }
                if bytes.is_empty() {
                    return Ok(Json::Null);
                }
                return serde_json::from_slice(&bytes).map_err(|_| WriteFault::Uncertain);
            }
            Err(WriteFault::Refused(401))
        };
        tokio::time::timeout_at(permit.deadline().into(), exchange)
            .await
            .unwrap_or_else(|_| {
                Err(if permit.emitted() {
                    WriteFault::Uncertain
                } else {
                    WriteFault::NotSent
                })
            })
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        body: Option<&Json>,
        once: bool,
    ) -> anyhow::Result<Json> {
        let uri = format!("/{}/{path}", self.api);
        for attempt in 0..2 {
            let mut builder = self.http.request(method.clone(), &uri);
            if let Some(header) = self.header(&method, &uri).await {
                builder = builder.header("authorization", header);
            }
            let request = match body {
                Some(body) => moli_net::json_body(builder, body)?,
                None => moli_net::empty(builder)?,
            };
            let synthetic: Option<(u16, moli_net::Body, Option<String>)> = None;
            #[cfg(test)]
            let synthetic = if let Some(wire) = &self.synthetic {
                Some(
                    wire.send(
                        method.clone(),
                        &uri,
                        body,
                        request
                            .headers()
                            .get("authorization")
                            .and_then(|v| v.to_str().ok())
                            .map(str::to_owned),
                    )
                    .await?,
                )
            } else {
                synthetic
            };
            let (status, bytes, challenge) = if let Some(answer) = synthetic {
                answer
            } else if once {
                self.http
                    .send_once_with_challenge(request)
                    .await
                    .map(|(status, bytes, challenge)| (status.as_u16(), bytes, challenge))?
            } else {
                self.http
                    .send_with_challenge(request)
                    .await
                    .map(|(status, bytes, challenge)| (status.as_u16(), bytes, challenge))?
            };
            if status == 401 && attempt == 0 {
                let challenge = challenge
                    .as_deref()
                    .and_then(parse_challenge)
                    .context("TV refused without a digest challenge")?;
                *self.auth.lock().await = (Some(challenge), 0);
                continue;
            }
            if !(200..300).contains(&status) {
                bail!(moli_i18n::tr!(
                    "pilotes.philips.tele_repond",
                    status = status
                ));
            }
            if bytes.is_empty() {
                return Ok(Json::Null);
            }
            return serde_json::from_slice(&bytes).context("TV answer");
        }
        bail!(moli_i18n::tr!("pilotes.philips.identifiants_refuses"))
    }
}

fn spec(key: &str, label: &str, kind: Kind, write: bool, semantic: Semantic) -> PointSpec {
    PointSpec {
        key: key.into(),
        label: label.into(),
        kind,
        access: Access { read: true, write },
        unit: None,
        semantic,
    }
}

#[allow(clippy::too_many_lines)] // one entry per point
fn device(ctx: &DriverCtx, id: &DeviceId, name: &str, max_volume: f64) -> Device {
    Device {
        id: id.clone(),
        instance: ctx.instance().clone(),
        native_name: name.into(),
        manufacturer: Some("Philips".into()),
        model: Some("Android TV".into()),
        description: None,
        native_room: None,
        members: Vec::new(),
        points: vec![
            spec(
                "power",
                &moli_i18n::tr!("pilotes.philips.allumee"),
                Kind::Binary,
                true,
                Semantic::OnOff,
            ),
            spec(
                "volume",
                &moli_i18n::tr!("pilotes.philips.volume"),
                Kind::Numeric {
                    min: Some(0.0),
                    max: Some(max_volume),
                    step: Some(1.0),
                },
                true,
                Semantic::infer("volume", None),
            ),
            spec(
                "mute",
                &moli_i18n::tr!("pilotes.philips.sourdine"),
                Kind::Binary,
                true,
                Semantic::infer("mute", None),
            ),
            // Written: opens that app (Android package) or link.
            spec(
                "app",
                &moli_i18n::tr!("pilotes.philips.application"),
                Kind::Text,
                true,
                Semantic::Other,
            ),
            spec(
                "ambilight",
                &moli_i18n::tr!("pilotes.philips.ambilight"),
                Kind::Binary,
                true,
                Semantic::OnOff,
            ),
            // Written: the text of the field open on the TV (a search).
            PointSpec {
                key: "text".into(),
                label: moli_i18n::tr!("pilotes.philips.texte").into(),
                kind: Kind::Text,
                access: Access {
                    read: false,
                    write: true,
                },
                unit: None,
                semantic: Semantic::Other,
            },
            PointSpec {
                key: "key".into(),
                label: moli_i18n::tr!("pilotes.philips.touche").into(),
                kind: Kind::Enum {
                    values: KEYS.iter().map(|k| (*k).into()).collect(),
                },
                // A press, not a state: nothing to read back.
                access: Access {
                    read: false,
                    write: true,
                },
                unit: None,
                semantic: Semantic::Other,
            },
            spec(
                "media_app",
                &moli_i18n::tr!("pilotes.philips.appli_en_lecture"),
                Kind::Text,
                false,
                Semantic::Other,
            ),
            spec(
                "media_state",
                &moli_i18n::tr!("pilotes.philips.lecture"),
                enumeration(&["playing", "paused", "buffering", "idle"]),
                false,
                Semantic::Other,
            ),
            spec(
                "media_title",
                &moli_i18n::tr!("pilotes.philips.titre"),
                Kind::Text,
                false,
                Semantic::Other,
            ),
            spec(
                "media_subtitle",
                &moli_i18n::tr!("pilotes.philips.serie_artiste"),
                Kind::Text,
                false,
                Semantic::Other,
            ),
            spec(
                "media_image",
                &moli_i18n::tr!("pilotes.philips.image"),
                Kind::Text,
                false,
                Semantic::Other,
            ),
            seconds("media_duration", &moli_i18n::tr!("pilotes.philips.duree")),
            seconds(
                "media_position",
                &moli_i18n::tr!("pilotes.philips.position"),
            ),
            PointSpec {
                key: "media_control".into(),
                label: moli_i18n::tr!("pilotes.philips.lecture_commande").into(),
                kind: enumeration(&["play", "pause", "stop"]),
                access: Access {
                    read: false,
                    write: true,
                },
                unit: None,
                semantic: Semantic::Other,
            },
        ],
    }
}

fn enumeration(values: &[&str]) -> Kind {
    Kind::Enum {
        values: values.iter().map(|v| (*v).into()).collect(),
    }
}

fn seconds(key: &str, label: &str) -> PointSpec {
    PointSpec {
        unit: Some(Unit::Second),
        ..spec(
            key,
            label,
            Kind::Numeric {
                min: Some(0.0),
                max: None,
                step: None,
            },
            false,
            Semantic::Other,
        )
    }
}

/// One wake request, invalidated immediately when a later Off is received.
struct WakePermit {
    permit: SendPermit,
    generation: std::sync::Arc<std::sync::atomic::AtomicU64>,
    expected: u64,
}
impl WakePermit {
    fn wanted(&self) -> bool {
        self.generation.load(std::sync::atomic::Ordering::Acquire) == self.expected
            && self.permit.wanted()
    }
    fn begin_send(&self) -> bool {
        self.wanted() && self.permit.begin_send()
    }
}
async fn bounded_wake(config: &Config, tv: &Tv, guard: &WakePermit) -> Result<(), String> {
    let action = async {
        let mac = config
            .mac
            .as_deref()
            .ok_or_else(|| moli_i18n::tr!("pilotes.philips.sans_mac"))?;
        wake(
            mac,
            &config.host,
            guard,
            #[cfg(test)]
            config.wake.as_deref(),
        )
        .await
        .map_err(|e| moli_i18n::tr!("pilotes.philips.reveil", error = format!("{e:#}")))?;
        loop {
            if !guard.wanted() {
                return Err(WriteFault::NotSent.message());
            }
            if let Ok(state) = tv.request(Method::GET, "powerstate", None).await {
                if state["powerstate"].as_str() == Some("On") {
                    return Ok(());
                }
                return tv
                    .write_if(
                        "powerstate",
                        &json!({"powerstate":"On"}),
                        &guard.permit,
                        &|| guard.wanted(),
                    )
                    .await
                    .map(|_| ())
                    .map_err(WriteFault::message);
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    };
    let answer = tokio::time::timeout_at(guard.permit.deadline().into(), action)
        .await
        .unwrap_or_else(|_| Err(WriteFault::Uncertain.message()));
    answer.map_err(|error| {
        if guard.permit.emitted() {
            moli_i18n::tr!("pilotes.philips.reveil_non_confirme")
        } else {
            error
        }
    })
}

/// Wake-on-LAN: six 0xFF then the MAC sixteen times, broadcast on the
/// whole network and on the TV's own (/24): a host with several interfaces
/// (Docker bridges) may not route the first one to the TV.
async fn wake(
    mac: &str,
    host: &str,
    guard: &WakePermit,
    #[cfg(test)] test: Option<&order_tests::WakeHarness>,
) -> anyhow::Result<()> {
    let bytes: Vec<u8> = mac
        .split([':', '-'])
        .map(|b| u8::from_str_radix(b, 16))
        .collect::<Result<_, _>>()
        .context("MAC address")?;
    if bytes.len() != 6 {
        bail!("MAC address must have 6 bytes");
    }
    let mut packet = vec![0xFF; 6];
    for _ in 0..16 {
        packet.extend_from_slice(&bytes);
    }
    let (socket, targets) = wake_endpoint(
        host,
        #[cfg(test)]
        test,
    )
    .await?;
    // A few times, on the two usual ports: a sleeping Wi-Fi card can miss
    // one packet.
    for round in 0..3 {
        if round > 0 {
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        for target in &targets {
            std::future::poll_fn(|cx| {
                if !guard.wanted() {
                    return std::task::Poll::Ready(Err(std::io::Error::from(
                        std::io::ErrorKind::PermissionDenied,
                    )));
                }
                #[cfg(test)]
                if let Some(test) = test
                    && test.poll_ready(cx).is_pending()
                {
                    return std::task::Poll::Pending;
                }
                match socket.poll_send_ready(cx) {
                    std::task::Poll::Ready(Ok(())) => {
                        if !guard.begin_send() {
                            return std::task::Poll::Ready(Err(std::io::Error::from(
                                std::io::ErrorKind::PermissionDenied,
                            )));
                        }
                        socket.poll_send_to(cx, &packet, *target)
                    }
                    std::task::Poll::Ready(Err(error)) => std::task::Poll::Ready(Err(error)),
                    std::task::Poll::Pending => std::task::Poll::Pending,
                }
            })
            .await?;
            #[cfg(test)]
            if let Some(test) = test {
                test.sent.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        }
    }
    Ok(())
}

fn wake_targets(host: &str) -> Vec<std::net::SocketAddr> {
    let mut targets = vec![std::net::Ipv4Addr::BROADCAST];
    if let Ok(std::net::IpAddr::V4(ip)) = host.parse::<std::net::IpAddr>() {
        let [a, b, c, _] = ip.octets();
        targets.push(std::net::Ipv4Addr::new(a, b, c, 255));
    }
    targets
        .into_iter()
        .flat_map(|ip| {
            [
                std::net::SocketAddr::from((ip, 9)),
                std::net::SocketAddr::from((ip, 7)),
            ]
        })
        .collect()
}

async fn wake_endpoint(
    host: &str,
    #[cfg(test)] test: Option<&order_tests::WakeHarness>,
) -> anyhow::Result<(tokio::net::UdpSocket, Vec<std::net::SocketAddr>)> {
    #[cfg(test)]
    {
        test.context("synthetic WoL route required in tests")?
            .endpoint(host)
            .await
    }
    #[cfg(not(test))]
    {
        let socket = tokio::net::UdpSocket::bind("0.0.0.0:0").await?;
        socket.set_broadcast(true)?;
        Ok((socket, wake_targets(host)))
    }
}

/// Until `at`; forever without one (a `select!` branch that never fires).
async fn until(at: Option<tokio::time::Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

async fn apply_joint(tv: &Tv, key: &str, value: &Value, permit: &SendPermit) -> Result<(), String> {
    let action = async {
        if !permit.wanted() {
            return Err(WriteFault::NotSent.message());
        }
        match (key, value) {
            ("power", Value::Bool(true)) => {
                tv.write("powerstate", &json!({"powerstate":"On"}), permit)
                    .await
                    .map_err(WriteFault::message)?;
            }
            ("power", Value::Bool(false)) => {
                let state = tv
                    .request(Method::GET, "powerstate", None)
                    .await
                    .map_err(|e| format!("{e:#}"))?;
                if state["powerstate"].as_str() == Some("On") {
                    match tv
                        .write("powerstate", &json!({"powerstate":"Standby"}), permit)
                        .await
                    {
                        Err(WriteFault::Refused(404 | 405 | 501)) => {
                            tv.press("Standby", permit)
                                .await
                                .map_err(WriteFault::message)?;
                        }
                        answer => {
                            answer.map_err(WriteFault::message)?;
                        }
                    }
                }
            }
            ("volume", value) => {
                #[allow(clippy::cast_possible_truncation)]
                let level = value
                    .as_f64()
                    .ok_or_else(|| moli_i18n::tr!("pilotes.ordres.non_envoye"))?
                    .round() as i64;
                tv.write(
                    "audio/volume",
                    &json!({"muted":false,"current":level}),
                    permit,
                )
                .await
                .map_err(WriteFault::message)?;
            }
            ("mute", Value::Bool(muted)) => {
                let current = tv
                    .request(Method::GET, "audio/volume", None)
                    .await
                    .map_err(|e| format!("{e:#}"))?["current"]
                    .as_i64()
                    .unwrap_or(0);
                tv.write(
                    "audio/volume",
                    &json!({"muted":muted,"current":current}),
                    permit,
                )
                .await
                .map_err(WriteFault::message)?;
            }
            ("key", Value::Text(key)) if KEYS.contains(&&**key) => {
                tv.press(key, permit).await.map_err(WriteFault::message)?;
            }
            ("ambilight", Value::Bool(on)) => {
                tv.write(
                    "ambilight/power",
                    &json!({"power":if *on {"On"}else{"Off"}}),
                    permit,
                )
                .await
                .map_err(WriteFault::message)?;
            }
            (key, _) => {
                return Err(moli_i18n::tr!(
                    "pilotes.philips.ne_se_regle_pas",
                    point = key
                ));
            }
        }
        Ok(())
    };
    tokio::time::timeout_at(permit.deadline().into(), action)
        .await
        .unwrap_or_else(|_| {
            Err(if permit.emitted() {
                WriteFault::Uncertain
            } else {
                WriteFault::NotSent
            }
            .message())
        })
}

async fn poll(tv: &Tv) -> anyhow::Result<(Vec<(&'static str, Value)>, f64)> {
    let power = tv.request(Method::GET, "powerstate", None).await?;
    let on = power["powerstate"].as_str() == Some("On");
    let mut values = vec![("power", Value::Bool(on))];
    let mut max = 60.0;
    if on {
        let volume = tv.request(Method::GET, "audio/volume", None).await?;
        max = volume["max"].as_f64().unwrap_or(max);
        if let Some(v) = volume["current"].as_i64() {
            values.push(("volume", Value::Int(v)));
        }
        values.push((
            "mute",
            Value::Bool(volume["muted"].as_bool().unwrap_or(false)),
        ));
        if let Ok(ambilight) = tv.request(Method::GET, "ambilight/power", None).await
            && let Some(power) = ambilight["power"].as_str()
        {
            values.push(("ambilight", Value::Bool(power == "On")));
        }
        let current = tv.request(Method::GET, "activities/current", None).await?;
        let app = current["component"]["packageName"]
            .as_str()
            .filter(|p| *p != "NA");
        values.push(("app", app.map_or(Value::Null, |a| Value::Text(a.into()))));
    }
    Ok((values, max))
}

async fn first_pin(config: &Config, ctx: &DriverCtx) -> anyhow::Result<String> {
    if !ctx.can_store_secrets() {
        bail!("cannot pin the TV's certificate: the secret store is unavailable");
    }
    let probe = PinnedHttps::new(&config.host, PORT, None)?;
    probe.handshake().await.context("first contact")?;
    let seen = probe.seen_fingerprint().context("no certificate seen")?;
    ctx.store_secret(CERT, &seen).await?;
    Ok(seen)
}

async fn run(config: &Config, ctx: &mut DriverCtx) -> anyhow::Result<()> {
    let (Some(username), Some(password)) = (ctx.secret(USERNAME), ctx.secret(PASSWORD)) else {
        ctx.wait_for(moli_i18n::tr!(
            "pilotes.philips.identifiants_manquants",
            instance = ctx.instance(),
            username = USERNAME,
            password = PASSWORD
        ));
        ctx.cancelled().await;
        return Ok(());
    };
    let pin = match ctx.secret(CERT) {
        Some(pin) => pin,
        None => first_pin(config, ctx).await?,
    };
    let tv = Tv {
        http: PinnedHttps::new(&config.host, PORT, Some(pin))?,
        api: config.api_version,
        username,
        password,
        auth: Mutex::new((None, 0)),
        #[cfg(test)]
        synthetic: None,
    };
    let id = ctx.device_id(&config.host);
    let system = tv.request(Method::GET, "system", None).await.ok();
    let name = system
        .as_ref()
        .and_then(|s| s["name"].as_str())
        .map_or_else(|| moli_i18n::tr!("pilotes.philips.tele"), str::to_owned);
    orders::run(config, ctx, tv, &id, &name).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_matches_rfc_2617_example() {
        // RFC 2617 §3.5.
        let challenge = parse_challenge(
            r#"Digest realm="testrealm@host.com", qop="auth,auth-int", nonce="dcd98b7102dd2f0e8b11d0f600bfb0c093", opaque="5ccc069c403ebaf9f0171e9517f40e41""#,
        )
        .unwrap();
        assert!(challenge.qop);
        let header = authorization(
            &challenge,
            "Mufasa",
            "Circle Of Life",
            "GET",
            "/dir/index.html",
            1,
            "0a4f113b",
        );
        assert!(
            header.contains(r#"response="6629fae49393a05397450978507c4ef1""#),
            "{header}"
        );
        assert!(header.contains(r#"opaque="5ccc069c403ebaf9f0171e9517f40e41""#));
    }
}
