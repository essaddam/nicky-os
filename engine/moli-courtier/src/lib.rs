//! Bounded, capability-scoped access to the owned rumqttd router.
mod generation;
#[cfg(test)]
mod publisher_tests;
mod tcp;
use anyhow::{Result, anyhow, ensure};
pub use rumqttc::mqttbytes;
use rumqttd::local::{LinkRx, LinkTx};
use rumqttd::{Broker, Notification};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
pub use tcp::{Credentials, Peer, encode as tcp_encode, serve_tcp};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio_util::sync::CancellationToken;

pub const CAPACITY: usize = 64;
pub const MAX_PACKET: usize = 4096;
pub const PREFIX: &str = "moli/v1/";

/// Result of the synchronous enqueue boundary, never a delivery receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Publication {
    Admitted,
    Refused,
    Closed,
}

pub fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case", deny_unknown_fields)]
pub enum Role {
    Hub,
    Module {
        ids: Vec<String>,
    },
    Observer {
        session: String,
        modules: Vec<String>,
    },
}
impl Role {
    pub fn permits(&self, topic: &str, publish: bool) -> bool {
        let Some((kind, id)) = topic.strip_prefix(PREFIX).and_then(|s| s.split_once('/')) else {
            return false;
        };
        if id.contains('/') {
            return false;
        }
        match self {
            Self::Hub => {
                if publish {
                    (matches!(
                        kind,
                        "val" | "evt" | "avail" | "meta" | "cmd" | "control" | "res" | "req"
                    ) && !id.starts_with('$'))
                        || (kind == "sys" && id == "$hub")
                        || (matches!(kind, "res" | "req") && id.starts_with("$observer_"))
                } else {
                    (matches!(
                        kind,
                        "in" | "res" | "req" | "val" | "evt" | "avail" | "meta"
                    ) && id == "+")
                        || (kind == "sys" && id == "$hub")
                }
            }
            Self::Module { ids } => {
                ids.iter().any(|known| known == id)
                    && if publish {
                        matches!(kind, "in" | "res")
                    } else {
                        matches!(kind, "cmd" | "control")
                    }
            }
            Self::Observer { session, modules } => {
                if publish {
                    kind == "req" && id == session
                } else {
                    (matches!(kind, "val" | "evt" | "avail" | "meta")
                        && modules.iter().any(|known| known == id))
                        || (kind == "sys" && id == "$hub")
                        || (kind == "res" && id == session)
                }
            }
        }
    }
}
struct Inner {
    broker: Mutex<Broker>,
    slots: Arc<Semaphore>,
    closed: CancellationToken,
    healthy: AtomicBool,
}
#[derive(Clone)]
pub struct MqttBus(Arc<Inner>);
impl std::fmt::Debug for MqttBus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MqttBus")
            .field("healthy", &self.healthy())
            .finish()
    }
}
impl MqttBus {
    pub fn start() -> Result<Self> {
        let config = serde_json::from_value(serde_json::json!({"id":0,"router":{
            "max_connections":64,"max_outgoing_packet_count":64,"max_segment_size":16384,"max_segment_count":2
        }}))?;
        Ok(Self(Arc::new(Inner {
            broker: Mutex::new(Broker::new(config)),
            slots: Arc::new(Semaphore::new(48)),
            closed: CancellationToken::new(),
            healthy: AtomicBool::new(true),
        })))
    }
    pub fn healthy(&self) -> bool {
        self.0.healthy.load(Ordering::Acquire)
            && !self.0.closed.is_cancelled()
            && self
                .0
                .broker
                .try_lock()
                .is_ok_and(|broker| broker.is_running())
    }
    pub fn close_admission(&self) {
        self.0.slots.close();
        self.0.closed.cancel();
    }
    pub fn link(&self, role: Role) -> Result<Link> {
        ensure!(self.healthy(), "bus closed");
        let slot = Arc::clone(&self.0.slots).try_acquire_owned()?;
        let mut nonce = [0u8; 16];
        ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut nonce)
            .map_err(|_| anyhow!("random source unavailable"))?;
        let mut name = String::with_capacity(32);
        for byte in nonce {
            write!(name, "{byte:02x}")?;
        }
        let (tx, rx) = self
            .0
            .broker
            .lock()
            .map_err(|_| anyhow!("broker owner poisoned"))?
            .link(&name)?;
        let closed = CancellationToken::new();
        Ok(Link {
            sender: Publisher {
                tx: Arc::new(Mutex::new(tx)),
                role,
                bus: self.0.closed.clone(),
                closed: closed.clone(),
            },
            rx,
            closed,
            pending: std::collections::VecDeque::new(),
            needs_wake: false,
            _slot: slot,
        })
    }
    /// Caller joins all owned links before this; router is actually joined.
    pub fn stop(self) -> Result<()> {
        self.close_admission();
        self.0
            .broker
            .lock()
            .map_err(|_| anyhow!("broker owner poisoned"))?
            .stop()
            .map_err(|e| anyhow!(e))?;
        self.0.healthy.store(false, Ordering::Release);
        Ok(())
    }
}
#[derive(Clone)]
pub struct Publisher {
    tx: Arc<Mutex<LinkTx>>,
    role: Role,
    bus: CancellationToken,
    closed: CancellationToken,
}
impl std::fmt::Debug for Publisher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Publisher").finish_non_exhaustive()
    }
}
impl Publisher {
    pub fn admit(&self, topic: &str, body: &[u8], retained: bool) -> Publication {
        if self.bus.is_cancelled() || self.closed.is_cancelled() {
            return Publication::Closed;
        }
        if retained || body.len() > MAX_PACKET || !self.role.permits(topic, true) {
            return Publication::Refused;
        }
        match self.publish(topic, body, retained) {
            Ok(()) => Publication::Admitted,
            Err(error)
                if error
                    .downcast_ref::<rumqttd::local::LinkError>()
                    .is_some_and(rumqttd::local::LinkError::is_backpressure) =>
            {
                Publication::Refused
            }
            Err(_) => Publication::Closed,
        }
    }
    pub fn publish(&self, topic: &str, body: &[u8], retained: bool) -> Result<()> {
        ensure!(
            !retained && body.len() <= MAX_PACKET && self.role.permits(topic, true),
            "publication refused"
        );
        ensure!(
            !self.bus.is_cancelled() && !self.closed.is_cancelled(),
            "link closed"
        );
        let result = {
            // Serialize only the synchronous bounded enqueue, never an await.
            let mut sender = self.tx.lock().map_err(|_| anyhow!("publisher poisoned"))?;
            ensure!(
                !self.bus.is_cancelled() && !self.closed.is_cancelled(),
                "link closed"
            );
            sender.try_publish(topic.to_owned(), body.to_vec())
        };
        result.map(|_| ()).map_err(Into::into)
    }
    /// Retry only a refused enqueue, never a packet already admitted or sent.
    pub(crate) async fn publish_ready(
        &self,
        topic: &str,
        body: &[u8],
        stop: &CancellationToken,
    ) -> Result<()> {
        let due = tokio::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            ensure!(!stop.is_cancelled(), "peer stopped");
            ensure!(
                tokio::time::Instant::now() < due,
                "broker admission deadline exceeded"
            );
            match self.publish(topic, body, false) {
                Ok(()) => return Ok(()),
                Err(error)
                    if !error
                        .downcast_ref::<rumqttd::local::LinkError>()
                        .is_some_and(rumqttd::local::LinkError::is_backpressure)
                        || tokio::time::Instant::now() >= due =>
                {
                    return Err(error);
                }
                Err(_) => tokio::select! { biased;
                    () = stop.cancelled() => return Err(anyhow!("peer stopped")),
                    () = self.bus.cancelled() => return Err(anyhow!("bus stopped")),
                    () = self.closed.cancelled() => return Err(anyhow!("link closed")),
                    () = tokio::time::sleep(std::time::Duration::from_millis(1)) => {},
                },
            }
        }
    }
    pub fn subscribe(&self, topic: &str) -> Result<()> {
        ensure!(self.role.permits(topic, false), "subscription refused");
        ensure!(
            !self.bus.is_cancelled() && !self.closed.is_cancelled(),
            "link closed"
        );
        self.tx
            .try_lock()
            .map_err(|_| anyhow!("publisher busy"))?
            .try_subscribe(topic)?;
        Ok(())
    }
}
#[derive(Debug, Clone)]
pub struct Message {
    pub topic: String,
    pub body: Vec<u8>,
}
pub struct Link {
    sender: Publisher,
    rx: LinkRx,
    closed: CancellationToken,
    pending: std::collections::VecDeque<Message>,
    needs_wake: bool,
    _slot: OwnedSemaphorePermit,
}
impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Link").finish_non_exhaustive()
    }
}
impl Link {
    // Keep the wake pending across cancellation of recv() by an actor select.
    async fn wake_if_needed(&mut self) -> Result<()> {
        if self.needs_wake {
            tokio::select! {
                () = self.sender.bus.cancelled() => return Err(anyhow!("bus stopped")),
                () = self.closed.cancelled() => return Err(anyhow!("link closed")),
                result = self.rx.wake() => result?,
            }
            self.needs_wake = false;
        }
        Ok(())
    }
    pub fn publisher(&self) -> Publisher {
        self.sender.clone()
    }
    pub async fn subscribe_ready(&mut self, topic: &str) -> Result<()> {
        self.sender.subscribe(topic)?;
        tokio::time::timeout(std::time::Duration::from_secs(2),async {
            loop {
                self.wake_if_needed().await?;
                let next=tokio::select!{() = self.sender.bus.cancelled()=>return Err(anyhow!("bus stopped")), n=self.rx.next()=>n?};
                match next {
                    Some(Notification::DeviceAck(rumqttd::Ack::SubAck(_)))=>return Ok(()),
                    Some(Notification::Forward(frame))=>{
                        ensure!(self.pending.len()<CAPACITY && !frame.publish.retain && frame.publish.payload.len()<=MAX_PACKET,"subscription bootstrap rupture");
                        self.pending.push_back(Message{topic:String::from_utf8(frame.publish.topic.to_vec())?,body:frame.publish.payload.to_vec()});
                    }
                    Some(Notification::Unschedule)=>self.needs_wake = true,
                    _=>{},
                }
            }
        }).await?
    }

    pub async fn recv(&mut self) -> Result<Message> {
        if let Some(message) = self.pending.pop_front() {
            return Ok(message);
        }
        loop {
            self.wake_if_needed().await?;
            let notice = tokio::select! {biased; ()=self.sender.bus.cancelled()=>return Err(anyhow!("bus stopped")), ()=self.closed.cancelled()=>return Err(anyhow!("link closed")), n=self.rx.next()=>n?};
            match notice {
                Some(Notification::Forward(frame)) => {
                    ensure!(
                        !frame.publish.retain && frame.publish.payload.len() <= MAX_PACKET,
                        "invalid forwarded packet"
                    );
                    return Ok(Message {
                        topic: String::from_utf8(frame.publish.topic.to_vec())?,
                        body: frame.publish.payload.to_vec(),
                    });
                }
                Some(Notification::Unschedule) => {
                    self.needs_wake = true;
                }
                _ => {}
            }
        }
    }
}
impl Drop for Link {
    fn drop(&mut self) {
        self.closed.cancel();
        match self.sender.tx.try_lock() {
            Ok(mut tx) => {
                if tx.close().is_err() {
                    self.sender.bus.cancel();
                }
            }
            Err(_) => self.sender.bus.cancel(),
        }
    }
}
