//! Small masked MQTT/WS client for the real authenticated production socket.
use anyhow::{Context as _, Result, ensure};
use bytes::BytesMut;
use moli_courtier::mqttbytes::{Error as DecodeError, QoS, v4::*};
use serde_json::Value;
use std::{
    collections::{BTreeMap, VecDeque},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
pub struct Observer {
    scope: Vec<String>,
    expected_points: BTreeMap<String, Vec<String>>,
    stream: TcpStream,
    buffer: BytesMut,
    pending: VecDeque<Packet>,
    pub session: String,
    pub epoch: String,
    pub req: String,
    pub generation: BTreeMap<String, String>,
    catalogue: BTreeMap<String, u64>,
    pub values: BTreeMap<String, Value>,
    pub seen: Vec<Value>,
    unassociated: Vec<Value>,
    parts: BTreeMap<String, Vec<Vec<u8>>>,
    pub descriptions: BTreeMap<String, Value>,
    snapshot_rank: Option<u64>,
}
impl Observer {
    pub async fn open(port: u16, cookie: &str, modules: &[&str]) -> Result<Self> {
        Self::open_with_points(port, cookie, modules, BTreeMap::new()).await
    }
    pub async fn open_with_points(
        port: u16,
        cookie: &str,
        modules: &[&str],
        expected_points: BTreeMap<String, Vec<String>>,
    ) -> Result<Self> {
        ensure!(
            !modules.is_empty() && modules.len() <= 32,
            "fixture observer scope bound"
        );
        let stream = upgraded_stream(port, cookie).await?;
        let mut this = Self {
            scope: modules.iter().map(|id| (*id).to_owned()).collect(),
            expected_points,
            stream,
            buffer: BytesMut::new(),
            pending: VecDeque::new(),
            session: String::new(),
            epoch: String::new(),
            req: String::new(),
            generation: BTreeMap::new(),
            catalogue: BTreeMap::new(),
            values: BTreeMap::new(),
            seen: Vec::new(),
            unassociated: Vec::new(),
            parts: BTreeMap::new(),
            descriptions: BTreeMap::new(),
            snapshot_rank: None,
        };
        this.send(Packet::Connect(Connect::new("synthetic_ws_contract")))
            .await?;
        ensure!(
            matches!(
                this.network().await?,
                Packet::ConnAck(ConnAck {
                    code: ConnectReturnCode::Success,
                    ..
                })
            ),
            "MQTT connack required"
        );
        let Packet::Publish(session) = this.network().await? else {
            return Err(anyhow::anyhow!("server session packet required"));
        };
        ensure!(
            session.topic == "moli/v1/session" && !session.retain,
            "server session identity"
        );
        let identity: Value = serde_json::from_slice(&session.payload)?;
        this.session = identity["session"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("session missing"))?
            .into();
        this.epoch = identity["epoch"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("epoch missing"))?
            .into();
        this.req = identity["req"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("req missing"))?
            .into();
        let mut subscriptions = modules
            .iter()
            .flat_map(|id| [format!("moli/v1/meta/{id}"), format!("moli/v1/val/{id}")])
            .collect::<Vec<_>>();
        subscriptions.push(format!("moli/v1/res/{}", this.session));
        for (index, topic) in subscriptions.into_iter().enumerate() {
            let mut subscribe = Subscribe::new(topic, QoS::AtMostOnce);
            subscribe.pkid = u16::try_from(index + 1)?;
            this.send(Packet::Subscribe(subscribe)).await?;
            loop {
                match this.network().await? {
                    Packet::SubAck(ack) => {
                        ensure!(
                            ack.return_codes.iter().all(|code| matches!(
                                code,
                                SubscribeReasonCode::Success(QoS::AtMostOnce)
                            )),
                            "subscription refused"
                        );
                        break;
                    }
                    packet @ Packet::Publish(_) => {
                        ensure!(this.pending.len() < 64, "bootstrap queue bound");
                        this.pending.push_back(packet);
                    }
                    _ => return Err(anyhow::anyhow!("unexpected bootstrap packet")),
                }
            }
        }
        this.load_initial_state().await?;
        ensure!(
            this.generation.len() == modules.len() && this.values.len() <= 512,
            "fixture snapshot incomplete/bound"
        );
        Ok(this)
    }
    async fn load_initial_state(&mut self) -> Result<()> {
        self.publish_json(
            serde_json::json!({"v":1,"kind":"snapshot","epoch":self.epoch,"id":"readiness"}),
        )
        .await?;
        // A newly started host may not have reported yet. Its first valid
        // snapshot can therefore be empty. Wait for the initial live values,
        // then demand a separate complete snapshot with the strict rank fence.
        let ready = tokio::time::timeout(
            Duration::from_secs(6),
            self.collect_result("readiness", true),
        )
        .await??;
        ensure!(ready["status"] == "snapshot", "readiness request refused");
        self.publish_json(
            serde_json::json!({"v":1,"kind":"snapshot","epoch":self.epoch,"id":"bootstrap"}),
        )
        .await?;
        let initial = self.result("bootstrap").await?;
        ensure!(
            initial["status"] == "snapshot",
            "bootstrap snapshot refused"
        );
        Ok(())
    }
    pub async fn send(&mut self, packet: Packet) -> Result<()> {
        let bytes = moli_courtier::tcp_encode(&packet)?;
        let frame = masked(&bytes, 2)?;
        tokio::time::timeout(Duration::from_secs(2), self.stream.write_all(&frame)).await??;
        Ok(())
    }
    async fn network(&mut self) -> Result<Packet> {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                match Packet::read(&mut self.buffer, 4096) {
                    Ok(packet) => return Ok(packet),
                    Err(DecodeError::InsufficientBytes(_)) => {}
                    Err(_) => return Err(anyhow::anyhow!("invalid MQTT frame")),
                }
                let mut header = [0u8; 2];
                self.stream.read_exact(&mut header).await?;
                let opcode = header[0] & 15;
                ensure!(
                    header[0] & 0x80 != 0 && header[1] & 0x80 == 0,
                    "unexpected server websocket framing"
                );
                let mut size = u64::from(header[1] & 127);
                if size == 126 {
                    size = u64::from(self.stream.read_u16().await?);
                } else if size == 127 {
                    size = self.stream.read_u64().await?;
                }
                ensure!(size <= 4096, "websocket frame bound");
                let mut body = vec![0; usize::try_from(size)?];
                self.stream.read_exact(&mut body).await?;
                if opcode == 8 {
                    return Err(anyhow::anyhow!("websocket closed"));
                }
                ensure!(opcode == 2, "binary MQTT required");
                ensure!(
                    self.buffer.len() + body.len() <= 8192,
                    "MQTT assembly bound"
                );
                self.buffer.extend_from_slice(&body);
            }
        })
        .await?
    }
    async fn next(&mut self) -> Result<Packet> {
        if let Some(packet) = self.pending.pop_front() {
            Ok(packet)
        } else {
            self.network().await
        }
    }
    pub async fn publish_json(&mut self, value: Value) -> Result<()> {
        self.send(Packet::Publish(Publish::new(
            self.req.clone(),
            QoS::AtMostOnce,
            serde_json::to_vec(&value)?,
        )))
        .await
    }
    pub async fn request_only(&mut self, id: &str, point: &str, value: Value) -> Result<()> {
        let module = point
            .split(':')
            .next()
            .ok_or_else(|| anyhow::anyhow!("point owner"))?;
        let generation = self
            .generation
            .get(module)
            .ok_or_else(|| anyhow::anyhow!("module generation"))?
            .clone();
        self.publish_json(serde_json::json!({"v":1,"kind":"request","epoch":self.epoch,"id":id,"point":point,"value":value,"generation":generation,"catalogue":self.catalogue.get(module).context("point catalogue missing")?})).await
    }
    pub async fn command(&mut self, id: &str, point: &str, value: Value) -> Result<Value> {
        self.request_only(id, point, value).await?;
        self.result(id).await
    }
    pub async fn wait_closed(&mut self) -> bool {
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if self.network().await.is_err() {
                    return;
                }
            }
        })
        .await
        .is_ok()
    }
    pub async fn result(&mut self, id: &str) -> Result<Value> {
        let outcome =
            tokio::time::timeout(Duration::from_secs(6), self.collect_result(id, false)).await;
        let diagnostic = || {
            format!(
                "MQTT result {id}: scope={:?}, descriptions={:?}, values={}, missing={:?}, snapshot_rank={:?}",
                self.scope,
                self.descriptions.keys().collect::<Vec<_>>(),
                self.values.len(),
                self.readable_points().map(|points| points
                    .into_iter()
                    .filter(|p| !self.values.contains_key(p))
                    .collect::<Vec<_>>()),
                self.snapshot_rank
            )
        };
        outcome.with_context(diagnostic)?.with_context(diagnostic)
    }
    async fn collect_result(&mut self, id: &str, readiness: bool) -> Result<Value> {
        let mut snapshot = None;
        loop {
            let Packet::Publish(packet) = self.next().await? else {
                continue;
            };
            ensure!(!packet.retain && !packet.dup, "replayed server packet");
            let value: Value = serde_json::from_slice(&packet.payload)?;
            if packet.topic == format!("moli/v1/res/{}", self.session) {
                ensure!(value["epoch"] == self.epoch, "stale result epoch");
                if value["request_id"] == id {
                    if value["status"] == "snapshot" {
                        self.snapshot_rank = value["rank"].as_u64();
                        snapshot = Some(value);
                    } else {
                        return Ok(value);
                    }
                }
            } else if let Some(module) = packet.topic.strip_prefix("moli/v1/meta/") {
                ensure!(
                    value["v"] == 1
                        && value["kind"] == "describe"
                        && value["catalogue"].as_u64().is_some_and(|v| v > 0),
                    "description envelope"
                );
                let generation = value["generation"]
                    .as_str()
                    .ok_or_else(|| anyhow::anyhow!("generation"))?
                    .to_owned();
                let index = value["index"]
                    .as_u64()
                    .ok_or_else(|| anyhow::anyhow!("index"))?;
                if self.generation.get(module) != Some(&generation) {
                    ensure!(index == 0, "catalogue prefix");
                    self.parts.insert(module.into(), Vec::new());
                    self.generation.insert(module.into(), generation);
                }
                let parts = self.parts.entry(module.into()).or_default();
                if index == 0 {
                    self.catalogue
                        .insert(module.into(), value["catalogue"].as_u64().unwrap());
                    parts.clear();
                }
                ensure!(
                    index == u64::try_from(parts.len())? && parts.len() < 32,
                    "catalogue order/bound"
                );
                let moli_modules::wire::Frame::Describe { bytes, .. } =
                    moli_modules::wire::Frame::decode(&packet.payload)?
                else {
                    anyhow::bail!("description expected")
                };
                ensure!(bytes.len() <= 2048, "chunk bound");
                parts.push(bytes);
                if value["total"].as_u64() == Some(u64::try_from(parts.len())?) {
                    let bytes = parts.concat();
                    ensure!(bytes.len() <= 65536, "catalogue bound");
                    self.descriptions
                        .insert(module.into(), serde_json::from_slice(&bytes)?);
                }
            } else if packet.topic.starts_with("moli/v1/val/") {
                self.associate(value)?;
            }
            if !self.unassociated.is_empty() {
                let waiting = std::mem::take(&mut self.unassociated);
                for value in waiting {
                    self.associate(value)?;
                }
            }
            if snapshot.as_ref().is_some_and(|value| {
                if readiness {
                    self.readable_points().is_some_and(|points| {
                        !points.is_empty()
                            && points.iter().all(|point| self.values.contains_key(point))
                    })
                } else {
                    self.snapshot_complete(value)
                }
            }) {
                return Ok(snapshot.take().unwrap());
            }
        }
    }
    fn associate(&mut self, value: Value) -> Result<()> {
        let point = value["point"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("point"))?
            .to_owned();
        let module = value["stamp"]["module"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("stamp module"))?;
        if !self.descriptions.contains_key(module) {
            ensure!(
                self.unassociated.len() < 512,
                "unassociated fixture value bound"
            );
            self.unassociated.push(value);
            return Ok(());
        }
        ensure!(
            self.generation.get(module).map(String::as_str)
                == value["stamp"]["generation"].as_str()
                && self.catalogue.get(module).copied() == value["stamp"]["catalogue"].as_u64(),
            "value catalogue/generation"
        );
        ensure!(
            (self.values.len() < 512 || self.values.contains_key(&point)) && self.seen.len() < 2048,
            "point/witness bound"
        );
        self.seen.push(value.clone());
        self.values.insert(point, value);
        Ok(())
    }
    fn snapshot_complete(&self, snapshot: &Value) -> bool {
        let Some(points) = self.readable_points() else {
            return false;
        };
        let Some(last) = snapshot["rank"].as_u64() else {
            return false;
        };
        let Some(first) = last.checked_sub(points.len().saturating_sub(1) as u64) else {
            return false;
        };
        !points.is_empty()
            && points.iter().all(|point| {
                self.seen.iter().any(|row| {
                    row["point"] == *point
                        && row["rank"]
                            .as_u64()
                            .is_some_and(|rank| rank >= first && rank <= last)
                })
            })
    }
    fn readable_points(&self) -> Option<Vec<String>> {
        if self.descriptions.len() != self.scope.len() {
            return None;
        }
        let mut points = Vec::new();
        for (module, description) in &self.descriptions {
            let start = points.len();
            let devices = description["devices"].as_array()?;
            for device in devices {
                let specs = device["points"].as_array()?;
                for spec in specs {
                    if spec["access"]["read"] == true
                        && !serde_json::from_value::<moli_core::Kind>(spec["kind"].clone())
                            .expect("invalid fixture point kind")
                            .is_occurrence()
                    {
                        points.push(format!(
                            "{}/{}",
                            device["id"].as_str().unwrap_or_default(),
                            spec["key"].as_str().unwrap_or_default()
                        ));
                    }
                }
            }
            if let Some(expected) = self.expected_points.get(module) {
                if matches!(module.as_str(), "fixture_one" | "fixture_two") {
                    let mut actual = points[start..].to_vec();
                    actual.sort();
                    let mut complete = expected.clone();
                    complete.sort();
                    assert_eq!(
                        actual, complete,
                        "fixture readable inventory differs from the public registry"
                    );
                }
                assert!(
                    expected.iter().all(|point| points[start..].contains(point)),
                    "fixture inventory lost a declared expected point"
                );
                points.truncate(start);
                points.extend(expected.clone());
            }
        }
        Some(points)
    }
    pub async fn snapshot(&mut self, id: &str) -> Result<Value> {
        self.publish_json(serde_json::json!({"v":1,"kind":"snapshot","epoch":self.epoch,"id":id}))
            .await?;
        let snapshot = self.result(id).await?;
        ensure!(snapshot["status"] == "snapshot", "snapshot request refused");
        Ok(snapshot)
    }
    pub async fn close(mut self) -> Result<()> {
        self.send(Packet::Disconnect).await?;
        let _ = self.stream.shutdown().await;
        Ok(())
    }
}
fn masked(bytes: &[u8], opcode: u8) -> Result<Vec<u8>> {
    ensure!(bytes.len() <= 4096, "client frame bound");
    let mut frame = vec![0x80 | opcode];
    if bytes.len() < 126 {
        frame.push(0x80 | u8::try_from(bytes.len())?);
    } else {
        frame.push(0xfe);
        frame.extend_from_slice(&u16::try_from(bytes.len())?.to_be_bytes());
    }
    let mask = [1u8, 2, 3, 4];
    frame.extend_from_slice(&mask);
    frame.extend(
        bytes
            .iter()
            .enumerate()
            .map(|(index, byte)| *byte ^ mask[index % 4]),
    );
    Ok(frame)
}

async fn upgraded_stream(port: u16, cookie: &str) -> Result<TcpStream> {
    let mut stream = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port)).await?;
    stream.write_all(format!("GET /api/modules-fixture/mqtt HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nCookie: {cookie}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Protocol: mqtt\r\n\r\n").as_bytes()).await?;
    let mut head = Vec::new();
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let mut byte = [0u8];
            stream.read_exact(&mut byte).await?;
            head.push(byte[0]);
            ensure!(head.len() <= 8192, "upgrade bound");
            if head.ends_with(b"\r\n\r\n") {
                return Ok::<_, anyhow::Error>(());
            }
        }
    })
    .await??;
    ensure!(
        head.starts_with(b"HTTP/1.1 101"),
        "authenticated websocket upgrade required"
    );
    Ok(stream)
}

impl std::fmt::Debug for Observer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Observer").finish_non_exhaustive()
    }
}
