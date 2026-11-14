//! A refused result is lost once; it must not terminate the host's main loop.
use super::*;
use crate::link::Publication;
use crate::wire::{Issue, nonce};
use moli_courtier::{Credentials, Link, MqttBus, Peer, Role};

struct Rig {
    source: ModuleLink,
    reader: Link,
    bus: MqttBus,
    stop: CancellationToken,
    worker: tokio::task::JoinHandle<Result<()>>,
}
impl Rig {
    async fn new() -> Self {
        let bus = MqttBus::start().unwrap();
        let mut reader = bus.link(Role::Hub).unwrap();
        reader.subscribe_ready("moli/v1/res/+").await.unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let credentials = Credentials {
            client_id: "result_source".into(),
            token: nonce().unwrap(),
        };
        let role = Role::Module {
            ids: vec!["one".into()],
        };
        let peers = vec![Peer {
            credentials: credentials.clone(),
            role: role.clone(),
            generation: "fixture".into(),
        }];
        let stop = CancellationToken::new();
        let worker = tokio::spawn(moli_courtier::serve_tcp(
            listener,
            bus.clone(),
            peers,
            stop.clone(),
        ));
        let source = ModuleLink::remote(port, &credentials, role).await.unwrap();
        Self {
            source,
            reader,
            bus,
            stop,
            worker,
        }
    }
    async fn sent(&mut self, count: usize) {
        let ModuleLink::Tcp { events, .. } = &mut self.source else {
            unreachable!()
        };
        tokio::time::timeout(Duration::from_secs(2), async {
            for _ in 0..count {
                while !matches!(
                    events.poll().await.unwrap(),
                    rumqttc::Event::Outgoing(rumqttc::Outgoing::Publish(_))
                ) {}
            }
        })
        .await
        .unwrap();
    }
    async fn close(mut self) {
        self.source.flush_disconnect().await.unwrap();
        self.stop.cancel();
        self.worker.await.unwrap().unwrap();
        drop(self.source);
        drop(self.reader);
        self.bus.stop().unwrap();
    }
}

#[tokio::test]
async fn a_refused_host_result_does_not_end_the_loop_or_reappear_when_capacity_returns() {
    for status in [Issue::Simulation, Issue::Refused] {
        let mut rig = Rig::new().await;
        let generation = nonce().unwrap();
        let heartbeat = Frame::Seen {
            v: 1,
            module: "one".into(),
            generation: generation.clone(),
            sequence: 0,
            points: vec![],
        }
        .encode()
        .unwrap();
        for _ in 0..moli_courtier::CAPACITY {
            assert_eq!(
                rig.source.admit(&topic("in", "one"), &heartbeat),
                Publication::Admitted
            );
        }
        let reply = Frame::Result {
            v: 1,
            module: "one".into(),
            generation: generation.clone(),
            id: "lost".into(),
            status,
        };
        let result = publish_result(&rig.source, "one", &reply);
        rig.sent(moli_courtier::CAPACITY).await;
        let next = Frame::Result {
            v: 1,
            module: "one".into(),
            generation,
            id: "new_work".into(),
            status,
        };
        publish_result(&rig.source, "one", &next).unwrap();
        rig.sent(1).await;
        let observed = tokio::time::timeout(Duration::from_secs(2), rig.reader.recv())
            .await
            .unwrap()
            .unwrap();
        let observed = Frame::decode(&observed.body).unwrap();
        let extra = tokio::time::timeout(Duration::from_millis(100), rig.reader.recv()).await;
        rig.close().await;
        assert!(
            result.is_ok(),
            "a non-admitted result is a loss, not a host failure"
        );
        assert!(matches!(observed,Frame::Result {id,..} if id=="new_work"));
        assert!(extra.is_err(), "the refused result must never be replayed");
    }
}
