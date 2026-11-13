//! Public module renewal over the production memory/TCP links.
use super::*;
use moli_courtier::{Credentials, Peer, Role};
use moli_modules::{fixtures::synthetic::Synthetic, plan::Mode};
// Own the TCP reader for the whole test: checking for controls must never
// cancel an in-progress EventLoop::poll and then reuse that event loop.
struct Source {
    publisher: LinkPublisher,
    packets: tokio::sync::mpsc::Receiver<moli_courtier::Message>,
    stop: CancellationToken,
    worker: Option<JoinHandle<Result<()>>>,
}
impl Source {
    fn new(mut link: ModuleLink) -> Self {
        let publisher = link.publisher();
        let stop = CancellationToken::new();
        let interrupted = stop.clone();
        let (sender, packets) = tokio::sync::mpsc::channel(64);
        let worker = tokio::spawn(async move {
            loop {
                tokio::select! { biased;
                    () = interrupted.cancelled() => return link.flush_disconnect().await,
                    packet = link.recv() => {
                        if sender.send(packet?).await.is_err() { return Ok(()); }
                    }
                }
            }
        });
        Self {
            publisher,
            packets,
            stop,
            worker: Some(worker),
        }
    }
    fn publish(&self, topic: &str, bytes: &[u8]) -> Result<()> {
        self.publisher.publish(topic, bytes)
    }
    async fn recv(&mut self) -> Result<moli_courtier::Message> {
        self.packets
            .recv()
            .await
            .ok_or_else(|| anyhow::anyhow!("source reader closed"))
    }
    async fn flush_disconnect(&mut self) -> Result<()> {
        self.stop.cancel();
        if let Some(worker) = self.worker.take() {
            worker.await??;
        }
        Ok(())
    }
}
impl Drop for Source {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}
struct Kit {
    hub: Hub,
    bus: moli_courtier::MqttBus,
    gateway: Gateway,
    source: Source,
    module: ModuleContext,
    stop: CancellationToken,
    task: JoinHandle<Result<()>>,
    server: Option<JoinHandle<Result<()>>>,
    server_stop: CancellationToken,
}
fn initial_batch_ready(gateway: &Gateway, generation: &str, sequence: u64) -> bool {
    gateway.owners().first().is_some_and(|owner| {
        owner.available
            && owner.state == "actif"
            && owner.generation.as_deref() == Some(generation)
            && owner.sequence >= sequence
    })
}
impl Kit {
    async fn new(mode: Mode) -> Self {
        let bus = moli_courtier::MqttBus::start().unwrap();
        let stop = CancellationToken::new();
        let server_stop = CancellationToken::new();
        let role = Role::Module {
            ids: if mode == Mode::Grouped {
                vec!["fixture_one".into(), "fixture_two".into()]
            } else {
                vec!["fixture_one".into()]
            },
        };
        let mut server = None;
        let (link, mut source) = if mode == Mode::Merged {
            (
                ModuleLink::Local(bus.link(Role::Hub).unwrap()),
                ModuleLink::Local(bus.link(role).unwrap()),
            )
        } else {
            let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
                .await
                .unwrap();
            let port = listener.local_addr().unwrap().port();
            let core = Credentials {
                client_id: "core".into(),
                token: nonce().unwrap(),
            };
            let host = Credentials {
                client_id: "host".into(),
                token: nonce().unwrap(),
            };
            let peers = vec![
                Peer {
                    credentials: core.clone(),
                    role: Role::Hub,
                    generation: "core".into(),
                },
                Peer {
                    credentials: host.clone(),
                    role: role.clone(),
                    generation: "host".into(),
                },
            ];
            server = Some(tokio::spawn(moli_courtier::serve_tcp(
                listener,
                bus.clone(),
                peers,
                server_stop.clone(),
            )));
            (
                ModuleLink::remote(port, &core, Role::Hub).await.unwrap(),
                ModuleLink::remote(port, &host, role).await.unwrap(),
            )
        };
        source
            .subscribe(&topic("cmd", "fixture_one"))
            .await
            .unwrap();
        source
            .subscribe(&topic("control", "fixture_one"))
            .await
            .unwrap();
        let hub = Hub::new(HubOptions::default()).unwrap();
        let spec = Module {
            id: "fixture_one".into(),
            kind: "synthetic".into(),
            enabled: true,
            source_ref: "neutral".into(),
        };
        let module = ModuleContext::new(spec.clone(), nonce().unwrap()).unwrap();
        let (gateway, task) = HubMqtt::start(hub.clone(), link, vec![spec], stop.clone())
            .await
            .unwrap();
        let mut kit = Self {
            hub,
            bus,
            gateway,
            source: Source::new(source),
            module,
            stop,
            task,
            server,
            server_stop,
        };
        kit.send_all(kit.module.declarations().unwrap()).await;
        let frames = kit.module.observations(0).await.unwrap();
        kit.send_all(frames).await;
        let Frame::Seen { sequence, .. } = kit.module.seen() else {
            unreachable!()
        };
        tokio::time::timeout(Duration::from_secs(3), async {
            while !initial_batch_ready(&kit.gateway, &kit.module.generation, sequence) {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        kit
    }
    async fn send(&mut self, frame: Frame) {
        self.publish("in", frame).await;
    }
    async fn publish(&mut self, family: &str, frame: Frame) {
        self.source
            .publish(&topic(family, "fixture_one"), &frame.encode().unwrap())
            .unwrap();
        tokio::task::yield_now().await;
    }
    async fn send_all(&mut self, frames: Vec<Frame>) {
        for frame in frames {
            self.send(frame).await;
        }
    }
    async fn wait_state(&self, state: &str) {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if self
                    .gateway
                    .owners()
                    .first()
                    .is_some_and(|o| o.state == state)
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        })
        .await
        .unwrap();
    }
    async fn wait_generation(&self, generation: &str) {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if self
                    .gateway
                    .owners()
                    .first()
                    .is_some_and(|o| o.generation.as_deref() == Some(generation) && o.available)
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        })
        .await
        .unwrap();
    }
    fn point(&self, key: &str) -> PointId {
        PointId::new(&self.module.description().unwrap().devices[0].id, key)
    }
    fn session(&self, origin: Origin, permit: CommandPermit) -> ObserverSession {
        self.gateway
            .open(ObserverContext {
                origin,
                actor: "synthetic".into(),
                permit,
            })
            .unwrap()
    }
    fn request(&self, session: &ObserverSession, id: &str) -> Frame {
        Frame::Request {
            v: 1,
            epoch: session.epoch.clone(),
            id: id.into(),
            point: self.point("on"),
            value: Value::Bool(false),
            generation: self.module.generation.clone(),
            catalogue: 1,
        }
    }
    async fn close(mut self) {
        self.stop.cancel();
        let result = self.task.await;
        // Invalid-source cases may already have had their transport retired.
        let _ = self.source.flush_disconnect().await;
        self.server_stop.cancel();
        if let Some(server) = self.server {
            server.await.unwrap().unwrap();
        }
        self.bus.stop().unwrap();
        assert!(matches!(result, Ok(Ok(()))));
    }
}
#[tokio::test]
async fn initialization_waits_for_the_first_observation_batch() {
    let mut rig = Rig::unseeded(false).await;
    rig.declare().await;
    tokio::time::timeout(Duration::from_secs(3), async {
        while !rig
            .gateway
            .owners()
            .first()
            .is_some_and(|owner| owner.available)
        {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(rig.hub.state(&rig.point("on")).is_none());
    let frames = rig.module.observations(0).await.unwrap();
    let Frame::Seen { sequence, .. } = rig.module.seen() else {
        unreachable!()
    };
    assert!(sequence > 0);
    let ready_without_observations =
        initial_batch_ready(&rig.gateway, &rig.module.generation, sequence);
    for frame in frames {
        rig.source
            .publish(&topic("in", "fixture_one"), &frame.encode().unwrap())
            .unwrap();
        tokio::task::yield_now().await;
    }
    tokio::time::timeout(Duration::from_secs(3), async {
        while rig.gateway.owners()[0].sequence < sequence {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let ready_with_observations =
        initial_batch_ready(&rig.gateway, &rig.module.generation, sequence);
    let value_present = rig.hub.state(&rig.point("on")).is_some();
    rig.close().await;
    assert!(
        !ready_without_observations,
        "active description has no samples yet"
    );
    assert!(ready_with_observations && value_present);
}
#[tokio::test]
async fn graceful_add_absence_and_return_are_atomic_without_a_lost_generation() {
    for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
        let mut kit = Kit::new(mode).await;
        let old = kit.module.generation.clone();
        let old_point = kit.point("on");
        let value = kit.hub.state(&old_point).unwrap();
        let devices = (0..12)
            .map(|i| Synthetic::new("fixture_one").device(&format!("new_{i}")))
            .collect::<Vec<_>>();
        let frames = kit.module.replace_description(devices).unwrap();
        assert!(frames.len() > 2);
        let target = kit.module.generation.clone();
        for frame in frames[..frames.len() - 1].iter().cloned() {
            kit.send(frame).await;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert!(
            kit.hub
                .snapshot()
                .devices
                .iter()
                .all(|d| !d.device.id.as_str().contains(":new_"))
        );
        assert_eq!(
            kit.gateway.owners()[0].generation.as_deref(),
            Some(old.as_str())
        );
        assert_eq!(kit.hub.state(&old_point), Some(value.clone()));
        kit.send(frames.last().unwrap().clone()).await;
        kit.wait_generation(&target).await;
        let present = kit.hub.snapshot();
        assert_eq!(
            present
                .devices
                .iter()
                .filter(|d| d.device.id.as_str().contains(":new_"))
                .count(),
            12
        );
        assert_eq!(
            present
                .devices
                .iter()
                .find(|d| d.device.id.as_str() == "fixture_one:device")
                .unwrap()
                .online,
            Some(false)
        );
        assert_eq!(kit.hub.state(&old_point), Some(value));
        assert!(matches!(
            kit.hub
                .command(&old_point, Value::Bool(true), Origin::Ui, None)
                .await,
            Err(crate::CommandError::DriverUnavailable)
        ));
        kit.send(frames[0].clone()).await;
        assert_eq!(kit.gateway.owners()[0].state, "actif");
        let frames = kit
            .module
            .replace_description(vec![Synthetic::new("fixture_one").device("device")])
            .unwrap();
        let returned = kit.module.generation.clone();
        kit.send_all(frames).await;
        kit.wait_generation(&returned).await;
        let frames = kit.module.observations(0).await.unwrap();
        kit.send_all(frames).await;
        assert_eq!(kit.gateway.owners()[0].state, "actif");
        assert_ne!(old, returned);
        kit.close().await;
    }
}
#[tokio::test]
async fn invalid_or_expired_candidate_keeps_the_last_complete_model() {
    for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
        for corrupt in [false, true] {
            let mut kit = Kit::new(mode).await;
            let old = kit.module.generation.clone();
            let frames = kit
                .module
                .replace_description(vec![Synthetic::new("fixture_one").device("new")])
                .unwrap();
            kit.send(frames[0].clone()).await;
            if corrupt {
                let mut frame = frames[1].clone();
                if let Frame::Describe { bytes, .. } = &mut frame {
                    *bytes = b"not json".to_vec();
                }
                kit.send(frame).await;
            }
            kit.wait_state("perdu").await;
            assert_eq!(
                kit.gateway.owners()[0].generation.as_deref(),
                Some(old.as_str())
            );
            assert_eq!(kit.hub.snapshot().devices.len(), 1);
            assert!(
                kit.hub
                    .snapshot()
                    .devices
                    .iter()
                    .all(|d| d.device.id.as_str() == "fixture_one:device")
            );
            kit.close().await;
        }
    }
}
#[tokio::test]
async fn candidate_lost_and_interleaved_occurrence_are_explicit_failures() {
    for occurrence in [false, true] {
        let mut kit = Kit::new(Mode::Merged).await;
        let mut observer = kit.session(Origin::Ui, CommandPermit::new(|_| true));
        let frames = kit
            .module
            .replace_description(vec![Synthetic::new("fixture_one").device("new")])
            .unwrap();
        kit.send(frames[0].clone()).await;
        let frame = if occurrence {
            Frame::Occur {
                v: 1,
                module: "fixture_one".into(),
                generation: kit.module.generation.clone(),
                catalogue: 2,
                sequence: 1,
                point: PointId::from("fixture_one:new/press"),
                value: Value::Null,
                source_ms: moli_core::now_ms(),
            }
        } else {
            Frame::Lost {
                v: 1,
                module: "fixture_one".into(),
                generation: kit.module.generation.clone(),
            }
        };
        kit.send(frame).await;
        kit.wait_state("perdu").await;
        if occurrence {
            let notice = tokio::time::timeout(Duration::from_secs(2), async {
                loop {
                    let message = observer.recv().await.unwrap();
                    if message.topic == "moli/v1/sys/$hub" {
                        let value: serde_json::Value =
                            serde_json::from_slice(&message.body).unwrap();
                        if value["discontinuity"].is_object() {
                            break value;
                        }
                    }
                }
            })
            .await
            .unwrap();
            assert_eq!(notice["discontinuity"]["reason"], "catalogue_transition");
        }
        kit.close().await;
    }
}

#[tokio::test]
async fn old_emission_result_is_kept_after_renewal_and_old_lost_cannot_close_the_new_owner() {
    for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
        let mut kit = Kit::new(mode).await;
        let old = kit.module.generation.clone();
        let mut observer = kit.session(Origin::Ui, CommandPermit::new(|_| true));
        let request = kit.request(&observer, "old_emission");
        observer
            .publish(&observer.request_topic(), &request.encode().unwrap(), false)
            .unwrap();
        let packet = tokio::time::timeout(Duration::from_secs(2), kit.source.recv())
            .await
            .unwrap()
            .unwrap();
        let Frame::Command { id, .. } = Frame::decode(&packet.body).unwrap() else {
            panic!("expected command");
        };
        let frames = kit
            .module
            .replace_description(vec![Synthetic::new("fixture_one").device("new")])
            .unwrap();
        let current = kit.module.generation.clone();
        kit.send_all(frames).await;
        kit.wait_generation(&current).await;
        kit.publish(
            "res",
            Frame::Result {
                v: 1,
                module: "fixture_one".into(),
                generation: old.clone(),
                id,
                status: Issue::Confirmed,
            },
        )
        .await;
        assert_eq!(
            reply(&mut observer, "old_emission").await["status"],
            "confirme"
        );
        kit.send(Frame::Lost {
            v: 1,
            module: "fixture_one".into(),
            generation: old,
        })
        .await;
        assert_eq!(
            kit.gateway.owners()[0].generation.as_deref(),
            Some(current.as_str())
        );
        assert_eq!(kit.gateway.owners()[0].state, "actif");
        kit.close().await;
    }
}
