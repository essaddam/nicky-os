//! One owned Tuya connection and command at a time; bounded local publications.
use crate::model::TuyaDevice;
use crate::orders::{self, Endpoints, Gate, Guarded, Order, Task};
use crate::protocol::{Codec, Frame, Version, cmd};
use moli_core::Value;
use moli_runtime::MediaPublisher;
use serde_json::{Value as Json, json};
use std::collections::VecDeque;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
};
use std::task::{Context, Poll};
use std::time::{Duration, Instant as StdInstant};
use tokio::io::{AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
#[cfg(not(test))]
use tokio::net::tcp::OwnedWriteHalf;
use tokio::net::{TcpStream, tcp::OwnedReadHalf};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{Instant, timeout_at};

const CONNECT: Duration = Duration::from_secs(5);
const REPLY: Duration = Duration::from_secs(5);
const HEARTBEAT: Duration = Duration::from_secs(10);
const SILENCE: Duration = Duration::from_secs(35);
const REFRESH_POWER: Duration = Duration::from_secs(30);
const POWER_DPS: [u32; 3] = [18, 19, 20];
const LIVE_CHECK: Duration = Duration::from_millis(20);
const FRAME_MAX: usize = 4096;
const BUFFER_MAX: usize = FRAME_MAX + 22 + 2048;
const RESERVE_FRAMES: usize = 16;
const RESERVE_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Address {
    pub generation: u64,
    pub endpoint: Option<(String, Version)>,
}
impl Address {
    pub fn new(endpoint: Option<(String, Version)>) -> Self {
        Self {
            generation: 0,
            endpoint,
        }
    }
    pub fn set(&mut self, endpoint: Option<(String, Version)>) -> bool {
        if self.endpoint == endpoint {
            return false;
        }
        self.generation = self.generation.wrapping_add(1);
        self.endpoint = endpoint;
        true
    }
}
#[derive(Debug)]
pub enum Up {
    State(usize, Vec<(String, Value)>),
    Online(usize, bool),
    Local(Local),
}
#[derive(Debug)]
pub struct Local {
    pub index: usize,
    pub epoch: u64,
    pub online: Option<bool>,
    pub values: Vec<(String, Value)>,
    pub published: oneshot::Sender<bool>,
}
struct Observation {
    epoch: u64,
    online: Option<bool>,
    values: Vec<(String, Value)>,
    bytes: usize,
}
#[derive(Default)]
struct Outbox {
    queue: VecDeque<Observation>,
    bytes: usize,
    pending: Option<oneshot::Receiver<bool>>,
}
impl Outbox {
    fn room(&self) -> bool {
        self.queue.len() < RESERVE_FRAMES && self.bytes + FRAME_MAX <= RESERVE_BYTES
    }
    fn empty(&self) -> bool {
        self.queue.is_empty() && self.pending.is_none()
    }
    fn push(&mut self, event: Observation) {
        self.bytes += event.bytes;
        self.queue.push_back(event);
    }
    fn send(&mut self, slot: mpsc::Permit<'_, Up>, index: usize) {
        let event = self.queue.pop_front().expect("queued observation");
        self.bytes -= event.bytes;
        let (published, receipt) = oneshot::channel();
        slot.send(Up::Local(Local {
            index,
            epoch: event.epoch,
            online: event.online,
            values: event.values,
            published,
        }));
        self.pending = Some(receipt);
    }
    fn pump(&mut self, sender: &mpsc::Sender<Up>, index: usize) -> Result<(), LinkError> {
        if let Some(pending) = &mut self.pending {
            match pending.try_recv() {
                Ok(true) => self.pending = None,
                Ok(false) | Err(oneshot::error::TryRecvError::Closed) => {
                    return Err(LinkError::Closed);
                }
                Err(oneshot::error::TryRecvError::Empty) => {}
            }
        }
        if self.pending.is_none()
            && !self.queue.is_empty()
            && let Ok(slot) = sender.try_reserve()
        {
            self.send(slot, index);
        }
        if sender.is_closed() {
            Err(LinkError::Closed)
        } else {
            Ok(())
        }
    }
}

pub struct Link {
    pub index: usize,
    pub device: Arc<TuyaDevice>,
    pub key: [u8; 16],
    pub address: watch::Receiver<Address>,
    pub orders: mpsc::Receiver<Order>,
    pub up: mpsc::Sender<Up>,
    pub stopping: watch::Receiver<bool>,
    pub ready: Arc<AtomicBool>,
    pub incarnation: Arc<AtomicU64>,
    pub endpoints: Arc<Endpoints>,
    pub publisher: MediaPublisher,
    #[cfg(test)]
    pub wire: Option<Arc<crate::order_tests::Node>>,
    #[cfg(test)]
    pub observer: Option<Arc<crate::order_tests::Wire>>,
}
#[derive(Debug, thiserror::Error)]
enum LinkError {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("{0}")]
    Protocol(#[from] crate::protocol::ProtocolError),
    #[error("no answer")]
    Timeout,
    #[error("publication consumer closed")]
    Closed,
}
impl From<io::ErrorKind> for LinkError {
    fn from(kind: io::ErrorKind) -> Self {
        Self::Io(kind.into())
    }
}

/// The oldest protocol version a device is spoken to in: what its file
/// says (3.4+), then what it proved by negotiating a session. 3.3 has no
/// device proof: a broadcast, which anyone on the network can send, may
/// move a device's address, never bring it back to an older version.
#[derive(Debug)]
struct Floor {
    version: Option<Version>,
    /// An older announcement is said once in the log.
    said: bool,
}

impl Floor {
    fn new(file: Option<Version>) -> Self {
        Self {
            version: file.filter(|v| v.negotiates()),
            said: false,
        }
    }

    /// The device negotiated a session in `version`: it holds its key.
    fn proved(&mut self, version: Version) {
        self.version = self.version.max(Some(version));
    }

    /// The version to speak to `device`, announced in `announced`.
    fn version(&mut self, device: &str, announced: Version) -> Version {
        match self.version {
            Some(floor) if announced < floor => {
                if !self.said {
                    self.said = true;
                    tracing::warn!(
                        device,
                        ?announced,
                        kept = ?floor,
                        "tuya device announced with an older protocol version: ignored"
                    );
                }
                floor
            }
            _ => announced,
        }
    }
}

struct Life {
    #[cfg(test)]
    _socket: Option<crate::order_tests::SocketLife>,
    _lease: orders::Lease,
}
#[cfg(test)]
type TransportWriter = crate::order_tests::Writer;
#[cfg(not(test))]
type TransportWriter = OwnedWriteHalf;
struct Writer {
    inner: TransportWriter,
    _life: Arc<Life>,
}
impl AsyncWrite for Writer {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, bytes)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
struct WriteDone {
    writer: Writer,
    result: io::Result<()>,
    at: StdInstant,
}
struct Connection {
    reader: OwnedReadHalf,
    writer: Option<Writer>,
    writing: Option<Task<WriteDone>>,
    codec: Codec,
    buffer: Vec<u8>,
    bootstrap: Option<Frame>,
    generation: u64,
    at: SocketAddr,
    _life: Arc<Life>,
}
impl Connection {
    fn write(
        &mut self,
        bytes: Vec<u8>,
        gate: Option<Gate>,
        until: StdInstant,
        progress: Arc<AtomicUsize>,
        #[cfg(test)] observer: Option<Arc<crate::order_tests::Wire>>,
    ) {
        let inner = self.writer.take().expect("single owned writer");
        let future = async move {
            let mut guarded = Guarded {
                inner,
                gate,
                progress,
                until,
            };
            let result = timeout_at(Instant::from_std(until), guarded.write_all(&bytes))
                .await
                .unwrap_or_else(|_| Err(io::ErrorKind::TimedOut.into()));
            WriteDone {
                writer: guarded.inner,
                result,
                at: StdInstant::now(),
            }
        };
        let task = Task::spawn(future);
        #[cfg(test)]
        let task = task.observed(observer);
        self.writing = Some(task);
    }
    async fn cancel_write(&mut self) -> Result<(), LinkError> {
        if let Some(mut task) = self.writing.take() {
            match task.cancel().await {
                Ok(done) => {
                    self.writer = Some(done.writer);
                }
                Err(error) if error.is_cancelled() => {}
                Err(error) => return Err(io::Error::other(error.to_string()).into()),
            }
        }
        Ok(())
    }
}

#[derive(Clone)]
struct Transport {
    preferred: Option<SocketAddr>,
    key: [u8; 16],
    address: watch::Receiver<Address>,
    stopping: watch::Receiver<bool>,
    endpoints: Arc<Endpoints>,
    #[cfg(test)]
    node: Option<Arc<crate::order_tests::Node>>,
}
impl Transport {
    async fn endpoint(&self, ip: &str) -> Result<Vec<SocketAddr>, LinkError> {
        #[cfg(test)]
        {
            let node = self
                .node
                .as_ref()
                .ok_or_else(|| io::Error::other("synthetic endpoint required before dial"))?;
            node.connect.pass().await;
            let _ = ip;
            Ok(vec![self.preferred.unwrap_or(node.at)])
        }
        #[cfg(not(test))]
        {
            if let Some(at) = self.preferred {
                return Ok(vec![at]);
            }
            let addresses: Vec<_> = tokio::net::lookup_host((ip, 6668)).await?.collect();
            if addresses.is_empty() {
                Err(io::Error::other("no Tuya endpoint").into())
            } else {
                Ok(addresses)
            }
        }
    }
}
async fn next_frame(
    codec: &Codec,
    reader: &mut OwnedReadHalf,
    buffer: &mut Vec<u8>,
) -> Result<Frame, LinkError> {
    loop {
        if let Some(frame) = codec.decode(buffer)? {
            return Ok(frame);
        }
        if buffer.len() > BUFFER_MAX {
            return Err(io::Error::other("frame buffer bound").into());
        }
        let mut chunk = [0; 1024];
        let n = reader.read(&mut chunk).await?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        buffer.extend_from_slice(&chunk[..n]);
    }
}
struct Setup {
    transport: Transport,
    target: Address,
    version: Version,
    floor: Arc<Mutex<Floor>>,
    until: StdInstant,
    read: bool,
    power: bool,
    id: String,
    permit: Option<moli_runtime::SendPermit>,
}
impl Setup {
    fn allowed(&self) -> bool {
        StdInstant::now() < self.until
            && !*self.transport.stopping.borrow()
            && self.transport.address.borrow().generation == self.target.generation
            && self
                .permit
                .as_ref()
                .is_none_or(moli_runtime::SendPermit::wanted)
    }
    async fn run(self) -> Result<Connection, LinkError> {
        timeout_at(Instant::from_std(self.until), self.connect())
            .await
            .map_err(|_| LinkError::Timeout)?
    }
    async fn dial(&self) -> Result<(SocketAddr, orders::Lease, TcpStream), LinkError> {
        if !self.allowed() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let ip = &self
            .target
            .endpoint
            .as_ref()
            .ok_or_else(|| io::Error::other("missing address"))?
            .0;
        let addresses = self.transport.endpoint(ip).await?;
        let mut last = io::Error::other("no reachable Tuya endpoint");
        for at in addresses {
            if !self.allowed() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let lease = self.transport.endpoints.link(at).await;
            if !self.allowed() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            match TcpStream::connect(at).await {
                Ok(stream) => return Ok((at, lease, stream)),
                Err(error) => {
                    last = error;
                    drop(lease);
                    if !self.read {
                        return Err(last.into());
                    }
                }
            }
        }
        Err(last.into())
    }
    async fn connect(self) -> Result<Connection, LinkError> {
        let (at, lease, stream) = self.dial().await?;
        #[cfg(test)]
        self.transport
            .node
            .as_ref()
            .expect("socket observer")
            .link_opened
            .add_permits(1);
        stream.set_nodelay(true)?;
        let life = Arc::new(Life {
            _lease: lease,
            #[cfg(test)]
            _socket: self
                .transport
                .node
                .as_ref()
                .map(crate::order_tests::Node::socket),
        });
        let (reader, writer) = stream.into_split();
        #[cfg(test)]
        let writer = crate::order_tests::Writer::new(
            writer,
            Arc::clone(self.transport.node.as_ref().expect("writer observer")),
        );
        let writer = Writer {
            inner: writer,
            _life: Arc::clone(&life),
        };
        let mut connection = Connection {
            reader,
            writer: Some(writer),
            writing: None,
            codec: Codec::new(self.version, self.transport.key),
            buffer: Vec::with_capacity(1024),
            bootstrap: None,
            generation: self.target.generation,
            at,
            _life: life,
        };
        self.negotiate(&mut connection).await?;
        if self.read {
            connection.bootstrap = Some(self.bootstrap(&mut connection).await?);
        }
        if !self.allowed() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        Ok(connection)
    }
    async fn negotiate(&self, connection: &mut Connection) -> Result<(), LinkError> {
        if !self.version.negotiates() {
            return Ok(());
        }
        let (start, local) = connection.codec.session_start();
        #[cfg(test)]
        self.transport
            .node
            .as_ref()
            .expect("handshake observer")
            .handshake_local(local);
        if !self.allowed() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        connection
            .writer
            .as_mut()
            .expect("setup writer")
            .write_all(&start)
            .await?;
        let response = next_frame(
            &connection.codec,
            &mut connection.reader,
            &mut connection.buffer,
        )
        .await?;
        let finish = connection.codec.session_finish(local, &response)?;
        self.floor
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .proved(self.version);
        if !self.allowed() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        connection
            .writer
            .as_mut()
            .expect("setup writer")
            .write_all(&finish)
            .await?;
        Ok(())
    }
    async fn bootstrap(&self, connection: &mut Connection) -> Result<Frame, LinkError> {
        let query = if self.version == Version::V33 {
            connection.codec.encode(
                cmd::DP_QUERY,
                json!({"gwId":self.id,"devId":self.id,"uid":self.id,"t":now()})
                    .to_string()
                    .as_bytes(),
            )
        } else {
            connection.codec.encode(cmd::DP_QUERY_NEW, b"{}")
        };
        if !self.allowed() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        connection
            .writer
            .as_mut()
            .expect("setup writer")
            .write_all(&query)
            .await?;
        if self.power {
            connection
                .writer
                .as_mut()
                .expect("setup writer")
                .write_all(
                    &connection
                        .codec
                        .encode(cmd::UPDATEDPS, br#"{"dpId":[18,19,20]}"#),
                )
                .await?;
        }
        loop {
            let frame = next_frame(
                &connection.codec,
                &mut connection.reader,
                &mut connection.buffer,
            )
            .await?;
            if matches!(frame.cmd, cmd::CONTROL | cmd::CONTROL_NEW) {
                return Err(io::Error::other("control during read bootstrap").into());
            }
            if matches!(
                frame.cmd,
                cmd::STATUS | cmd::DP_QUERY | cmd::DP_QUERY_NEW | cmd::UPDATEDPS
            ) && connection
                .codec
                .open_json(&frame.payload)?
                .is_some_and(|j| {
                    j.get("dps")
                        .or_else(|| j.get("data").and_then(|d| d.get("dps")))
                        .is_some()
                })
            {
                return Ok(frame);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Rpc {
    Accepted,
    Refused(u32),
    Unknown,
}
impl Rpc {
    fn result(self) -> Result<(), String> {
        match self {
            Self::Accepted => Ok(()),
            Self::Refused(code) => Err(moli_i18n::tr!("pilotes.tuya.refuse", code = code)),
            Self::Unknown => Err(orders::unknown()),
        }
    }
}
struct Active {
    order: Order,
    command: u32,
    sequence: u32,
    total: usize,
    candidate: Option<(Rpc, StdInstant)>,
    write_complete: bool,
}
enum Next {
    Rotate(Box<Order>),
    Done,
    Reset,
    Stop,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Reading,
    Rotating,
    Stopping,
}
struct Session {
    connection: Connection,
    single_control: bool,
    awaiting: Option<Order>,
    active: Option<Active>,
    heard: StdInstant,
    ending: Option<StdInstant>,
    read_dead: bool,
}
struct Ended {
    connection: Connection,
    next: Next,
    awaiting: Option<Order>,
}
impl Session {
    fn end(self, next: Next) -> Ended {
        Ended {
            connection: self.connection,
            next,
            awaiting: self.awaiting,
        }
    }
}
impl Ended {
    async fn collect(self, publisher: &MediaPublisher) -> Next {
        let Self {
            mut connection,
            next,
            awaiting,
        } = self;
        let _ = connection.cancel_write().await;
        drop(connection);
        if let Some(order) = awaiting {
            order.refuse(publisher);
        }
        next
    }
}
struct Boundary {
    until: StdInstant,
    reported: bool,
}
struct Owner {
    link: Link,
    queue: VecDeque<Order>,
    outbox: Outbox,
    floor: Arc<Mutex<Floor>>,
    online: bool,
    heartbeat: StdInstant,
    refresh: StdInstant,
    phase: Phase,
    order_open: bool,
    epoch: u64,
    publication_epoch: u64,
    read_at: Option<SocketAddr>,

    recovery_until: Option<StdInstant>,
    boundary: Option<Boundary>,
}
impl Link {
    pub async fn run(self) {
        let floor = Arc::new(Mutex::new(Floor::new(self.device.version)));
        let epoch = self.incarnation.load(Ordering::Acquire);
        let mut owner = Owner {
            link: self,
            queue: VecDeque::new(),
            outbox: Outbox::default(),
            floor,
            online: false,
            heartbeat: StdInstant::now() + HEARTBEAT,
            refresh: StdInstant::now() + REFRESH_POWER,
            phase: Phase::Reading,
            order_open: true,
            epoch,
            publication_epoch: 0,
            read_at: None,

            recovery_until: None,
            boundary: None,
        };
        owner.run().await;
    }
}
impl Owner {
    fn stopping(&self) -> bool {
        self.phase == Phase::Stopping
    }
    fn rotating(&self) -> bool {
        self.phase == Phase::Rotating
    }
    fn set_phase(&mut self, phase: Phase) {
        if !self.stopping() {
            self.phase = phase;
        }
    }

    fn tick(&mut self) {
        if *self.link.stopping.borrow() {
            self.phase = Phase::Stopping;
        }
        orders::prune(&mut self.queue, &self.link.publisher);
        if self.stopping() {
            self.link.ready.store(false, Ordering::Release);
            orders::refuse_all(&mut self.queue, &self.link.publisher);
        }
    }
    fn receive(&mut self, order: Option<Order>, admit: bool) {
        let Some(order) = order else {
            self.order_open = false;
            self.phase = Phase::Stopping;
            return;
        };
        let address = self.link.address.borrow().generation;
        if admit
            && !self.stopping()
            && order.generation == address
            && order.incarnation == self.epoch
            && order.ready()
        {
            self.queue.push_back(order);
        } else {
            order.refuse(&self.link.publisher);
        }
    }
    fn pump(&mut self) -> Result<(), LinkError> {
        self.outbox.pump(&self.link.up, self.link.index)
    }
    async fn flush(&mut self, until: StdInstant) -> Result<(), LinkError> {
        loop {
            self.tick();
            self.pump()?;
            if self.outbox.empty() {
                return Ok(());
            }
            if StdInstant::now() >= until {
                return Err(LinkError::Timeout);
            }
            tokio::select! {
                order=self.link.orders.recv(),if self.order_open=>self.receive(order,self.rotating()),
                ()=tokio::time::sleep(LIVE_CHECK)=>{},
            }
        }
    }
    async fn offline(&mut self, until: StdInstant) -> Result<(), LinkError> {
        self.flush(until).await?;
        if self.online {
            self.online = false;
            self.outbox.push(Observation {
                epoch: self.publication_epoch,
                online: Some(false),
                values: Vec::new(),
                bytes: 0,
            });
        }
        self.flush(until).await
    }
    fn fence_boundary(&mut self, until: StdInstant) {
        self.link.ready.store(false, Ordering::Release);
        self.boundary = Some(Boundary {
            until,
            reported: false,
        });
        self.recovery_until = Some(until);
    }
    async fn boundary_ready(&mut self) -> bool {
        let Some(mut boundary) = self.boundary.take() else {
            return true;
        };
        self.link.ready.store(false, Ordering::Release);
        if self.offline(boundary.until).await.is_ok() {
            return true;
        }
        if !boundary.reported {
            tracing::warn!(
                "Tuya epoch barrier not acknowledged before its bound; remaining unavailable"
            );
            self.link
                .publisher
                .tell("tuya", moli_i18n::tr!("pilotes.tuya.connexion_perdue"));
            boundary.reported = true;
        }
        self.boundary = Some(boundary);
        if !self.stopping() {
            self.idle(LIVE_CHECK).await;
        }
        false
    }
    fn retire(&mut self) {
        self.set_phase(Phase::Reading);
        self.link.ready.store(false, Ordering::Release);
        orders::refuse_all(&mut self.queue, &self.link.publisher);
        self.epoch = self.link.incarnation.fetch_add(1, Ordering::AcqRel) + 1;
    }
    async fn prepare(
        &mut self,
        read: bool,
        order: Option<&Order>,
        until: StdInstant,
        admit: bool,
    ) -> Result<Connection, LinkError> {
        let target = self.link.address.borrow().clone();
        let announced = target
            .endpoint
            .as_ref()
            .ok_or_else(|| io::Error::other("missing address"))?
            .1;
        let version = self
            .floor
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .version(&self.link.device.name, announced);
        let transport = Transport {
            preferred: if read { None } else { self.read_at },
            key: self.link.key,
            address: self.link.address.clone(),
            stopping: self.link.stopping.clone(),
            endpoints: Arc::clone(&self.link.endpoints),
            #[cfg(test)]
            node: self.link.wire.clone(),
        };
        let permit = order.map(|o| o.permit.clone());
        let power = self
            .link
            .device
            .dps
            .iter()
            .any(|dp| POWER_DPS.contains(&dp.id));
        let setup = Setup {
            transport,
            target: target.clone(),
            version,
            floor: Arc::clone(&self.floor),
            until,
            read,
            power,
            id: self.link.device.id.clone(),
            permit,
        }
        .run();
        tokio::pin!(setup);
        loop {
            self.tick();
            self.pump()?;
            if self.stopping()
                || self.link.address.borrow().generation != target.generation
                || order.is_some_and(|o| !o.ready())
            {
                return Err(io::ErrorKind::Interrupted.into());
            }
            tokio::select! {
                result=&mut setup=>{
                    let connection=result?;
                    if self.link.address.borrow().generation!=target.generation {return Err(io::ErrorKind::Interrupted.into());}
                    self.link.address.borrow_and_update();
                    return Ok(connection);
                },
                incoming=self.link.orders.recv(),if self.order_open=>self.receive(incoming,admit),
                ()=tokio::time::sleep(LIVE_CHECK)=>{},
            }
        }
    }
    async fn idle(&mut self, delay: Duration) {
        let wake = Instant::now() + delay;
        loop {
            self.tick();
            if self.stopping() {
                return;
            }
            let _ = self.pump();
            tokio::select! {
                incoming=self.link.orders.recv(),if self.order_open=>self.receive(incoming,false),
                _=self.link.address.changed()=>return,
                ()=tokio::time::sleep_until(wake)=>return,
            }
        }
    }
    async fn command_turn(&mut self, order: Order) -> bool {
        self.set_phase(Phase::Rotating);
        let boundary = self.offline(order.until).await;
        if boundary.is_err() || !order.ready() {
            let until = order.until;
            order.refuse(&self.link.publisher);
            self.retire();
            if boundary.is_err() {
                self.fence_boundary(until);
            }
            return false;
        }
        if let Ok(connection) = self.prepare(false, Some(&order), order.until, true).await {
            #[cfg(test)]
            if let Some(node) = &self.link.wire {
                node.c_ready.pass().await;
            }
            self.publication_epoch = self.publication_epoch.wrapping_add(1);
            let finish = self
                .connected(connection, Some(order))
                .await
                .collect(&self.link.publisher)
                .await;
            if matches!(finish, Next::Reset) {
                self.retire();
            }
        } else {
            order.refuse(&self.link.publisher);
            self.retire();
        }
        let resume_by = StdInstant::now() + CONNECT + REPLY;
        if self.offline(resume_by).await.is_err() {
            self.retire();
            self.fence_boundary(resume_by);
        }
        self.recovery_until = Some(resume_by);
        true
    }
    async fn run(&mut self) {
        let mut recovery = false;
        while !self.stopping() {
            self.tick();
            if !self.boundary_ready().await {
                continue;
            }
            if self.link.address.borrow().endpoint.is_none() {
                self.idle(Duration::from_secs(3600)).await;
                continue;
            }
            let until = self
                .recovery_until
                .take()
                .unwrap_or_else(|| StdInstant::now() + CONNECT + REPLY);
            let prepared = self.prepare(true, None, until, recovery).await;
            let connection = match prepared {
                Ok(connection) => connection,
                Err(error) => {
                    self.retire();
                    tracing::debug!(error=%error,"tuya read bootstrap unavailable");
                    self.idle(Duration::from_secs(2)).await;
                    continue;
                }
            };
            self.set_phase(Phase::Reading);
            self.read_at = Some(connection.at);
            self.publication_epoch = self.publication_epoch.wrapping_add(1);
            self.link.ready.store(true, Ordering::Release);
            #[cfg(test)]
            if let Some(node) = &self.link.wire {
                node.ready();
            }
            let next = self
                .connected(connection, None)
                .await
                .collect(&self.link.publisher)
                .await;
            match next {
                Next::Rotate(order) => {
                    recovery = self.command_turn(*order).await;
                }
                Next::Reset => {
                    self.retire();
                    let resume_by = self
                        .recovery_until
                        .unwrap_or_else(|| StdInstant::now() + CONNECT + REPLY);
                    if self.offline(resume_by).await.is_err() {
                        self.fence_boundary(resume_by);
                    }
                    self.recovery_until = Some(resume_by);
                    recovery = false;
                }
                Next::Stop => {
                    self.phase = Phase::Stopping;
                }
                Next::Done => {}
            }
        }
        self.link.ready.store(false, Ordering::Release);
        orders::refuse_all(&mut self.queue, &self.link.publisher);
        if self
            .offline(StdInstant::now() + CONNECT + REPLY)
            .await
            .is_err()
            && !self.outbox.empty()
        {
            tracing::warn!("Tuya observations not fully published before link exit");
            self.link
                .publisher
                .tell("tuya", moli_i18n::tr!("pilotes.tuya.connexion_perdue"));
        }
    }
    fn observation(&mut self, codec: &Codec, frame: &Frame) -> Result<(), LinkError> {
        let values = if matches!(
            frame.cmd,
            cmd::STATUS
                | cmd::DP_QUERY
                | cmd::DP_QUERY_NEW
                | cmd::CONTROL
                | cmd::CONTROL_NEW
                | cmd::UPDATEDPS
        ) {
            match codec.open_json(&frame.payload)? {
                Some(json) => json
                    .get("dps")
                    .or_else(|| json.get("data").and_then(|d| d.get("dps")))
                    .and_then(Json::as_object)
                    .map(|dps| self.link.device.decode_dps(dps))
                    .unwrap_or_default(),
                None => Vec::new(),
            }
        } else {
            Vec::new()
        };
        let online = if self.online {
            None
        } else {
            self.online = true;
            Some(true)
        };
        if online.is_some() || !values.is_empty() {
            self.outbox.push(Observation {
                epoch: self.publication_epoch,
                online,
                values,
                bytes: frame.payload.len(),
            });
        }
        Ok(())
    }
    fn start_control(
        &self,
        connection: &mut Connection,
        order: Order,
    ) -> Result<Active, Box<Order>> {
        #[cfg(test)]
        if let Some(node) = &self.link.wire
            && let Some(sequence) = node.take_sequence()
        {
            connection.codec.fixture_sequence(sequence);
        }
        if !order.ready()
            || order.generation != self.link.address.borrow().generation
            || order.generation != connection.generation
            || order.incarnation != self.epoch
            || connection.codec.sequence() == 0
        {
            return Err(Box::new(order));
        }
        let id = self.link.device.id.as_str();
        let command = if connection.codec.version == Version::V33 {
            cmd::CONTROL
        } else {
            cmd::CONTROL_NEW
        };
        let payload = if command == cmd::CONTROL {
            json!({"devId":id,"uid":id,"t":now(),"dps":&order.dps})
        } else {
            json!({"protocol":5,"t":now().parse::<u64>().unwrap_or(0),"data":{"dps":&order.dps}})
        };
        let (bytes, sequence) = connection
            .codec
            .tracked(command, payload.to_string().as_bytes());
        let total = bytes.len();
        let gate = Gate {
            permit: order.permit.clone(),
            address: self.link.address.clone(),
            generation: order.generation,
            incarnation: Arc::clone(&self.link.incarnation),
            expected_incarnation: order.incarnation,
            stopping: self.link.stopping.clone(),
        };
        connection.write(
            bytes,
            Some(gate),
            order.until,
            Arc::clone(&order.progress),
            #[cfg(test)]
            self.link.observer.clone(),
        );
        Ok(Active {
            order,
            command,
            sequence,
            total,
            candidate: None,
            write_complete: false,
        })
    }
    fn outcome(connection: &Connection, frame: &Frame, active: &Active) -> Option<Rpc> {
        if frame.cmd != active.command
            || (connection.codec.version != Version::V35 && frame.seqno != active.sequence)
        {
            return None;
        }
        if connection.codec.version == Version::V35 {
            return Some(Rpc::Unknown);
        }
        let Some(code) = frame.retcode else {
            return Some(Rpc::Unknown);
        };
        if !frame.payload.is_empty() {
            let Ok(Some(Json::Object(body))) = connection.codec.open_json(&frame.payload) else {
                return Some(Rpc::Unknown);
            };
            if body
                .get("error")
                .is_some_and(|value| value.as_i64() != Some(i64::from(code)))
                || body
                    .get("success")
                    .is_some_and(|value| value.as_bool() != Some(code == 0))
                || body
                    .get("retcode")
                    .is_some_and(|value| value.as_i64() != Some(i64::from(code)))
            {
                return Some(Rpc::Unknown);
            }
        }
        Some(if code == 0 {
            Rpc::Accepted
        } else {
            Rpc::Refused(code)
        })
    }

    fn drain_frames(&mut self, session: &mut Session, now: StdInstant) {
        while self.outbox.room() && !session.read_dead {
            let frame = match session
                .connection
                .codec
                .decode(&mut session.connection.buffer)
            {
                Ok(Some(f)) => f,
                Ok(None) => break,
                Err(_) => {
                    session.read_dead = true;
                    session.ending.get_or_insert(now + CONNECT + REPLY);
                    break;
                }
            };
            session.heard = StdInstant::now();
            if matches!(
                frame.cmd,
                cmd::SESS_KEY_NEG_START | cmd::SESS_KEY_NEG_RESP | cmd::SESS_KEY_NEG_FINISH
            ) {
                session.read_dead = true;
                session.ending.get_or_insert(now + CONNECT + REPLY);
                break;
            }
            #[cfg(test)]
            if let Some(node) = &self.link.wire {
                node.decoded(frame.payload.len());
            }
            if session.single_control
                && session.active.is_none()
                && matches!(frame.cmd, cmd::CONTROL | cmd::CONTROL_NEW)
            {
                if let Some(order) = session.awaiting.take() {
                    order.refuse(&self.link.publisher);
                }
                session.ending = Some(now);
            }
            if let Some(current) = &mut session.active
                && let Some(answer) = Self::outcome(&session.connection, &frame, current)
            {
                let seen = StdInstant::now();
                if current.order.bytes() == 0 {
                    current.candidate = Some((Rpc::Unknown, seen));
                    session.ending.get_or_insert(now + CONNECT + REPLY);
                } else if seen <= current.order.until {
                    current.candidate = Some((
                        current.candidate.map_or(answer, |(old, _)| {
                            if old == answer { answer } else { Rpc::Unknown }
                        }),
                        seen,
                    ));
                }
            }
            if self.observation(&session.connection.codec, &frame).is_err() {
                session.read_dead = true;
                session.ending.get_or_insert(now + CONNECT + REPLY);
            }
            if self.pump().is_err() {
                session.ending = Some(now);
                break;
            }
        }
    }
    async fn expire_active(&mut self, session: &mut Session, now: StdInstant) {
        if let Some(current) = &session.active {
            let zero = current.order.bytes() == 0;
            if (zero && (!current.order.ready() || self.stopping() || session.ending.is_some()))
                || now >= current.order.until
            {
                let _ = session.connection.cancel_write().await;
                let current = session.active.take().expect("session.active command");
                let bytes = current.order.bytes();
                let acquired = current.candidate.filter(|(_, at)| {
                    *at <= current.order.until && bytes == current.total && current.write_complete
                });
                let result = acquired.map_or_else(
                    || {
                        Err(if bytes == 0 {
                            orders::unsent()
                        } else if bytes < current.total {
                            moli_i18n::tr!("pilotes.ordres.liaison_perdue")
                        } else {
                            orders::unknown()
                        })
                    },
                    |(result, _)| result.result(),
                );
                current.order.finish(result, &self.link.publisher);
                session.ending.get_or_insert(now + CONNECT + REPLY);
            }
        }
    }
    async fn closing(&mut self, session: &mut Session, now: StdInstant) -> Option<Next> {
        if let Some(deadline) = session.ending {
            if session.active.is_none()
                && session.connection.writing.is_none()
                && self.outbox.empty()
            {
                if session.connection.buffer.is_empty() && !session.read_dead {
                    let mut chunk = [0; 2048];
                    match session.connection.reader.try_read(&mut chunk) {
                        Ok(0) => session.read_dead = true,
                        Ok(n) => {
                            session.connection.buffer.extend_from_slice(&chunk[..n]);
                            return None;
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                        Err(_) => session.read_dead = true,
                    }
                }
                if session.read_dead || session.connection.buffer.is_empty() {
                    self.recovery_until = Some(deadline);
                    return Some(if self.stopping() {
                        Next::Stop
                    } else {
                        Next::Reset
                    });
                }
            }
            if now >= deadline {
                if let Some(current) = session.active.take() {
                    let _ = session.connection.cancel_write().await;
                    let bytes = current.order.bytes();
                    current.order.finish(
                        Err(if bytes == 0 {
                            orders::unsent()
                        } else {
                            orders::unknown()
                        }),
                        &self.link.publisher,
                    );
                }
                self.recovery_until = Some(deadline);
                if !session.connection.buffer.is_empty() {
                    tracing::warn!("Tuya receive epoch ended inside a frame");
                }
                return Some(if self.stopping() {
                    Next::Stop
                } else {
                    Next::Reset
                });
            }
        }
        None
    }
    fn maintenance(&mut self, connection: &mut Connection, now: StdInstant) {
        let (kind, body) = if now >= self.heartbeat {
            self.heartbeat = now + HEARTBEAT;
            (
                cmd::HEART_BEAT,
                json!({"gwId":self.link.device.id,"devId":self.link.device.id}),
            )
        } else {
            self.refresh = now + REFRESH_POWER;
            (cmd::UPDATEDPS, json!({"dpId":[18,19,20]}))
        };
        if kind != cmd::UPDATEDPS
            || self
                .link
                .device
                .dps
                .iter()
                .any(|d| POWER_DPS.contains(&d.id))
        {
            let bytes = connection.codec.encode(kind, body.to_string().as_bytes());
            connection.write(
                bytes,
                None,
                now + REPLY,
                Arc::new(AtomicUsize::new(0)),
                #[cfg(test)]
                self.link.observer.clone(),
            );
        }
    }
    fn schedule(&mut self, session: &mut Session, now: StdInstant) -> Option<Next> {
        if session.active.is_some() || session.connection.writing.is_some() {
            return None;
        }
        // Finish the last allocated write/result, then close before any reuse.
        if session.connection.codec.sequence() == 0 {
            return Some(Next::Reset);
        }
        if !session.single_control && (now >= self.heartbeat || now >= self.refresh) {
            self.maintenance(&mut session.connection, now);
            return None;
        }
        let next = session.awaiting.take().or_else(|| self.queue.pop_front());
        if let Some(order) = next {
            if !session.single_control && session.connection.codec.version == Version::V35 {
                return Some(Next::Rotate(Box::new(order)));
            }
            match self.start_control(&mut session.connection, order) {
                Ok(order) => session.active = Some(order),
                Err(order) => {
                    order.refuse(&self.link.publisher);
                    if session.single_control {
                        return Some(Next::Reset);
                    }
                }
            }
        }
        None
    }
    async fn session_step(&mut self, session: &mut Session, now: StdInstant) -> Option<Next> {
        let terminal = session
            .active
            .as_ref()
            .is_some_and(|a| a.write_complete && a.candidate.is_some());
        let can_read = self.outbox.room() && !session.read_dead;
        let mut chunk = [0; 2048];
        let publication_pending = self.outbox.pending.is_some();
        let publication_waiting = self.outbox.pending.is_none() && !self.outbox.queue.is_empty();
        let wake = if session.active.is_some() || !self.queue.is_empty() || session.ending.is_some()
        {
            now + LIVE_CHECK
        } else {
            self.heartbeat
                .min(self.refresh)
                .min(session.heard + SILENCE)
        };
        let has_write = session.connection.writing.is_some();
        #[cfg(test)]
        let terminal_wait = {
            let node = self.link.wire.clone();
            async move {
                if let Some(node) = node {
                    node.result.pass().await;
                }
            }
        };
        #[cfg(not(test))]
        let terminal_wait = std::future::ready(());
        let publication_sender = self.link.up.clone();
        tokio::select! {
            incoming=self.link.orders.recv(),if self.order_open=>self.receive(incoming,session.ending.is_none()),
            ()=tokio::time::sleep_until(Instant::from_std(wake))=>{},
            _=self.link.stopping.changed(),if !self.stopping()=>{},
            _=self.link.address.changed()=>{},
            slot=publication_sender.reserve(),if publication_waiting=>{
                match slot {Ok(slot)=>self.outbox.send(slot,self.link.index),Err(_)=>{session.ending.get_or_insert(StdInstant::now());}}
            }
            receipt=async {self.outbox.pending.as_mut().expect("pending publication").await},if publication_pending=>{
                self.outbox.pending=None;
                if !matches!(receipt,Ok(true)){session.ending.get_or_insert(StdInstant::now());}
            }
            result=async {session.connection.writing.as_mut().expect("owned write").join().await},if has_write=>{
                session.connection.writing.take();
                if let Ok(done)=result {session.connection.writer=Some(done.writer);if let Some(current)=&mut session.active {current.write_complete=done.result.is_ok() && current.order.bytes()==current.total;}
                        if done.result.is_err(){
                            if let Some(current)=session.active.take(){let bytes=current.order.bytes();current.order.finish(Err(if bytes==0{orders::unsent()}else if bytes<current.total{moli_i18n::tr!("pilotes.ordres.liaison_perdue")}else{orders::unknown()}),&self.link.publisher);}
                            session.ending.get_or_insert(done.at+CONNECT+REPLY);
                        }
                } else {
                        if let Some(current)=session.active.take(){let bytes=current.order.bytes();current.order.finish(Err(if bytes==0{orders::unsent()}else{orders::unknown()}),&self.link.publisher);}
                        session.ending.get_or_insert(StdInstant::now()+CONNECT+REPLY);
                }
            }
            ()=terminal_wait,if terminal=>{
                let current=session.active.take().expect("terminal retained");let answer=current.candidate.expect("terminal received").0;
                current.order.finish(answer.result(),&self.link.publisher);
                if session.single_control{return Some(Next::Done);}
            }
            read=session.connection.reader.read(&mut chunk),if can_read=>{
                match read {Ok(0)|Err(_)=>{session.read_dead=true;session.ending.get_or_insert(StdInstant::now()+CONNECT+REPLY);},Ok(n)=>{
                    if session.connection.buffer.len()+n>BUFFER_MAX {session.read_dead=true;session.ending.get_or_insert(StdInstant::now()+CONNECT+REPLY);}else{session.connection.buffer.extend_from_slice(&chunk[..n]);}
                }}
            }
        }
        if session.heard.elapsed() > SILENCE {
            session.read_dead = true;
            session
                .ending
                .get_or_insert(StdInstant::now() + CONNECT + REPLY);
        }
        None
    }
    async fn connected(&mut self, connection: Connection, command: Option<Order>) -> Ended {
        let mut session = Session {
            connection,
            single_control: command.is_some(),
            awaiting: command,
            active: None,
            heard: StdInstant::now(),
            ending: None,
            read_dead: false,
        };
        if let Some(frame) = session.connection.bootstrap.take() {
            #[cfg(test)]
            if let Some(node) = &self.link.wire {
                node.decoded(frame.payload.len());
            }
            if self.observation(&session.connection.codec, &frame).is_err() {
                return session.end(Next::Reset);
            }
        }
        loop {
            self.tick();
            if self.pump().is_err() {
                session.ending = Some(StdInstant::now());
            }
            let now = StdInstant::now();
            if self.link.address.borrow().generation != session.connection.generation {
                session.ending.get_or_insert(now + CONNECT + REPLY);
            }
            self.drain_frames(&mut session, now);
            self.expire_active(&mut session, now).await;
            if session.ending.is_some() {
                self.link.ready.store(false, Ordering::Release);
                orders::refuse_all(&mut self.queue, &self.link.publisher);
            }
            if self.stopping() && session.active.is_none() {
                session.ending.get_or_insert(now + CONNECT + REPLY);
            }
            if let Some(next) = self.closing(&mut session, now).await {
                return session.end(next);
            }
            if session.ending.is_none()
                && let Some(next) = self.schedule(&mut session, now)
            {
                return session.end(next);
            }
            if let Some(next) = self.session_step(&mut session, now).await {
                return session.end(next);
            }
        }
    }
}

fn now() -> String {
    (moli_core::now_ms() / 1000).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broadcast_never_lowers_the_version_a_device_proved() {
        // Nothing known yet: the announcement decides.
        let mut floor = Floor::new(None);
        assert_eq!(floor.version("prise", Version::V33), Version::V33);
        // A 3.5 session negotiated: 3.3 or 3.4 announced, 3.5 spoken.
        floor.proved(Version::V35);
        assert_eq!(floor.version("prise", Version::V33), Version::V35);
        assert_eq!(floor.version("prise", Version::V34), Version::V35);
        // The device file says 3.4: never 3.3, a newer one is taken.
        let mut floor = Floor::new(Some(Version::V34));
        assert_eq!(floor.version("prise", Version::V33), Version::V34);
        assert_eq!(floor.version("prise", Version::V35), Version::V35);
        // 3.3 in the file proves nothing.
        let mut floor = Floor::new(Some(Version::V33));
        assert_eq!(floor.version("prise", Version::V33), Version::V33);
    }
}
