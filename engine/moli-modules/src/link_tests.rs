use super::*;
use moli_courtier::{MqttBus, Peer};
use std::collections::BTreeSet;
use tokio_util::sync::CancellationToken;

struct Network {
    bus: MqttBus,
    hub: ModuleLink,
    source: Link,
    stop: CancellationToken,
    server: tokio::task::JoinHandle<Result<()>>,
    port: u16,
    credentials: Credentials,
}
impl Network {
    async fn new() -> Self {
        let bus = MqttBus::start().unwrap();
        let mut source = bus
            .link(Role::Module {
                ids: vec!["fixture".into()],
            })
            .unwrap();
        source.subscribe_ready("moli/v1/cmd/fixture").await.unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let credentials = Credentials {
            client_id: "fixture_hub".into(),
            token: crate::wire::nonce().unwrap(),
        };
        let peers = vec![Peer {
            credentials: credentials.clone(),
            role: Role::Hub,
            generation: "test".into(),
        }];
        let stop = CancellationToken::new();
        let server = tokio::spawn(moli_courtier::serve_tcp(
            listener,
            bus.clone(),
            peers,
            stop.clone(),
        ));
        let mut hub = ModuleLink::remote(port, &credentials, Role::Hub)
            .await
            .unwrap();
        hub.subscribe("moli/v1/in/+").await.unwrap();
        hub.subscribe("moli/v1/val/+").await.unwrap();
        Self {
            bus,
            hub,
            source,
            stop,
            server,
            port,
            credentials,
        }
    }
    async fn reopen(&mut self) {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, self.port))
            .await
            .unwrap();
        self.stop = CancellationToken::new();
        let peers = vec![Peer {
            credentials: self.credentials.clone(),
            role: Role::Hub,
            generation: "reopened".into(),
        }];
        self.server = tokio::spawn(moli_courtier::serve_tcp(
            listener,
            self.bus.clone(),
            peers,
            self.stop.clone(),
        ));
    }
    async fn close(self) {
        self.stop.cancel();
        self.server.await.unwrap().unwrap();
        drop(self.source);
        drop(self.hub);
        self.bus.stop().unwrap();
    }
}

#[tokio::test]
async fn tcp_duplex_survives_timer_preemption_and_concurrent_publishers() {
    let mut network = Network::new().await;
    let official = network.hub.publisher();
    let native = network.source.publisher();
    let writer = tokio::spawn(async move {
        for sequence in 0_u32..128 {
            let bytes = sequence.to_be_bytes();
            official.publish("moli/v1/val/fixture", &bytes).unwrap();
            official.publish("moli/v1/cmd/fixture", &bytes).unwrap();
            native.publish("moli/v1/in/fixture", &bytes, false).unwrap();
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    });
    let mut inputs = BTreeSet::new();
    let mut echoes = BTreeSet::new();
    let mut commands = BTreeSet::new();
    let mut timer = tokio::time::interval(Duration::from_micros(100));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut preemptions = 0;
    tokio::time::timeout(Duration::from_secs(5), async {
        while inputs.len() < 128 || echoes.len() < 128 || commands.len() < 128 {
            tokio::select! {
                _=timer.tick()=>preemptions+=1,
                packet=network.hub.recv()=>{
                    let packet=packet.unwrap();
                    let sequence=u32::from_be_bytes(packet.body.try_into().unwrap());
                    let set=match packet.topic.as_str() {
                        "moli/v1/in/fixture"=>&mut inputs,
                        "moli/v1/val/fixture"=>&mut echoes,
                        _=>panic!("unexpected hub topic"),
                    };
                    assert!(set.insert(sequence), "duplicate publication");
                },
                packet=network.source.recv()=>{
                    let packet=packet.unwrap();
                    assert_eq!(packet.topic,"moli/v1/cmd/fixture");
                    assert!(commands.insert(u32::from_be_bytes(packet.body.try_into().unwrap())));
                },
            }
        }
    })
    .await
    .unwrap();
    writer.await.unwrap();
    assert!(preemptions > 64);
    network.hub.flush_disconnect().await.unwrap();
    network.close().await;
}

#[tokio::test]
async fn failed_tcp_link_is_terminal_for_receive_and_cleanup() {
    let mut network = Network::new().await;
    network.stop.cancel();
    (&mut network.server).await.unwrap().unwrap();
    network
        .hub
        .publish("moli/v1/cmd/fixture", b"retired_command")
        .unwrap();
    tokio::time::timeout(Duration::from_secs(2), network.hub.recv())
        .await
        .unwrap()
        .unwrap_err();
    network.reopen().await;
    let error = network.hub.recv().await.unwrap_err();
    assert!(error.to_string().contains("cannot reconnect"));
    assert!(network.hub.flush_disconnect().await.is_err());
    assert!(
        tokio::time::timeout(Duration::from_millis(100), network.source.recv())
            .await
            .is_err(),
        "cleanup replayed an old command after broker reopening"
    );
    network.close().await;
}

#[tokio::test]
async fn tcp_admission_distinguishes_a_full_channel_from_a_terminal_poll_owner() {
    let mut network = Network::new().await;
    let publisher = network.hub.publisher();
    for _ in 0..moli_courtier::CAPACITY {
        assert_eq!(
            publisher.admit("moli/v1/val/fixture", b"queued"),
            Publication::Admitted
        );
    }
    assert_eq!(
        publisher.admit("moli/v1/val/fixture", b"refused"),
        Publication::Refused
    );
    assert!(network.bus.healthy());
    network.stop.cancel();
    tokio::time::timeout(Duration::from_secs(2), async {
        while network.hub.recv().await.is_ok() {}
    })
    .await
    .unwrap();
    assert_eq!(
        publisher.admit("moli/v1/val/fixture", b"closed"),
        Publication::Closed
    );
    network.close().await;
}

async fn packet(
    stream: &mut tokio::net::TcpStream,
    buffer: &mut bytes::BytesMut,
) -> rumqttc::Packet {
    use tokio::io::AsyncReadExt as _;
    loop {
        match rumqttc::Packet::read(buffer, 4096) {
            Ok(packet) => return packet,
            Err(rumqttc::mqttbytes::Error::InsufficientBytes(_)) => {
                assert!(stream.read_buf(buffer).await.unwrap() > 0);
            }
            Err(error) => panic!("invalid test packet: {error}"),
        }
    }
}

async fn slow_peer(
    listener: tokio::net::TcpListener,
    release: std::sync::Arc<tokio::sync::Notify>,
) -> BTreeSet<u32> {
    use tokio::io::AsyncWriteExt as _;
    let (mut stream, _) = listener.accept().await.unwrap();
    let mut buffer = bytes::BytesMut::new();
    assert!(matches!(
        packet(&mut stream, &mut buffer).await,
        Packet::Connect(_)
    ));
    let ack = rumqttc::mqttbytes::v4::ConnAck::new(rumqttc::ConnectReturnCode::Success, false);
    stream
        .write_all(&moli_courtier::tcp_encode(&Packet::ConnAck(ack)).unwrap())
        .await
        .unwrap();
    release.notified().await;
    let mut received = BTreeSet::new();
    loop {
        match packet(&mut stream, &mut buffer).await {
            Packet::Publish(publication) => {
                assert_eq!(publication.topic, "moli/v1/cmd/fixture");
                assert!(!publication.dup && !publication.retain);
                assert!(received.insert(u32::from_be_bytes(
                    publication.payload[..4].try_into().unwrap()
                )));
            }
            Packet::Disconnect => return received,
            other => panic!("unexpected test packet: {other:?}"),
        }
    }
}

#[tokio::test]
async fn tcp_preempted_socket_handoff_delivers_every_accepted_command_once() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let release = std::sync::Arc::new(tokio::sync::Notify::new());
    let server = tokio::spawn(slow_peer(listener, release.clone()));
    let credentials = Credentials {
        client_id: "slow_hub".into(),
        token: "synthetic_token".into(),
    };
    let mut link = ModuleLink::remote(port, &credentials, Role::Hub)
        .await
        .unwrap();
    let mut accepted = 0_u32;
    let mut blocked = 0;
    // The peer deliberately stops reading. Repeated full enqueues after a
    // polling turn prove socket pressure rather than the initial request burst.
    let due = tokio::time::Instant::now() + Duration::from_millis(250);
    while accepted < 4096 && blocked < 3 && tokio::time::Instant::now() < due {
        let mut body = vec![0; 3900];
        body[..4].copy_from_slice(&accepted.to_be_bytes());
        if link.publish("moli/v1/cmd/fixture", &body).is_ok() {
            accepted += 1;
            blocked = 0;
        } else {
            assert!(
                tokio::time::timeout(Duration::from_millis(1), link.recv())
                    .await
                    .is_err()
            );
            blocked += 1;
        }
    }
    assert!(accepted > 64);
    for _ in 0..8 {
        assert!(
            tokio::time::timeout(Duration::from_millis(1), link.recv())
                .await
                .is_err()
        );
    }
    release.notify_one();
    assert!(
        tokio::time::timeout(Duration::from_millis(20), link.recv())
            .await
            .is_err()
    );
    link.flush_disconnect().await.unwrap();
    let received = tokio::time::timeout(Duration::from_secs(2), server)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        received.len(),
        usize::try_from(accepted).unwrap(),
        "a cancelled caller lost an accepted command"
    );
    assert_eq!(blocked, 3, "test did not reach socket backpressure");
    assert_eq!(
        received,
        (0..accepted).collect(),
        "a cancelled caller lost an accepted command"
    );
}
