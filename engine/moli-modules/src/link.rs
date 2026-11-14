//! Same short-message contract on memory and authenticated loopback MQTT.
use anyhow::{Result, anyhow, ensure};
pub use moli_courtier::Publication;
use moli_courtier::{Credentials, Link, Message, Role};
use rumqttc::{AsyncClient, Event, EventLoop, MqttOptions, Packet, QoS};
use std::{collections::VecDeque, future::Future, pin::Pin, time::Duration};
use tokio_util::sync::CancellationToken;
pub enum ModuleLink {
    Local(Link),
    Tcp {
        client: AsyncClient,
        events: TcpEvents,
        role: Role,
        pending: VecDeque<Message>,
    },
}
impl std::fmt::Debug for ModuleLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModuleLink").finish_non_exhaustive()
    }
}
impl ModuleLink {
    pub async fn remote(port: u16, credentials: &Credentials, role: Role) -> Result<Self> {
        ensure!(port != 0, "broker port required");
        let mut options = MqttOptions::new(&credentials.client_id, "127.0.0.1", port);
        options.set_credentials(&credentials.client_id, &credentials.token);
        options.set_clean_session(true);
        options.set_max_packet_size(4096, 4096);
        options.set_keep_alive(Duration::from_secs(5));
        let (client, mut events) = AsyncClient::new(options, 64);
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if let Event::Incoming(Packet::ConnAck(ack)) = events.poll().await? {
                    ensure!(
                        ack.code == rumqttc::ConnectReturnCode::Success,
                        "connection refused"
                    );
                    return Ok::<_, anyhow::Error>(());
                }
            }
        })
        .await??;
        Ok(Self::Tcp {
            client,
            events: TcpEvents::new(events),
            role,
            pending: VecDeque::new(),
        })
    }
    pub async fn subscribe(&mut self, topic: &str) -> Result<()> {
        match self {
            Self::Local(link) => link.subscribe_ready(topic).await,
            Self::Tcp {
                client,
                events,
                role,
                pending,
            } => {
                ensure!(role.permits(topic, false), "scope refused");
                client.try_subscribe(topic, QoS::AtMostOnce)?;
                tokio::time::timeout(Duration::from_secs(2), async {
                    loop {
                        match events.poll().await? {
                            Event::Incoming(Packet::SubAck(ack)) => {
                                ensure!(
                                    ack.return_codes.iter().all(|code| matches!(
                                        code,
                                        rumqttc::SubscribeReasonCode::Success(_)
                                    )),
                                    "subscription refused"
                                );
                                return Ok::<_, anyhow::Error>(());
                            }
                            Event::Incoming(Packet::Publish(p)) => {
                                ensure!(
                                    pending.len() < 64 && !p.retain && p.payload.len() <= 4096,
                                    "bootstrap rupture"
                                );
                                pending.push_back(Message {
                                    topic: p.topic,
                                    body: p.payload.to_vec(),
                                });
                            }
                            _ => {}
                        }
                    }
                })
                .await?
            }
        }
    }
    pub fn publish(&self, topic: &str, bytes: &[u8]) -> Result<()> {
        ensure!(bytes.len() <= 4096, "frame bound");
        match self {
            Self::Local(link) => link.publisher().publish(topic, bytes, false),
            Self::Tcp { client, role, .. } => {
                ensure!(role.permits(topic, true), "scope refused");
                client.try_publish(topic, QoS::AtMostOnce, false, bytes)?;
                Ok(())
            }
        }
    }
    pub fn admit(&self, topic: &str, bytes: &[u8]) -> Publication {
        self.publisher().admit(topic, bytes)
    }
    pub async fn recv(&mut self) -> Result<Message> {
        match self {
            Self::Local(link) => link.recv().await,
            Self::Tcp {
                events, pending, ..
            } => {
                if let Some(message) = pending.pop_front() {
                    return Ok(message);
                }
                loop {
                    if let Event::Incoming(Packet::Publish(p)) = events.poll().await? {
                        ensure!(
                            !p.retain && !p.dup && p.payload.len() <= 4096,
                            "replayed/oversize frame refused"
                        );
                        return Ok(Message {
                            topic: p.topic,
                            body: p.payload.to_vec(),
                        });
                    }
                }
            }
        }
    }
    pub async fn flush_disconnect(&mut self) -> Result<()> {
        if let Self::Tcp { client, events, .. } = self {
            // A second poll after an I/O failure reconnects rumqttc and can
            // drain old commands. Cleanup must only close the existing socket.
            ensure!(
                events.connected(),
                "failed MQTT link cannot reconnect during cleanup"
            );
            client.try_disconnect()?;
            tokio::time::timeout(Duration::from_secs(1), async {
                loop {
                    match events.poll().await {
                        Ok(Event::Outgoing(rumqttc::Outgoing::Disconnect)) => return Ok(()),
                        Err(error) => return Err(anyhow!(error)),
                        _ => {}
                    }
                }
            })
            .await??;
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub enum LinkPublisher {
    Local(moli_courtier::Publisher),
    Tcp {
        client: AsyncClient,
        role: Role,
        closed: CancellationToken,
    },
}
impl LinkPublisher {
    pub fn admit(&self, topic: &str, bytes: &[u8]) -> Publication {
        match self {
            Self::Local(tx) => tx.admit(topic, bytes, false),
            Self::Tcp {
                client,
                role,
                closed,
            } => {
                if closed.is_cancelled() {
                    return Publication::Closed;
                }
                if bytes.len() > 4096
                    || !role.permits(topic, true)
                    || !rumqttc::mqttbytes::valid_topic(topic)
                {
                    return Publication::Refused;
                }
                match client.try_publish(topic, QoS::AtMostOnce, false, bytes) {
                    Ok(()) => Publication::Admitted,
                    Err(_) if closed.is_cancelled() => Publication::Closed,
                    // ClientError erases Full/Disconnected. TcpEvents owns the
                    // receiver lifetime and marks terminal state before drop.
                    Err(_) => Publication::Refused,
                }
            }
        }
    }
    pub fn publish(&self, topic: &str, bytes: &[u8]) -> Result<()> {
        ensure!(bytes.len() <= 4096, "frame bound");
        match self {
            Self::Local(tx) => tx.publish(topic, bytes, false),
            Self::Tcp { client, role, .. } => {
                ensure!(role.permits(topic, true), "scope refused");
                client.try_publish(topic, QoS::AtMostOnce, false, bytes)?;
                Ok(())
            }
        }
    }
}
impl ModuleLink {
    pub fn publisher(&self) -> LinkPublisher {
        match self {
            Self::Local(link) => LinkPublisher::Local(link.publisher()),
            Self::Tcp {
                client,
                role,
                events,
                ..
            } => LinkPublisher::Tcp {
                client: client.clone(),
                role: role.clone(),
                closed: events.closed.clone(),
            },
        }
    }
}

// EventLoop::poll may remove a request before awaiting the socket flush. Keep
// that exact future across the caller's select branches, rather than dropping
// an in-flight handoff every time an actor timer or local event wins.
type SocketPoll = Pin<
    Box<
        dyn Future<
                Output = (
                    Box<EventLoop>,
                    std::result::Result<Event, rumqttc::ConnectionError>,
                ),
            > + Send,
    >,
>;
pub struct TcpEvents {
    idle: Option<Box<EventLoop>>,
    polling: Option<SocketPoll>,
    failed: bool,
    closed: CancellationToken,
}
impl std::fmt::Debug for TcpEvents {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TcpEvents")
            .field("polling", &self.polling.is_some())
            .field("failed", &self.failed)
            .finish_non_exhaustive()
    }
}
impl TcpEvents {
    fn new(events: EventLoop) -> Self {
        Self {
            idle: Some(Box::new(events)),
            polling: None,
            failed: false,
            closed: CancellationToken::new(),
        }
    }
    fn connected(&self) -> bool {
        !self.failed
            && (self.polling.is_some()
                || self
                    .idle
                    .as_ref()
                    .is_some_and(|events| events.network.is_some()))
    }
    pub async fn poll(&mut self) -> Result<Event> {
        ensure!(!self.failed, "failed MQTT link cannot reconnect");
        if self.polling.is_none() {
            let mut events = self
                .idle
                .take()
                .ok_or_else(|| anyhow!("missing MQTT poll owner"))?;
            self.polling = Some(Box::pin(async move {
                let result = events.poll().await;
                (events, result)
            }));
        }
        let (events, result) = self
            .polling
            .as_mut()
            .ok_or_else(|| anyhow!("missing MQTT poll"))?
            .await;
        self.polling = None;
        self.idle = Some(events);
        self.failed = result.is_err();
        if self.failed {
            self.closed.cancel();
        }
        result.map_err(Into::into)
    }
}
impl Drop for TcpEvents {
    fn drop(&mut self) {
        self.closed.cancel();
    }
}

#[cfg(test)]
#[path = "link_tests.rs"]
mod tests;
