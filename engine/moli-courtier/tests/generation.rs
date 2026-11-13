//! Exercises the authenticated TCP fence and its real disconnect witness.
use moli_courtier::{Credentials, Link, MqttBus, Peer, Role};
use rumqttc::{AsyncClient, Event, EventLoop, MqttOptions, Outgoing, Packet, QoS};
use serde_json::{Value, json};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
const NEXT: &str = "0123456789abcdef0123456789abcdef";

struct Rig {
    bus: MqttBus,
    reader: Link,
    client: AsyncClient,
    events: EventLoop,
    stop: CancellationToken,
    server: tokio::task::JoinHandle<anyhow::Result<()>>,
}
impl Rig {
    async fn new() -> Self {
        let bus = MqttBus::start().unwrap();
        let mut reader = bus.link(Role::Hub).unwrap();
        reader.subscribe_ready("moli/v1/in/+").await.unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let credentials = Credentials {
            client_id: "host".into(),
            token: "0123456789abcdef0123456789abcdef".into(),
        };
        let peer = Peer {
            credentials: credentials.clone(),
            role: Role::Module {
                ids: vec!["one".into()],
            },
            generation: "host".into(),
        };
        let stop = CancellationToken::new();
        let server = tokio::spawn(moli_courtier::serve_tcp(
            listener,
            bus.clone(),
            vec![peer],
            stop.clone(),
        ));
        let mut options = MqttOptions::new("host", "127.0.0.1", port);
        options.set_clean_session(true);
        options.set_credentials(&credentials.client_id, &credentials.token);
        let (client, mut events) = AsyncClient::new(options, 64);
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if matches!(
                    events.poll().await.unwrap(),
                    Event::Incoming(Packet::ConnAck(_))
                ) {
                    break;
                }
            }
        })
        .await
        .unwrap();
        let mut rig = Self {
            bus,
            reader,
            client,
            events,
            stop,
            server,
        };
        rig.send(json!({"v":1,"kind":"describe","module":"one","generation":"old","catalogue":1,"index":0,"total":1,"b64":"e30="})).await;
        rig.receive().await;
        rig
    }
    async fn send(&mut self, frame: Value) {
        self.client
            .try_publish(
                "moli/v1/in/one",
                QoS::AtMostOnce,
                false,
                serde_json::to_vec(&frame).unwrap(),
            )
            .unwrap();
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if matches!(
                    self.events.poll().await.unwrap(),
                    Event::Outgoing(Outgoing::Publish(_))
                ) {
                    break;
                }
            }
        })
        .await
        .unwrap();
    }
    async fn receive(&mut self) -> Value {
        let packet = tokio::time::timeout(Duration::from_secs(3), self.reader.recv())
            .await
            .unwrap()
            .unwrap();
        serde_json::from_slice(&packet.body).unwrap()
    }
    async fn replace(&mut self) {
        self.send(json!({"v":1,"kind":"replace","module":"one","generation":"old","next_generation":NEXT,"catalogue":2})).await;
        assert_eq!(self.receive().await["kind"], "replace");
    }
    async fn close(self) {
        self.stop.cancel();
        self.server.await.unwrap().unwrap();
        drop(self.reader);
        self.bus.stop().unwrap();
    }
}

#[tokio::test]
async fn a_complete_transition_fences_old_frames_without_displacing_the_new_owner() {
    let mut rig = Rig::new().await;
    rig.replace().await;
    rig.send(json!({"v":1,"kind":"describe","module":"one","generation":NEXT,"catalogue":2,"index":0,"total":1,"b64":"e30="})).await;
    assert_eq!(rig.receive().await["kind"], "describe");
    rig.send(json!({"v":1,"kind":"seen","module":"one","generation":"old","sequence":1}))
        .await;
    assert!(
        tokio::time::timeout(Duration::from_millis(100), rig.reader.recv())
            .await
            .is_err()
    );
    rig.send(json!({"v":1,"kind":"seen","module":"one","generation":NEXT,"sequence":1}))
        .await;
    let accepted = rig.receive().await;
    rig.close().await;
    assert_eq!(accepted["kind"], "seen");
    assert_eq!(accepted["generation"], NEXT);
}

#[tokio::test]
async fn a_missing_final_description_part_expires_and_lost_names_the_candidate() {
    let mut rig = Rig::new().await;
    rig.replace().await;
    rig.send(json!({"v":1,"kind":"describe","module":"one","generation":NEXT,"catalogue":2,"index":0,"total":2,"b64":"e30="})).await;
    rig.receive().await;
    let lost = rig.receive().await;
    rig.close().await;
    assert_eq!(lost["kind"], "lost");
    assert_eq!(lost["generation"], NEXT);
}

#[tokio::test]
async fn an_interleaved_occurrence_reaches_the_hub_before_the_candidate_is_lost() {
    let mut rig = Rig::new().await;
    rig.replace().await;
    rig.send(json!({"v":1,"kind":"occur","module":"one","generation":"old","catalogue":1,"sequence":1,"point":"one:device/button","value":"press","source_ms":0})).await;
    let occurrence = rig.receive().await;
    let lost = rig.receive().await;
    rig.close().await;
    assert_eq!(occurrence["kind"], "occur");
    assert_eq!(lost["kind"], "lost");
    assert_eq!(lost["generation"], NEXT);
}
