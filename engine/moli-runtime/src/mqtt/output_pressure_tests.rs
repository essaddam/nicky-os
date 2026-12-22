//! Output refusal is independent from source admission and live ownership.
use super::*;

#[tokio::test]
async fn a_refused_tail_occurrence_is_witnessed_without_replaying_the_occurrence() {
    let mut fixture = Fixture::new().await;
    let mut module = ModuleContext::new(fixture.spec.clone(), nonce().unwrap()).unwrap();
    for frame in module.declarations().unwrap() {
        fixture.apply(frame);
    }
    while fixture.actor.next_metadata().is_some() {
        fixture.actor.step_metadata().unwrap();
    }
    fixture
        .system
        .subscribe_ready(&topic("evt", "one"))
        .await
        .unwrap();
    let frames = module.observations(0).await.unwrap();
    let event = frames
        .iter()
        .find(|frame| matches!(frame, Frame::Occur { .. }))
        .unwrap()
        .clone();
    for frame in frames
        .into_iter()
        .filter(|frame| matches!(frame, Frame::Observe { .. }))
    {
        fixture.actor.packet(moli_courtier::Message {
            topic: topic("in", "one"),
            body: frame.encode().unwrap(),
        });
    }
    let before = fixture.actor.rank.load(Ordering::Acquire);
    let healthy = fixture.actor.publisher.clone();
    let pressure = Pressure::new(&fixture.bus).await;
    fixture.actor.publisher = pressure.publisher.clone();
    fixture.actor.packet(moli_courtier::Message {
        topic: topic("in", "one"),
        body: event.encode().unwrap(),
    });
    let dropped = fixture.actor.owners["one"]
        .last_rank
        .load(Ordering::Acquire);
    assert_eq!(dropped, before + 1);
    assert_eq!(fixture.actor.owners["one"].resync_attempts, 0);
    fixture.actor.publisher = healthy;
    fixture.actor.packet(moli_courtier::Message {
        topic: topic("in", "one"),
        body: module.seen().encode().unwrap(),
    });
    assert_eq!(
        fixture.actor.owners["one"]
            .last_rank
            .load(Ordering::Acquire),
        dropped,
        "heartbeat must not replay the event"
    );
    fixture.actor.system("beat").unwrap();
    let witness = tokio::time::timeout(Duration::from_secs(2), fixture.system.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(witness.topic, topic("sys", "$hub"));
    let witness: serde_json::Value = serde_json::from_slice(&witness.body).unwrap();
    assert_eq!(witness["ranks"]["one"], dropped);
    pressure.close().await;
    drop(fixture.actor);
    drop(fixture.system);
    drop(fixture.receiver);
    fixture.bus.stop().unwrap();
}

#[tokio::test]
async fn a_refused_command_is_not_enqueued_or_retried_and_the_endpoint_stops() {
    for kind in ["synthetic", "ariston"] {
        let mut fixture = Fixture::with_kind(kind).await;
        let module = ModuleContext::new(fixture.spec.clone(), nonce().unwrap()).unwrap();
        for frame in module.declarations().unwrap() {
            fixture.apply(frame);
        }
        let pressure = Pressure::new(&fixture.bus).await;
        let mut source = fixture
            .bus
            .link(Role::Module {
                ids: vec!["one".into()],
            })
            .unwrap();
        source.subscribe_ready(&topic("cmd", "one")).await.unwrap();
        let Fixture {
            actor,
            bus,
            system,
            receiver,
            spec,
        } = fixture;
        let owner = &actor.owners["one"];
        let endpoint = crate::mqtt::endpoint::Endpoint {
            hub: actor.hub.clone(),
            module: spec.id,
            generation: owner.generation.clone(),
            active: owner.active.clone(),
            catalogue: owner.catalogue.clone(),
            admission: owner.admission.clone(),
            rx: receiver,
            publisher: pressure.publisher.clone(),
            pending: actor.pending.clone(),
            routes: actor.gateway.routes.clone(),
            stop: actor.stop.clone(),
        };
        let worker = tokio::spawn(crate::mqtt::endpoint::run(endpoint));
        let point = PointId::new(&module.description().unwrap().devices[0].id, "on");
        let result = actor
            .hub
            .command(&point, Value::Bool(false), Origin::Ui, None)
            .await;
        let sent = tokio::time::timeout(Duration::from_millis(100), source.recv()).await;
        let attempts = actor.owners["one"].resync_attempts;
        actor.stop.cancel();
        worker.await.unwrap();
        pressure.close().await;
        drop(actor);
        drop(system);
        drop(source);
        bus.stop().unwrap();
        assert!(
            matches!(result,Err(CommandError::Driver(message)) if message==moli_i18n::tr!("modules.not_sent_error"))
        );
        assert!(sent.is_err());
        assert_eq!(attempts, 0);
    }
}

async fn seed(kind: &str) -> (Fixture, ModuleContext, usize, usize, PointId) {
    let mut fixture = Fixture::with_kind(kind).await;
    let mut module = ModuleContext::new(fixture.spec.clone(), nonce().unwrap()).unwrap();
    let declarations = module.declarations().unwrap();
    let metadata = declarations.len();
    for frame in declarations {
        fixture.apply(frame);
    }
    let frames = module.observations(0).await.unwrap();
    let values = frames
        .iter()
        .filter(|frame| matches!(frame, Frame::Observe { .. }))
        .count();
    let point = frames
        .iter()
        .find_map(|frame| {
            if let Frame::Observe { point, .. } = frame {
                Some(point.clone())
            } else {
                None
            }
        })
        .unwrap();
    for frame in frames {
        fixture.actor.packet(moli_courtier::Message {
            topic: topic("in", "one"),
            body: frame.encode().unwrap(),
        });
        tokio::task::yield_now().await;
    }
    (fixture, module, metadata, values, point)
}
fn session(actor: &Actor) -> crate::mqtt::ObserverSession {
    actor
        .gateway
        .open(crate::mqtt::ObserverContext {
            origin: Origin::Ui,
            actor: "synthetic".into(),
            permit: crate::CommandPermit::new(|_| true),
        })
        .unwrap()
}
fn snapshot(session: &crate::mqtt::ObserverSession, id: &str) -> Frame {
    Frame::Snapshot {
        v: 1,
        epoch: session.epoch.clone(),
        id: id.into(),
    }
}

#[tokio::test]
async fn snapshot_refusal_stops_without_positive_finish_and_closes_only_its_session() {
    for kind in ["synthetic", "ariston"] {
        let (initial, _, meta, values, _) = seed(kind).await;
        drop(initial.actor);
        drop(initial.system);
        drop(initial.receiver);
        initial.bus.stop().unwrap();
        for available in [0, meta / 2, meta + 1, meta + values] {
            let (mut f, _, _, _, point) = seed(kind).await;
            let healthy = f.actor.publisher.clone();
            let pressure = Pressure::filled(&f.bus, moli_courtier::CAPACITY - available).await;
            f.actor.publisher = pressure.publisher.clone();
            let mut failed = session(&f.actor);
            let unaffected = session(&f.actor);
            let request = snapshot(&failed, "partial");
            let original = serde_json::to_value(f.actor.hub.module_present(&point)).unwrap();
            let before = f.actor.rank.load(Ordering::Acquire);
            f.actor.packet(moli_courtier::Message {
                topic: topic("req", &failed.id),
                body: request.encode().unwrap(),
            });
            let rupture = tokio::time::timeout(Duration::from_millis(100), failed.recv()).await;
            let bad_closed = failed
                .publish(
                    &failed.request_topic(),
                    &snapshot(&failed, "after").encode().unwrap(),
                    false,
                )
                .is_err();
            let good_open = unaffected
                .publish(
                    &unaffected.request_topic(),
                    &snapshot(&unaffected, "other").encode().unwrap(),
                    false,
                )
                .is_ok();
            let source_ok = f.actor.owners["one"].active.load(Ordering::Acquire)
                && f.actor.owners["one"].resync_attempts == 0;
            schema_admitted(&f, available >= meta);
            let after = f.actor.rank.load(Ordering::Acquire);
            let consumed = if available < meta {
                0
            } else {
                values.min(available - meta + 1)
            };
            let preserved =
                serde_json::to_value(f.actor.hub.module_present(&point)).unwrap() == original;
            let observed = f.actor.gateway.owners()[0].rank;
            f.actor.publisher = healthy;
            pressure.close().await;
            f.actor.system("beat").unwrap();
            let witness = tokio::time::timeout(Duration::from_secs(2), f.system.recv())
                .await
                .unwrap()
                .unwrap();
            let witness: serde_json::Value = serde_json::from_slice(&witness.body).unwrap();
            drop(failed);
            let fresh = session(&f.actor);
            let mut wire = f.bus.link(Role::Hub).unwrap();
            wire.subscribe_ready("moli/v1/res/+").await.unwrap();
            f.actor.packet(moli_courtier::Message {
                topic: topic("req", &fresh.id),
                body: snapshot(&fresh, "after").encode().unwrap(),
            });
            let reply = tokio::time::timeout(Duration::from_secs(2), wire.recv())
                .await
                .unwrap()
                .unwrap();
            let reply: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
            drop(fresh);
            drop(unaffected);
            drop(wire);
            drop(f.actor);
            drop(f.system);
            drop(f.receiver);
            f.bus.stop().unwrap();
            assert_eq!(
                after,
                before + u64::try_from(consumed).unwrap(),
                "stop at first refused value, preserve its rank"
            );
            assert_eq!(
                observed, after,
                "gateway progress must expose consumed output ranks"
            );
            assert_eq!(
                witness["ranks"]["one"], after,
                "final witness includes refused snapshot values"
            );
            assert!(preserved);
            assert!(
                matches!(rupture, Ok(Err(_))),
                "failed snapshot must rupture outside the saturated MQTT queue"
            );
            assert!(bad_closed && good_open && source_ok);
            assert_eq!(reply["request_id"], "after");
            assert_eq!(reply["status"], "snapshot");
        }
    }
}

#[tokio::test]
async fn metadata_export_refusal_does_not_repair_a_valid_description() {
    for kind in ["synthetic", "ariston"] {
        let mut f = Fixture::with_kind(kind).await;
        let module = ModuleContext::new(f.spec.clone(), nonce().unwrap()).unwrap();
        let pressure = Pressure::new(&f.bus).await;
        f.actor.publisher = pressure.publisher.clone();
        for frame in module.declarations().unwrap() {
            f.actor.packet(moli_courtier::Message {
                topic: topic("in", "one"),
                body: frame.encode().unwrap(),
            });
        }
        let attempts = f.actor.owners["one"].resync_attempts;
        let active = f.actor.owners["one"].active.load(Ordering::Acquire);
        pressure.close().await;
        drop(f.actor);
        drop(f.system);
        drop(f.receiver);
        f.bus.stop().unwrap();
        assert_eq!(
            attempts, 0,
            "metadata output pressure is not invalid source input"
        );
        assert!(active);
    }
}

#[tokio::test]
async fn metadata_cursor_resumes_expires_and_stops_without_repairing_the_source() {
    for kind in ["synthetic", "ariston"] {
        for action in ["resume", "expire", "stop"] {
            let mut f = Fixture::with_kind(kind).await;
            let module = ModuleContext::new(f.spec.clone(), nonce().unwrap()).unwrap();
            let declarations = module.declarations().unwrap();
            let expected = declarations.len();
            let mut wire = f
                .bus
                .link(Role::Observer {
                    session: "metadata_reader".into(),
                    modules: vec!["one".into()],
                })
                .unwrap();
            wire.subscribe_ready(&topic("meta", "one")).await.unwrap();
            for frame in declarations {
                f.apply(frame);
            }
            let deadline = f.actor.owners["one"].metadata.as_ref().unwrap().deadline;
            let healthy = f.actor.publisher.clone();
            let pressure = Pressure::new(&f.bus).await;
            f.actor.publisher = pressure.publisher.clone();
            f.actor.step_metadata().unwrap();
            assert_eq!(
                f.actor.owners["one"].metadata.as_ref().unwrap().deadline,
                deadline,
                "retry never renews the original source budget"
            );
            if action == "expire" {
                f.actor
                    .owners
                    .get_mut("one")
                    .unwrap()
                    .metadata
                    .as_mut()
                    .unwrap()
                    .deadline = Instant::now();
                f.actor.step_metadata().unwrap();
            } else if action == "stop" {
                f.actor.stop.cancel();
                f.actor.step_metadata().unwrap();
            } else {
                f.actor.publisher = healthy;
                for _ in 0..expected {
                    f.actor.step_metadata().unwrap();
                }
            }
            let incomplete = f.actor.owners["one"]
                .metadata_incomplete
                .load(Ordering::Acquire);
            let source_ok = f.actor.owners["one"].active.load(Ordering::Acquire)
                && f.actor.owners["one"].resync_attempts == 0;
            let finished = f.actor.next_metadata().is_none();
            if action == "resume" {
                for index in 0..expected {
                    let packet = tokio::time::timeout(Duration::from_secs(2), wire.recv())
                        .await
                        .unwrap()
                        .unwrap();
                    assert!(
                        matches!(Frame::decode(&packet.body).unwrap(),Frame::Describe {index:part,..} if usize::from(part)==index)
                    );
                }
            }
            let extra = tokio::time::timeout(Duration::from_millis(100), wire.recv()).await;
            pressure.close().await;
            drop(wire);
            drop(f.actor);
            drop(f.system);
            drop(f.receiver);
            f.bus.stop().unwrap();
            assert!(extra.is_err());
            assert!(source_ok && finished);
            assert_eq!(incomplete, action == "expire");
        }
    }
}

#[tokio::test]
async fn metadata_cursor_keeps_the_installed_description_while_a_new_prefix_is_receiving() {
    let mut f = Fixture::new().await;
    let module = ModuleContext::new(f.spec.clone(), nonce().unwrap()).unwrap();
    let expected = serde_json::to_vec(&module.description().unwrap()).unwrap();
    let declarations = module.declarations().unwrap();
    assert_eq!(declarations.len(), 1);
    let mut wire = f
        .bus
        .link(Role::Observer {
            session: "metadata_reader".into(),
            modules: vec!["one".into()],
        })
        .unwrap();
    wire.subscribe_ready(&topic("meta", "one")).await.unwrap();
    for frame in declarations {
        f.apply(frame);
    }
    let deadline = f.actor.owners["one"].metadata.as_ref().unwrap().deadline;
    crate::mqtt::recovery::request(
        &f.actor.hub,
        f.actor.owners.get_mut("one").unwrap(),
        true,
        &f.actor.publisher,
        &f.actor.rank,
    );
    f.apply(Frame::Describe {
        v: 1,
        module: "one".into(),
        generation: module.generation.clone(),
        catalogue: 1,
        index: 0,
        total: 2,
        bytes: expected[..expected.len() / 2].to_vec(),
    });
    assert_eq!(
        f.actor.owners["one"].metadata.as_ref().unwrap().deadline,
        deadline
    );
    f.actor.step_metadata().unwrap();
    let packet = tokio::time::timeout(Duration::from_secs(2), wire.recv())
        .await
        .unwrap()
        .unwrap();
    let Frame::Describe {
        index,
        total,
        bytes,
        ..
    } = Frame::decode(&packet.body).unwrap()
    else {
        unreachable!()
    };
    drop(wire);
    drop(f.actor);
    drop(f.system);
    drop(f.receiver);
    f.bus.stop().unwrap();
    assert_eq!(index, 0);
    assert_eq!(total, 1);
    assert_eq!(bytes, expected);
}

#[tokio::test]
async fn a_refused_snapshot_can_report_failure_immediately_without_closing_its_session() {
    let mut f = Fixture::new().await;
    let module = ModuleContext::new(f.spec.clone(), nonce().unwrap()).unwrap();
    let mut description = module.description().unwrap();
    description.devices[0]
        .points
        .retain(|point| point.key.as_ref() == "on");
    description.devices[0].points[0].kind = moli_core::Kind::Text;
    description.devices[0].points[0].access.write = false;
    let raw = serde_json::to_vec(&description).unwrap();
    f.apply(Frame::Describe {
        v: 1,
        module: "one".into(),
        generation: module.generation.clone(),
        catalogue: 1,
        index: 0,
        total: 1,
        bytes: raw,
    });
    let point = PointId::new(&description.devices[0].id, "on");
    let mut observation = Frame::Observe {
        v: 1,
        module: "one".into(),
        generation: module.generation.clone(),
        catalogue: 1,
        sequence: 1,
        point: point.clone(),
        value: Value::from(""),
        source_ms: 1,
        contact: 1,
        cached: false,
        pulse: false,
    };
    let room = moli_courtier::MAX_PACKET - observation.encode().unwrap().len();
    if let Frame::Observe { value, .. } = &mut observation {
        *value = Value::Text("x".repeat(room).into());
    }
    // Input fits exactly; its richer official envelope cannot fit. It is still
    // a valid, already admitted source reading, never a source schema failure.
    f.actor.packet(moli_courtier::Message {
        topic: topic("in", "one"),
        body: observation.encode().unwrap(),
    });
    assert!(f.actor.hub.module_present(&point).is_some());
    let mut requester = session(&f.actor);
    let mut wire = f.bus.link(Role::Hub).unwrap();
    wire.subscribe_ready("moli/v1/res/+").await.unwrap();
    f.actor.packet(moli_courtier::Message {
        topic: topic("req", &requester.id),
        body: snapshot(&requester, "too_large").encode().unwrap(),
    });
    let packet = tokio::time::timeout(Duration::from_secs(2), wire.recv())
        .await
        .unwrap()
        .unwrap();
    f.actor.gateway.forward(packet);
    let reply = requester.recv().await.unwrap();
    let reply: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
    let open = requester
        .publish(
            &requester.request_topic(),
            &snapshot(&requester, "new_id").encode().unwrap(),
            false,
        )
        .is_ok();
    let source_ok = f.actor.owners["one"].active.load(Ordering::Acquire)
        && f.actor.owners["one"].resync_attempts == 0;
    drop(requester);
    drop(wire);
    drop(f.actor);
    drop(f.system);
    drop(f.receiver);
    f.bus.stop().unwrap();
    assert_eq!(reply["status"], "refuse");
    assert!(open && source_ok);
}

#[tokio::test]
async fn refused_availability_keeps_its_rank_and_is_not_republished_on_the_next_tick() {
    let (mut f, module, _, _, point) = seed("synthetic").await;
    let original = serde_json::to_value(f.actor.hub.module_present(&point)).unwrap();
    let before = f.actor.rank.load(Ordering::Acquire);
    let healthy = f.actor.publisher.clone();
    let pressure = Pressure::new(&f.bus).await;
    f.actor.publisher = pressure.publisher.clone();
    f.actor.packet(moli_courtier::Message {
        topic: topic("in", "one"),
        body: Frame::Lost {
            v: 1,
            module: "one".into(),
            generation: module.generation.clone(),
        }
        .encode()
        .unwrap(),
    });
    let dropped = f.actor.owners["one"].last_rank.load(Ordering::Acquire);
    f.actor.publisher = healthy;
    f.actor.tick();
    let after = f.actor.rank.load(Ordering::Acquire);
    f.actor.system("beat").unwrap();
    let witness = tokio::time::timeout(Duration::from_secs(2), f.system.recv())
        .await
        .unwrap()
        .unwrap();
    let witness: serde_json::Value = serde_json::from_slice(&witness.body).unwrap();
    let preserved = serde_json::to_value(f.actor.hub.module_present(&point)).unwrap() == original;
    let attempts = f.actor.owners["one"].resync_attempts;
    pressure.close().await;
    drop(f.actor);
    drop(f.system);
    drop(f.receiver);
    f.bus.stop().unwrap();
    assert_eq!(dropped, before + 1);
    assert_eq!(after, dropped);
    assert_eq!(witness["ranks"]["one"], dropped);
    assert!(preserved);
    assert_eq!(attempts, 0);
}

fn schema_admitted(f: &Fixture, expected: bool) {
    assert_eq!(
        f.actor.owners["one"].metadata_ready.load(Ordering::Acquire),
        expected,
        "all meta, independently from snapshot completion"
    );
}
