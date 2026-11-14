use super::*;
use crate::{CommandPermit, HubOptions};
use moli_core::Origin;
use moli_courtier::{Credentials, MqttBus, Peer, Role};
use moli_modules::{ModuleContext, plan::Mode, wire::nonce};
use std::time::Duration;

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
                tokio::select! {biased;
                    ()=interrupted.cancelled()=>return link.flush_disconnect().await,
                    packet=link.recv()=>if sender.send(packet?).await.is_err(){return Ok(());},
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
    fn publish(&self, topic: &str, body: &[u8]) -> Result<()> {
        self.publisher.publish(topic, body)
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
struct Rig {
    hub: Hub,
    bus: MqttBus,
    gateway: Gateway,
    source: Option<Source>,
    system: ModuleLink,
    module: ModuleContext,
    stop: CancellationToken,
    actor: JoinHandle<Result<()>>,
    server: Option<JoinHandle<Result<()>>>,
    remote: Option<(u16, Credentials, Role)>,
    controls: std::collections::VecDeque<Frame>,
}
impl Rig {
    async fn new(mode: Mode) -> Self {
        let mut rig = Self::unseeded(mode).await;
        rig.seed().await;
        rig
    }
    async fn unseeded(mode: Mode) -> Self {
        Self::with_kind(mode, "ariston").await
    }
    async fn with_kind(mode: Mode, kind: &str) -> Self {
        let bus = MqttBus::start().unwrap();
        let stop = CancellationToken::new();
        let hub = Hub::new(HubOptions {
            guard: crate::guard::GuardPolicy {
                protect_unassigned: false,
                ..Default::default()
            },
            ..Default::default()
        })
        .unwrap();
        let spec = Module {
            id: "fixture_one".into(),
            kind: kind.into(),
            enabled: true,
            source_ref: "synthetic_one".into(),
        };
        let role = Role::Module {
            ids: if mode == Mode::Grouped {
                vec!["fixture_one".into(), "fixture_two".into()]
            } else {
                vec!["fixture_one".into()]
            },
        };
        let mut server = None;
        let mut remote = None;
        let (link, mut source) = if mode == Mode::Merged {
            (
                ModuleLink::Local(bus.link(Role::Hub).unwrap()),
                ModuleLink::Local(bus.link(role).unwrap()),
            )
        } else {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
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
                stop.clone(),
            )));
            remote = Some((port, host.clone(), role.clone()));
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
        let module = ModuleContext::new(spec.clone(), nonce().unwrap()).unwrap();
        let mut system = ModuleLink::Local(
            bus.link(Role::Observer {
                session: "$observer_31".into(),
                modules: vec!["fixture_one".into()],
            })
            .unwrap(),
        );
        system.subscribe("moli/v1/sys/$hub").await.unwrap();
        let (gateway, actor) = HubMqtt::start(hub.clone(), link, vec![spec], stop.clone())
            .await
            .unwrap();
        Self {
            hub,
            bus,
            gateway,
            source: Some(Source::new(source)),
            system,
            module,
            stop,
            actor,
            server,
            remote,
            controls: std::collections::VecDeque::new(),
        }
    }
    async fn send(&mut self, frame: Frame) {
        let source = self.source.as_mut().unwrap();
        source
            .publish(&topic("in", "fixture_one"), &frame.encode().unwrap())
            .unwrap();
        // A continuously owned reader drives TCP writes without cancelling
        // EventLoop::poll merely to check whether a control packet is ready.
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    async fn seed(&mut self) {
        for frame in self.module.declarations().unwrap() {
            self.send(frame).await;
        }
        for frame in self.module.observations(0).await.unwrap() {
            self.send(frame).await;
        }
        self.wait_active(true).await;
    }
    async fn wait_active(&self, active: bool) {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if self
                    .gateway
                    .owners()
                    .first()
                    .is_some_and(|owner| owner.available == active)
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        })
        .await
        .expect("owner state transition");
    }
    async fn control(&mut self) -> Frame {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                let frame = if let Some(frame) = self.controls.pop_front() {
                    frame
                } else {
                    let packet = self.source.as_mut().unwrap().recv().await.unwrap();
                    Frame::decode(&packet.body).unwrap()
                };
                if matches!(frame, Frame::Resync { .. }) {
                    return frame;
                }
            }
        })
        .await
        .expect("resync request")
    }
    async fn repair(&mut self) {
        let Frame::Resync {
            id,
            describe,
            expires_ms,
            ..
        } = self.control().await
        else {
            unreachable!()
        };
        for frame in self
            .module
            .resynchronize(id, describe, expires_ms)
            .await
            .unwrap()
        {
            self.send(frame).await;
        }
        self.wait_active(true).await;
    }
    async fn restart_without_description(&mut self) {
        self.send(Frame::Lost {
            v: 1,
            module: "fixture_one".into(),
            generation: self.module.generation.clone(),
        })
        .await;
        self.wait_active(false).await;
        let mut old = self.source.take().unwrap();
        let _ = old.flush_disconnect().await;
        drop(old);
        tokio::time::sleep(Duration::from_millis(100)).await;
        let mut source = if let Some((port, credentials, role)) = &self.remote {
            ModuleLink::remote(*port, credentials, role.clone())
                .await
                .unwrap()
        } else {
            ModuleLink::Local(
                self.bus
                    .link(Role::Module {
                        ids: vec!["fixture_one".into()],
                    })
                    .unwrap(),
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
        self.source = Some(Source::new(source));
        self.controls.clear();
        self.module = ModuleContext::new(self.module.spec.clone(), nonce().unwrap()).unwrap();
    }
    async fn close(mut self) {
        self.stop.cancel();
        if let Some(mut source) = self.source.take() {
            let _ = source.flush_disconnect().await;
        }
        let _ = self.actor.await.unwrap();
        if let Some(server) = self.server {
            server.await.unwrap().unwrap();
        }
        self.bus.stop().unwrap();
    }
}

#[tokio::test]
async fn injected_sequence_gap_resynchronizes_in_each_topology() {
    for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
        let mut rig = Rig::new(mode).await;
        let generation = rig.module.generation.clone();
        let mut observations = rig.module.observations(0).await.unwrap().into_iter();
        observations.next(); // one admitted source sequence is lost in transport
        for frame in observations {
            rig.send(frame).await;
        }
        rig.wait_active(false).await;
        rig.repair().await;
        assert_eq!(
            rig.gateway.owners()[0].generation.as_deref(),
            Some(generation.as_str())
        );
        assert!(rig.gateway.enabled());
        rig.close().await;
    }
}

#[tokio::test]
async fn missing_last_observation_is_detected_by_seen_in_each_topology() {
    for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
        let mut rig = Rig::new(mode).await;
        let mut observations = rig.module.observations(0).await.unwrap();
        // Drop the final numbered frame while retaining the unnumbered witness.
        let last = observations
            .iter()
            .rposition(|f| matches!(f, Frame::Observe { .. }))
            .unwrap();
        observations.remove(last);
        for frame in observations {
            rig.send(frame).await;
        }
        rig.send(rig.module.seen()).await;
        rig.wait_active(false).await;
        rig.repair().await;
        rig.close().await;
    }
}

#[tokio::test]
async fn unanswered_resync_has_three_attempts_then_visible_failure() {
    let mut rig = Rig::new(Mode::Merged).await;
    let _ = rig.module.observations(0).await.unwrap();
    let witness = rig.module.seen();
    rig.send(witness).await;
    let mut ids = std::collections::BTreeSet::new();
    for _ in 0..3 {
        let Frame::Resync { id, .. } = rig.control().await else {
            unreachable!()
        };
        assert!(ids.insert(id));
    }
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if rig
                .gateway
                .owners()
                .iter()
                .any(|owner| owner.state == "perdu")
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert!(
        rig.hub
            .snapshot()
            .devices
            .iter()
            .all(|device| device.online == Some(false))
    );
    assert!(
        tokio::time::timeout(
            Duration::from_millis(100),
            rig.source.as_mut().unwrap().recv()
        )
        .await
        .is_err()
    );
    assert!(rig.gateway.enabled());
    rig.close().await;
}

#[tokio::test]
async fn a_burst_beyond_the_channel_recovers_or_fails_visibly_in_each_topology() {
    for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
        let mut rig = Rig::new(mode).await;
        let mut frames = Vec::new();
        for _ in 0..64 {
            frames.extend(rig.module.observations(0).await.unwrap());
        }
        assert!(frames.len() > moli_courtier::CAPACITY);
        let mut refused = 0;
        // Deliberately do not poll the producer/consumer actors during burst.
        for frame in frames {
            if rig
                .source
                .as_ref()
                .unwrap()
                .publish(&topic("in", "fixture_one"), &frame.encode().unwrap())
                .is_err()
            {
                refused += 1;
            }
        }
        // Drain admitted TCP publications and retain controls before the witness.
        for _ in 0..4 {
            if let Ok(packet) = tokio::time::timeout(
                Duration::from_millis(20),
                rig.source.as_mut().unwrap().recv(),
            )
            .await
            {
                rig.controls
                    .push_back(Frame::decode(&packet.unwrap().body).unwrap());
            }
        }
        rig.send(rig.module.seen()).await;
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let owner = rig.gateway.owners().into_iter().next().unwrap();
                let Frame::Seen { sequence, .. } = rig.module.seen() else {
                    unreachable!()
                };
                if owner.state == "perdu" || (owner.available && owner.sequence == sequence) {
                    break;
                }
                let Ok(request) =
                    tokio::time::timeout(Duration::from_millis(20), rig.control()).await
                else {
                    continue;
                };
                let Frame::Resync {
                    id,
                    describe,
                    expires_ms,
                    ..
                } = request
                else {
                    unreachable!()
                };
                if moli_core::now_ms() < expires_ms {
                    for frame in rig
                        .module
                        .resynchronize(id, describe, expires_ms)
                        .await
                        .unwrap()
                    {
                        rig.send(frame).await;
                    }
                }
            }
        })
        .await
        .unwrap();
        assert!(
            rig.gateway.enabled(),
            "ordinary backpressure cannot stop V7"
        );
        assert!(rig.bus.healthy());
        if mode != Mode::Merged {
            assert!(refused > 0, "bounded TCP ingress must report refusal");
        }
        rig.close().await;
    }
}

#[tokio::test]
async fn an_in_flight_command_is_never_reemitted_after_a_host_restart() {
    for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
        let mut rig = Rig::new(mode).await;
        let session = rig
            .gateway
            .open(ObserverContext {
                origin: Origin::Ui,
                actor: "synthetic".into(),
                permit: CommandPermit::new(|_| true),
            })
            .unwrap();
        let point = PointId::new(&rig.module.description().unwrap().devices[0].id, "on");
        let request = Frame::Request {
            v: 1,
            epoch: session.epoch.clone(),
            id: "one_command".into(),
            point,
            value: Value::Bool(false),
            generation: rig.module.generation.clone(),
            catalogue: 1,
        };
        session
            .publish(&session.request_topic(), &request.encode().unwrap(), false)
            .unwrap();
        let packet =
            tokio::time::timeout(Duration::from_secs(2), rig.source.as_mut().unwrap().recv())
                .await
                .unwrap()
                .unwrap();
        let command = Frame::decode(&packet.body).unwrap();
        assert!(matches!(command, Frame::Command { .. }));
        // The old incarnation acquired it, but its result is lost with the host.
        rig.module.accept(command.clone()).await.unwrap();
        assert_eq!(rig.module.encoded, 1);
        rig.restart_without_description().await;
        rig.seed().await;
        assert!(
            rig.module.accept(command).await.is_err(),
            "old-generation commands stay fenced"
        );
        let observed = tokio::time::timeout(Duration::from_millis(250), async {
            loop {
                let packet = rig.source.as_mut().unwrap().recv().await.unwrap();
                if packet.topic.starts_with("moli/v1/cmd/") {
                    return packet;
                }
            }
        })
        .await;
        assert!(
            observed.is_err(),
            "no command is republished on the new connection"
        );
        assert_eq!(rig.module.encoded, 0);
        rig.close().await;
    }
}

#[tokio::test]
async fn a_refused_result_keeps_the_honest_deadline_and_never_replays_the_command() {
    use moli_modules::link::Publication;
    for kind in ["ariston", "synthetic"] {
        for mode in [Mode::Grouped, Mode::Isolated] {
            let mut rig = Rig::with_kind(mode, kind).await;
            rig.seed().await;
            let point = PointId::new(&rig.module.description().unwrap().devices[0].id, "on");
            let hub = rig.hub.clone();
            let command = tokio::spawn(async move {
                hub.command(&point, moli_core::Value::Bool(false), Origin::Ui, None)
                    .await
            });
            let packet =
                tokio::time::timeout(Duration::from_secs(2), rig.source.as_mut().unwrap().recv())
                    .await
                    .unwrap()
                    .unwrap();
            let request = Frame::decode(&packet.body).unwrap();
            assert!(matches!(request, Frame::Command { .. }));
            let reply = rig.module.accept(request).await.unwrap().unwrap();
            assert_eq!(rig.module.encoded, 1);
            let heartbeat = rig.module.seen().encode().unwrap();
            let publisher = &rig.source.as_ref().unwrap().publisher;
            for _ in 0..moli_courtier::CAPACITY {
                assert_eq!(
                    publisher.admit(&topic("in", "fixture_one"), &heartbeat),
                    Publication::Admitted
                );
            }
            assert_eq!(
                publisher.admit(&topic("res", "fixture_one"), &reply.encode().unwrap()),
                Publication::Refused
            );
            let result = command.await.unwrap();
            let honest = match result {
                Err(crate::CommandError::Timeout) => true,
                Err(crate::CommandError::Driver(message)) => {
                    message == moli_i18n::tr!("modules.uncertain_error")
                }
                _ => false,
            };
            let extra = tokio::time::timeout(Duration::from_millis(100), async {
                loop {
                    let packet = rig.source.as_mut().unwrap().recv().await.unwrap();
                    if matches!(
                        Frame::decode(&packet.body).unwrap(),
                        Frame::Command { .. } | Frame::Resync { .. }
                    ) {
                        return packet;
                    }
                }
            })
            .await;
            let available = rig.gateway.owners()[0].available;
            rig.close().await;
            assert!(
                honest,
                "an unreceived result must not manufacture success or not-sent"
            );
            assert!(
                extra.is_err(),
                "output loss must neither replay the order nor repair the source"
            );
            assert!(available);
        }
    }
}

#[tokio::test]
async fn incomplete_description_is_redescribed_in_the_same_generation() {
    for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
        let mut rig = Rig::unseeded(mode).await;
        let cold = serde_json::to_vec(&rig.module.description().unwrap()).unwrap();
        let generation = rig.module.generation.clone();
        // Lose the final part, including for a small one-part real description.
        rig.send(Frame::Describe {
            v: 1,
            module: "fixture_one".into(),
            generation: generation.clone(),
            catalogue: 1,
            index: 0,
            total: 2,
            bytes: cold[..cold.len() / 2].to_vec(),
        })
        .await;
        let Frame::Resync {
            id,
            describe,
            expires_ms,
            ..
        } = rig.control().await
        else {
            unreachable!()
        };
        assert!(describe);
        for frame in rig
            .module
            .resynchronize(id, describe, expires_ms)
            .await
            .unwrap()
        {
            rig.send(frame).await;
        }
        rig.wait_active(true).await;
        assert_eq!(
            rig.gateway.owners()[0].generation.as_deref(),
            Some(generation.as_str())
        );
        rig.close().await;
    }
}

#[tokio::test]
async fn hub_start_and_periodic_witness_carry_epoch_and_last_published_ranks() {
    let mut rig = Rig::new(Mode::Merged).await;
    let first = tokio::time::timeout(Duration::from_secs(2), rig.system.recv())
        .await
        .unwrap()
        .unwrap();
    let start: serde_json::Value = serde_json::from_slice(&first.body).unwrap();
    assert_eq!(start["kind"], "start");
    assert_eq!(start["rank"], 1);
    assert_eq!(start["hub_epoch"].as_str().unwrap().len(), 32);
    let mut keepalive = tokio::time::interval(Duration::from_secs(1));
    let beat = tokio::time::timeout(Duration::from_secs(12), async {
        loop { tokio::select! {
            _ = keepalive.tick() => rig.source.as_ref().unwrap().publish(&topic("in","fixture_one"), &rig.module.seen().encode().unwrap()).unwrap(),
            packet = rig.system.recv() => {
                let value: serde_json::Value = serde_json::from_slice(&packet.unwrap().body).unwrap();
                if value["kind"] == "beat" { break value; }
            }
        }}
    }).await.unwrap();
    assert_eq!(beat["hub_epoch"], start["hub_epoch"]);
    assert!(beat["rank"].as_u64().unwrap() > 1);
    assert!(beat["ranks"]["fixture_one"].as_u64().unwrap() > 0);
    assert_eq!(beat["beat_ms"], 10000);
    assert_eq!(beat["timeout_ms"], 30000);
    rig.close().await;
}

#[tokio::test]
async fn a_new_incarnation_with_its_entire_declaration_lost_requests_redescription() {
    for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
        for restarted in [false, true] {
            let mut rig = if restarted {
                Rig::new(mode).await
            } else {
                Rig::unseeded(mode).await
            };
            if restarted {
                rig.restart_without_description().await;
            }
            let _ = rig.module.observations(0).await.unwrap();
            let generation = rig.module.generation.clone();
            // All declarations and numbered observations have been lost. The
            // first surviving packet is only the new incarnation's witness.
            rig.send(rig.module.seen()).await;
            let Frame::Resync {
                id,
                describe,
                expires_ms,
                generation: requested,
                ..
            } = rig.control().await
            else {
                unreachable!()
            };
            assert!(describe);
            assert_eq!(requested, generation);
            for frame in rig
                .module
                .resynchronize(id, describe, expires_ms)
                .await
                .unwrap()
            {
                rig.send(frame).await;
            }
            rig.wait_active(true).await;
            rig.close().await;
        }
    }
}

#[tokio::test]
async fn an_early_new_prefix_cannot_displace_a_live_owner_but_recovers_after_loss() {
    let mut rig = Rig::unseeded(Mode::Merged).await;
    let heartbeat_ms = moli_modules::health::MIN_HEARTBEAT_MS;
    let mut description = rig.module.description().unwrap();
    description.health.heartbeat_ms = heartbeat_ms;
    let bytes = serde_json::to_vec(&description).unwrap();
    let total = u16::try_from(bytes.len().div_ceil(moli_modules::wire::CHUNK)).unwrap();
    for (index, part) in bytes.chunks(moli_modules::wire::CHUNK).enumerate() {
        rig.send(Frame::Describe {
            v: 1,
            module: "fixture_one".into(),
            generation: rig.module.generation.clone(),
            catalogue: 1,
            index: u16::try_from(index).unwrap(),
            total,
            bytes: part.to_vec(),
        })
        .await;
    }
    for frame in rig.module.observations(0).await.unwrap() {
        rig.send(frame).await;
    }
    rig.wait_active(true).await;
    let previous = rig.module.generation.clone();
    let mut next = ModuleContext::new(rig.module.spec.clone(), nonce().unwrap()).unwrap();
    let _ = next.observations(0).await.unwrap();
    rig.send(next.seen()).await;
    assert_eq!(
        rig.gateway.owners()[0].generation.as_deref(),
        Some(previous.as_str())
    );
    assert!(rig.gateway.owners()[0].available);
    // This is the race where the old disconnect witness was lost and the new
    // host's declaration arrived before the old heartbeat lease expired.
    tokio::time::timeout(Duration::from_millis(heartbeat_ms * 3 + 1000), async {
        loop {
            if !rig.gateway.owners()[0].available {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    rig.module = next;
    rig.send(rig.module.seen()).await;
    rig.repair().await;
    assert_ne!(
        rig.gateway.owners()[0].generation.as_deref(),
        Some(previous.as_str())
    );
    rig.close().await;
}

#[tokio::test]
async fn continuous_occurrences_before_the_resync_response_do_not_consume_attempts() {
    for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
        for redescribe in [false, true] {
            continuous_occurrences_case(mode, redescribe).await;
        }
    }
}
async fn force_description(rig: &mut Rig, request: Frame) -> Frame {
    let Frame::Resync { id, .. } = request else {
        unreachable!()
    };
    rig.send(Frame::Synced {
        v: 1,
        module: "fixture_one".into(),
        generation: rig.module.generation.clone(),
        id,
        first: 0,
        last: 0,
    })
    .await;
    rig.control().await
}
async fn continuous_occurrences_case(mode: Mode, redescribe: bool) {
    let mut rig = Rig::with_kind(mode, "synthetic").await;
    rig.seed().await;
    let mut observer = rig
        .gateway
        .open(ObserverContext {
            origin: Origin::Ui,
            actor: "synthetic".into(),
            permit: CommandPermit::new(|_| true),
        })
        .unwrap();
    let mut expected = std::collections::BTreeSet::new();
    let mut frames = rig.module.observations(1).await.unwrap();
    frames.remove(0); // One real gap opens a single repair request.
    for frame in frames {
        if let Frame::Occur { sequence, .. } = &frame {
            expected.insert(*sequence);
        }
        rig.send(frame).await;
    }
    let request = rig.control().await;
    let request = if redescribe {
        force_description(&mut rig, request).await
    } else {
        request
    };
    let Frame::Resync {
        id,
        describe,
        expires_ms,
        ..
    } = request
    else {
        unreachable!()
    };
    // Keep the RPC unprocessed in the module while already-produced live
    // traffic continues. Its occurrences precede the eventual synced.first.
    for _ in 0..3 {
        for frame in rig.module.observations(1).await.unwrap() {
            if let Frame::Occur { sequence, .. } = &frame {
                expected.insert(*sequence);
            }
            rig.send(frame).await;
        }
    }
    for frame in rig
        .module
        .resynchronize(id, describe, expires_ms)
        .await
        .unwrap()
    {
        rig.send(frame).await;
    }
    rig.wait_active(true).await;
    assert!(
        rig.controls
            .iter()
            .all(|frame| !matches!(frame, Frame::Resync { .. })),
        "continuous traffic must not renew the request"
    );
    let mut counts = BTreeMap::new();
    tokio::time::timeout(Duration::from_secs(2), async {
        while counts.len() < expected.len() {
            let packet = observer.recv().await.unwrap();
            if packet.topic == topic("evt", "fixture_one") {
                let event: serde_json::Value = serde_json::from_slice(&packet.body).unwrap();
                let sequence = event["stamp"]["sequence"].as_u64().unwrap();
                if expected.contains(&sequence) {
                    *counts.entry(sequence).or_insert(0) += 1;
                }
            }
        }
    })
    .await
    .unwrap();
    assert!(counts.values().all(|count| *count == 1));
    rig.close().await;
}

#[tokio::test]
async fn occurrences_discarded_with_a_description_prefix_have_an_explicit_loss_witness() {
    for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
        let mut rig = Rig::with_kind(mode, "synthetic").await;
        let mut observer = rig
            .gateway
            .open(ObserverContext {
                origin: Origin::Ui,
                actor: "synthetic".into(),
                permit: CommandPermit::new(|_| true),
            })
            .unwrap();
        let mut frames = Vec::new();
        for _ in 0..3 {
            frames.extend(
                rig.module
                    .observations(0)
                    .await
                    .unwrap()
                    .into_iter()
                    .filter(|frame| matches!(frame, Frame::Observe { .. } | Frame::Occur { .. })),
            );
        }
        assert_eq!(frames.len(), 9);
        let lost: Vec<_> = frames
            .iter()
            .filter_map(|frame| {
                if let Frame::Occur { sequence, .. } = frame {
                    Some(*sequence)
                } else {
                    None
                }
            })
            .collect();
        // No description was delivered. The ninth numbered packet overflows
        // the eight-frame prefix reserve and opens a new description attempt.
        for frame in frames {
            rig.send(frame).await;
        }
        let witness = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let packet = observer.recv().await.unwrap();
                if packet.topic == topic("sys", "$hub") {
                    let value: serde_json::Value = serde_json::from_slice(&packet.body).unwrap();
                    if value["discontinuity"]["reason"] == "description_prefix" {
                        break value;
                    }
                }
            }
        })
        .await
        .expect("received occurrences cannot disappear silently");
        let range = &witness["discontinuity"];
        assert_eq!(range["generation"], rig.module.generation);
        assert!(
            lost.iter()
                .all(|sequence| range["first"].as_u64().unwrap() <= *sequence
                    && range["last"].as_u64().unwrap() >= *sequence)
        );
        // The witness is observed before repairing and reopening admission.
        assert!(!rig.gateway.owners()[0].available);
        rig.control().await; // Superseded initial request.
        let Frame::Resync {
            id,
            describe,
            expires_ms,
            ..
        } = rig.control().await
        else {
            unreachable!()
        };
        for frame in rig
            .module
            .resynchronize(id, describe, expires_ms)
            .await
            .unwrap()
        {
            rig.send(frame).await;
        }
        if !rig.gateway.owners()[0].available {
            rig.repair().await;
        }
        rig.wait_active(true).await;
        rig.close().await;
    }
}

#[tokio::test]
async fn an_occurrence_inside_the_announced_response_requires_a_new_attempt() {
    for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
        for redescribe in [false, true] {
            interleaved_occurrence_case(mode, redescribe).await;
        }
    }
}
async fn interleaved_occurrence_case(mode: Mode, redescribe: bool) {
    let mut rig = Rig::with_kind(mode, "synthetic").await;
    rig.seed().await;
    let mut initial = rig.module.observations(0).await.unwrap();
    initial.remove(0);
    for frame in initial {
        rig.send(frame).await;
    }
    let request = rig.control().await;
    let request = if redescribe {
        force_description(&mut rig, request).await
    } else {
        request
    };
    let Frame::Resync {
        id,
        describe,
        expires_ms,
        ..
    } = request
    else {
        unreachable!()
    };
    let mut reply = rig
        .module
        .resynchronize(id, describe, expires_ms)
        .await
        .unwrap();
    let mut synced = reply.pop().unwrap();
    while matches!(reply.first(), Some(Frame::Describe { .. })) {
        rig.send(reply.remove(0)).await;
    }
    let first = reply.remove(0);
    let Frame::Observe {
        sequence: first_sequence,
        ..
    } = &first
    else {
        unreachable!()
    };
    let first_sequence = *first_sequence;
    let occurrence = rig
        .module
        .observations(0)
        .await
        .unwrap()
        .into_iter()
        .find(|frame| matches!(frame, Frame::Occur { .. }))
        .unwrap();
    if redescribe {
        reply.insert(0, first);
    } else {
        rig.send(first).await;
    }
    for offset in 0..3 {
        let mut frame = occurrence.clone();
        let Frame::Occur { sequence, .. } = &mut frame else {
            unreachable!()
        };
        *sequence = first_sequence + offset + u64::from(!redescribe);
        rig.send(frame).await;
    }
    for mut frame in reply {
        let Frame::Observe { sequence, .. } = &mut frame else {
            unreachable!()
        };
        *sequence += 3;
        rig.send(frame).await;
    }
    let Frame::Synced { first, last, .. } = &mut synced else {
        unreachable!()
    };
    *last += 3;
    if redescribe {
        *first += 3;
    }
    rig.send(synced).await;
    assert!(!rig.gateway.owners()[0].available);
    rig.repair().await;
    rig.close().await;
}
