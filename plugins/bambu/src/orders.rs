//! Owned MQTT session. Library encoding, no library queue or reconnect replay.
use std::collections::VecDeque;
use std::future::poll_fn;
use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::Poll;
use std::time::{Duration, Instant};

use anyhow::{bail, ensure};
use moli_core::Value;
use moli_runtime::orders::{MIN_LEFT, REPLY_MARGIN};
use moli_runtime::{CommandRequest, DriverCtx, SendPermit};
use rumqttc::{ConnectReturnCode, Packet, Publish, QoS, Subscribe};
use serde_json::{Map, Value as Json, json};
use std::task::Context;
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, ReadBuf, ReadHalf, WriteHalf};
use tokio::task::JoinSet;

// Existing MQTT request-channel capacity, counting the retained active result too.
pub(super) const CAPACITY: usize = 16;
const MAX_IN: usize = 256 * 1024;
const MAX_OUT: usize = 16 * 1024;
const TICK: Duration = Duration::from_millis(20);

pub(super) trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}
pub(super) type Stream = Box<dyn Io>;

/// The gate lives BELOW TLS: poll_read on a TLS stream may also flush ciphertext.
#[derive(Default)]
pub(super) struct NativeGate(Mutex<Option<Arc<Progress>>>);
pub(super) struct Native<T> {
    pub(super) inner: T,
    pub(super) gate: Arc<NativeGate>,
}
impl<T: AsyncRead + Unpin> AsyncRead for Native<T> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}
impl<T: AsyncWrite + Unpin> AsyncWrite for Native<T> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let progress = self
            .gate
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(progress) = progress
            && let Err(error) = progress.enter()
        {
            return Poll::Ready(Err(error));
        }
        Pin::new(&mut self.inner).poll_write(cx, bytes)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let progress = self
            .gate
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(progress) = progress
            && let Err(error) = progress.enter()
        {
            return Poll::Ready(Err(error));
        }
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        // An ambiguous session is dropped, never flushed by a TLS shutdown.
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

pub(super) struct Connection {
    pub(super) stream: Stream,
    pub(super) gate: Arc<NativeGate>,
}
pub(super) async fn connect(tls: &moli_net::PinnedTls, host: &str) -> anyhow::Result<Connection> {
    // Same PinnedTls config and connector as PinnedTls::connect, with the socket gate inserted.
    let tcp = tokio::net::TcpStream::connect((host, super::PORT)).await?;
    let _ = tcp.set_nodelay(true);
    let gate = Arc::new(NativeGate::default());
    let socket = Native {
        inner: tcp,
        gate: Arc::clone(&gate),
    };
    let name = rumqttc::tokio_rustls::rustls::pki_types::ServerName::try_from(host.to_owned())?;
    let tls = rumqttc::tokio_rustls::TlsConnector::from(Arc::clone(&tls.config))
        .connect(name, socket)
        .await?;
    Ok(Connection {
        stream: Box::new(tls),
        gate,
    })
}

pub(super) fn unsent() -> String {
    moli_i18n::tr!("pilotes.ordres.non_envoye")
}
fn uncertain() -> String {
    moli_i18n::tr!("pilotes.ordres.liaison_perdue")
}

/// Private payload: intentionally has no Debug (CONNECT contains credentials).
pub(super) fn encode(packet: &Packet) -> anyhow::Result<Vec<u8>> {
    // Infer the codec's BytesMut without adding a direct dependency.
    if let Packet::Publish(publish) = packet {
        ensure!(
            rumqttc::valid_topic(&publish.topic),
            "invalid MQTT publish topic"
        );
    }
    let mut encoded = b"".as_slice().into();
    packet.write(&mut encoded, MAX_OUT)?;
    Ok(AsRef::<[u8]>::as_ref(&encoded).to_vec())
}

/// Cancellation-safe reader: bytes are committed to self before yielding again.
#[derive(Default)]
pub(super) struct Reader {
    pending: Vec<u8>,
}
impl Reader {
    pub(super) async fn packet<R: AsyncRead + Unpin>(
        &mut self,
        read: &mut R,
    ) -> anyhow::Result<Packet> {
        loop {
            let mut frame = self.pending.as_slice().into();
            match Packet::read(&mut frame, MAX_IN) {
                Ok(packet) => {
                    let used = self.pending.len() - AsRef::<[u8]>::as_ref(&frame).len();
                    self.pending.drain(..used);
                    return Ok(packet);
                }
                Err(rumqttc::Error::InsufficientBytes(_)) => {}
                Err(error) => return Err(error.into()),
            }
            ensure!(self.pending.len() < MAX_IN + 5, "MQTT receive buffer full");
            let mut bytes = [0; 4096];
            let room = (MAX_IN + 5 - self.pending.len()).min(bytes.len());
            let count = read.read(&mut bytes[..room]).await?;
            ensure!(count > 0, "MQTT connection closed");
            self.pending.extend_from_slice(&bytes[..count]);
        }
    }
}

struct Waiting {
    request: CommandRequest,
    bytes: Vec<u8>,
    permit: SendPermit,
}
struct Active {
    request: Option<CommandRequest>,
    progress: Arc<Progress>,
}
struct Progress {
    permit: Option<SendPermit>,
    until: Instant,
    entered: AtomicBool,
    cancelled: AtomicBool,
}
impl Progress {
    fn allowed(&self) -> bool {
        !self.cancelled.load(Ordering::Acquire)
            && Instant::now() < self.until
            && self.permit.as_ref().is_none_or(SendPermit::wanted)
    }
    fn enter(&self) -> io::Result<()> {
        if self.cancelled.load(Ordering::Acquire)
            || Instant::now() >= self.until
            || self
                .permit
                .as_ref()
                .is_some_and(|permit| !permit.begin_send())
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "MQTT write no longer wanted",
            ));
        }
        // Even a Pending native call is conservatively possibly handed off.
        self.entered.store(true, Ordering::Release);
        Ok(())
    }
    fn result(&self) -> Result<(), String> {
        Err(if self.entered.load(Ordering::Acquire) {
            uncertain()
        } else {
            unsent()
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Written {
    Full,
    Failed,
}

async fn write<W: AsyncWrite + Unpin>(
    output: &mut W,
    bytes: &[u8],
    progress: &Progress,
) -> Written {
    let work = async {
        let mut offset = 0;
        while offset < bytes.len() {
            let count = poll_fn(|cx| {
                if let Err(error) = progress.enter() {
                    return Poll::Ready(Err(error));
                }
                Pin::new(&mut *output).poll_write(cx, &bytes[offset..])
            })
            .await?;
            if count == 0 {
                return Err(io::Error::from(io::ErrorKind::WriteZero));
            }
            offset += count;
        }
        poll_fn(|cx| {
            if let Err(error) = progress.enter() {
                return Poll::Ready(Err(error));
            }
            Pin::new(&mut *output).poll_flush(cx)
        })
        .await
    };
    match tokio::time::timeout_at(progress.until.into(), work).await {
        Ok(Ok(())) if Instant::now() < progress.until => Written::Full,
        _ => Written::Failed,
    }
}

type Writer = WriteHalf<Stream>;
struct Writes {
    idle: Option<Writer>,
    tasks: JoinSet<(Writer, Written)>,
    active: Option<Active>,
    publisher: moli_runtime::MediaPublisher,
    gate: Arc<NativeGate>,
}
impl Writes {
    fn new(writer: Writer, publisher: moli_runtime::MediaPublisher, gate: Arc<NativeGate>) -> Self {
        Self {
            idle: Some(writer),
            tasks: JoinSet::new(),
            active: None,
            publisher,
            gate,
        }
    }
    fn start(
        &mut self,
        bytes: Vec<u8>,
        request: Option<CommandRequest>,
        permit: Option<SendPermit>,
        until: Instant,
    ) {
        let Some(mut writer) = self.idle.take() else {
            return;
        };
        let progress = Arc::new(Progress {
            permit,
            until,
            entered: AtomicBool::new(false),
            cancelled: AtomicBool::new(false),
        });
        *self.gate.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(&progress));
        self.active = Some(Active {
            request,
            progress: Arc::clone(&progress),
        });
        self.tasks.spawn(async move {
            let result = write(&mut writer, &bytes, &progress).await;
            (writer, result)
        });
    }
    /// Called only after the task's terminal result, including on abort/panic.
    fn finish(&mut self, done: Result<(Writer, Written), tokio::task::JoinError>) -> bool {
        let Some(active) = self.active.take() else {
            return false;
        };
        let full = matches!(&done, Ok((_, Written::Full)));
        if full {
            *self.gate.0.lock().unwrap_or_else(PoisonError::into_inner) = None;
        } else {
            active.progress.cancelled.store(true, Ordering::Release);
        }
        if let Some(request) = active.request {
            let result = if full {
                Ok(())
            } else {
                active.progress.result()
            };
            // Record an acquired local outcome even if nobody awaits the RPC now.
            tracing::info!(point = %request.point, request_id = ?request.metadata.request_id,
                handed = full, physical_confirmed = false, "Bambu MQTT write outcome");
            if request.abandoned()
                && let Err(error) = &result
            {
                self.publisher.tell("bambu", error.clone());
            }
            request.reply(result);
        }
        if let Ok((writer, Written::Full)) = done {
            self.idle = Some(writer);
        }
        full
    }
    fn retire_if_due(&mut self) -> bool {
        if let Some(active) = self
            .active
            .as_ref()
            .filter(|active| !active.progress.allowed())
        {
            active.progress.cancelled.store(true, Ordering::Release);
            self.tasks.abort_all();
            return true;
        }
        false
    }
    async fn close(&mut self) {
        if let Some(active) = &self.active {
            active.progress.cancelled.store(true, Ordering::Release);
        }
        self.tasks.abort_all();
        while let Some(done) = self.tasks.join_next().await {
            self.finish(done);
        }
        self.idle = None;
    }
}

fn payload(request: &CommandRequest) -> Result<Json, String> {
    match (&*request.key, &request.value) {
        ("control", Value::Text(order)) => super::print_order(order)
            .ok_or_else(|| moli_i18n::tr!("pilotes.bambu.ordre_inconnu", order = order)),
        ("light", Value::Bool(on)) => {
            Ok(json!({"system": {"sequence_id": "0", "command": "ledctrl",
            "led_node": "chamber_light", "led_mode": if *on { "on" } else { "off" },
            "led_on_time": 500, "led_off_time": 500, "loop_times": 0, "interval_time": 0}}))
        }
        (key, _) => Err(moli_i18n::tr!("pilotes.bambu.lecture_seule", point = key)),
    }
}
fn publish(topic: &str, payload: &Json) -> Packet {
    Packet::Publish(Publish::new(topic, QoS::AtMostOnce, payload.to_string()))
}
fn admit(waiting: &mut VecDeque<Waiting>, active: bool, topic: &str, request: CommandRequest) {
    let until = request
        .deadline
        .checked_sub(REPLY_MARGIN)
        .unwrap_or(request.deadline);
    let permit = request.send_permit(until);
    if waiting.len() + usize::from(active) >= CAPACITY {
        request.reply(Err(moli_i18n::tr!("pilotes.ordres.trop")));
        return;
    }
    if !permit.wanted() || Instant::now() + MIN_LEFT >= until {
        request.reply(Err(unsent()));
        return;
    }
    let bytes = payload(&request)
        .and_then(|payload| encode(&publish(topic, &payload)).map_err(|error| error.to_string()));
    match bytes {
        Ok(bytes) => waiting.push_back(Waiting {
            request,
            bytes,
            permit,
        }),
        Err(error) => request.reply(Err(error)),
    }
}
fn prune(waiting: &mut VecDeque<Waiting>) {
    let mut kept = VecDeque::new();
    for order in waiting.drain(..) {
        if order.permit.wanted() && Instant::now() + MIN_LEFT < order.permit.deadline() {
            kept.push_back(order);
        } else {
            order.request.reply(Err(unsent()));
        }
    }
    *waiting = kept;
}

/// One connection only. Errors/expiration destroy all queued business packets.
pub(super) async fn session(
    config: &super::Config,
    ctx: &mut DriverCtx,
    connection: Connection,
    connect: Vec<u8>,
    handshake_by: Instant,
) -> anyhow::Result<()> {
    let (reader, output) = tokio::io::split(connection.stream);
    let mut writes = Writes::new(output, ctx.media_publisher(), connection.gate);
    writes.start(connect, None, None, handshake_by);
    let mut live = Session {
        config,
        reader,
        decoder: Reader::default(),
        writes,
        waiting: VecDeque::new(),
        technical: VecDeque::new(),
        connected: false,
        handshake_by,
        ping_outstanding: false,
        state: Map::new(),
        filament: std::collections::HashSet::new(),
    };
    let result = live.drive(ctx).await;
    // Freeze the writer before classifying any unfinished request or reconnecting.
    live.writes.close().await;
    for order in live.waiting.drain(..) {
        order.request.reply(Err(unsent()));
    }
    super::online(ctx, &ctx.device_id(&config.serial), &live.filament, false);
    result
}
struct Session<'a> {
    config: &'a super::Config,
    reader: ReadHalf<Stream>,
    decoder: Reader,
    writes: Writes,
    waiting: VecDeque<Waiting>,
    technical: VecDeque<Packet>,
    connected: bool,
    handshake_by: Instant,
    ping_outstanding: bool,
    state: Map<String, Json>,
    filament: std::collections::HashSet<moli_core::DeviceId>,
}
impl Session<'_> {
    fn request_topic(&self) -> String {
        format!("device/{}/request", self.config.serial)
    }
    fn pushall(&mut self) {
        self.technical.push_back(publish(
            &self.request_topic(),
            &json!({"pushing": {"sequence_id":"0","command":"pushall"}}),
        ));
    }
    fn next_write(&mut self) -> anyhow::Result<()> {
        if self.writes.idle.is_none() || !self.connected {
            return Ok(());
        }
        if let Some(packet) = self.technical.pop_front() {
            let timeout = Duration::from_secs(rumqttc::NetworkOptions::new().connection_timeout());
            self.writes
                .start(encode(&packet)?, None, None, Instant::now() + timeout);
        } else if let Some(order) = self.waiting.pop_front() {
            let until = order.permit.deadline();
            self.writes
                .start(order.bytes, Some(order.request), Some(order.permit), until);
        }
        Ok(())
    }
    fn incoming(&mut self, ctx: &DriverCtx, packet: Packet) -> anyhow::Result<()> {
        if !self.connected {
            let Packet::ConnAck(ack) = packet else {
                bail!("expected MQTT CONNACK");
            };
            ensure!(
                ack.code == ConnectReturnCode::Success,
                "Connection refused, return code: `{:?}`",
                ack.code
            );
            ensure!(Instant::now() < self.handshake_by, "MQTT handshake timeout");
            self.connected = true;
            let mut subscribe = Subscribe::new(
                format!("device/{}/report", self.config.serial),
                QoS::AtMostOnce,
            );
            subscribe.pkid = 1;
            self.technical.push_back(Packet::Subscribe(subscribe));
            self.pushall();
            super::online(
                ctx,
                &ctx.device_id(&self.config.serial),
                &self.filament,
                true,
            );
            return Ok(());
        }
        match packet {
            Packet::Publish(publish) => {
                // The subscription grants QoS0; unexpected QoS is a protocol failure.
                ensure!(publish.qos == QoS::AtMostOnce, "unexpected report QoS");
                if publish.topic == format!("device/{}/report", self.config.serial) {
                    let Ok(Json::Object(report)) = serde_json::from_slice::<Json>(&publish.payload)
                    else {
                        return Ok(());
                    };
                    if let Some(Json::Object(print)) = report.get("print") {
                        super::on_report(
                            ctx,
                            &self.config.serial,
                            &super::printer_name(self.config),
                            &ctx.device_id(&self.config.serial),
                            &mut self.state,
                            &mut self.filament,
                            print,
                        );
                    }
                }
            }
            Packet::PingResp => self.ping_outstanding = false,
            Packet::Disconnect => bail!("MQTT peer disconnected"),
            _ => {}
        }
        Ok(())
    }
    async fn drive(&mut self, ctx: &mut DriverCtx) -> anyhow::Result<()> {
        let mut tick = tokio::time::interval(TICK);
        let mut refresh = tokio::time::interval_at(
            tokio::time::Instant::now() + super::PUSHALL_EVERY,
            super::PUSHALL_EVERY,
        );
        let keepalive = Duration::from_secs(30);
        let mut ping = tokio::time::interval_at(tokio::time::Instant::now() + keepalive, keepalive);
        loop {
            prune(&mut self.waiting);
            self.next_write()?;
            tokio::select! {
                command = ctx.next_command() => {
                    let Some(command) = command else { return Ok(()); };
                    if self.connected {
                        let topic = self.request_topic();
                        admit(&mut self.waiting, self.writes.active.as_ref().is_some_and(|a| a.request.is_some()), &topic, command);
                    } else { command.reply(Err(moli_i18n::tr!("pilotes.bambu.injoignable"))); }
                }
                packet = self.decoder.packet(&mut self.reader) => self.incoming(ctx, packet?)?,
                done = self.writes.tasks.join_next(), if !self.writes.tasks.is_empty() => {
                    if let Some(done) = done { ensure!(self.writes.finish(done), "MQTT write failed; session retired"); }
                }
                _ = tick.tick() => {
                    ensure!(self.connected || Instant::now() < self.handshake_by, "MQTT handshake timeout");
                    ensure!(!self.writes.retire_if_due(), "MQTT writer retired");
                }
                _ = refresh.tick(), if self.connected => {
                    // At most one refresh waits; slow writes cannot accumulate maintenance.
                    if self.technical.is_empty() { self.pushall(); }
                }
                _ = ping.tick(), if self.connected => {
                    ensure!(!self.ping_outstanding, "MQTT PINGRESP missing");
                    self.ping_outstanding = true;
                    ensure!(self.technical.len() < CAPACITY, "MQTT maintenance capacity exhausted");
                    self.technical.push_back(Packet::PingReq);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "order_tests.rs"]
mod tests;
