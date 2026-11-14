use super::*;
#[tokio::test]
async fn generic_results_are_forwarded_without_inventing_a_present_value() {
    let mut rig = Rig::new(false).await;
    let point = rig.point("on");
    let before = rig.hub.state(&point).unwrap();
    let mut session = rig.session(Origin::Ui, CommandPermit::new(|_| true));
    for (index, issue) in [
        Issue::Refused,
        Issue::NotSent,
        Issue::Sent,
        Issue::Uncertain,
        Issue::Confirmed,
        Issue::Executed,
        Issue::Accepted,
        Issue::Failed,
        Issue::Held,
    ]
    .into_iter()
    .enumerate()
    {
        let id = format!("generic_{index}");
        let request = rig.request(&session, &id);
        session
            .publish(&session.request_topic(), &request.encode().unwrap(), false)
            .unwrap();
        let packet = tokio::time::timeout(Duration::from_secs(2), rig.source.recv())
            .await
            .unwrap()
            .unwrap();
        let Frame::Command {
            module,
            generation,
            id: order,
            ..
        } = Frame::decode(&packet.body).unwrap()
        else {
            panic!("expected command");
        };
        let result = Frame::Result {
            v: 1,
            module,
            generation,
            id: order,
            status: issue,
        };
        rig.source
            .publish(&topic("res", "fixture_one"), &result.encode().unwrap())
            .unwrap();
        let result = reply(&mut session, &id).await;
        assert_eq!(result["status"], issue.status());
        assert_eq!(result["sent"], serde_json::to_value(issue.sent()).unwrap());
        assert_eq!(result["state_confirmed"], issue == Issue::Confirmed);
        assert_eq!(rig.hub.state(&point).unwrap(), before);
    }
    rig.close().await;
}
#[tokio::test]
async fn published_command_without_module_result_never_reports_not_sent() {
    let mut rig = Rig::new(false).await;
    let mut session = rig.session(Origin::Ui, CommandPermit::new(|_| true));
    let request = rig.request(&session, "missing_result");
    session
        .publish(&session.request_topic(), &request.encode().unwrap(), false)
        .unwrap();
    let packet = tokio::time::timeout(Duration::from_secs(2), rig.source.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(
        Frame::decode(&packet.body).unwrap(),
        Frame::Command { .. }
    ));
    let outcome = tokio::time::timeout(Duration::from_secs(7), async {
        loop {
            let packet = session.recv().await.unwrap();
            if packet.topic.starts_with("moli/v1/res/") {
                let outcome: serde_json::Value = serde_json::from_slice(&packet.body).unwrap();
                if outcome["request_id"] == "missing_result" {
                    break outcome;
                }
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(outcome["status"], "incertain");
    assert!(outcome["sent"].is_null());
    assert_eq!(outcome["state_confirmed"], false);
    rig.close().await;
}

#[tokio::test]
async fn occurrences_reach_mqtt_and_compatibility_once_without_becoming_present_values() {
    let bus = moli_courtier::MqttBus::start().unwrap();
    let stop = CancellationToken::new();
    let hub = Hub::new(HubOptions::default()).unwrap();
    let spec = Module {
        id: "fixture_one".into(),
        kind: "synthetic".into(),
        enabled: true,
        source_ref: "neutral".into(),
    };
    let module = ModuleContext::new(spec.clone(), nonce().unwrap()).unwrap();
    let (gateway, task) = HubMqtt::start(
        hub.clone(),
        ModuleLink::Local(bus.link(moli_courtier::Role::Hub).unwrap()),
        vec![spec],
        stop.clone(),
    )
    .await
    .unwrap();
    let source = ModuleLink::Local(
        bus.link(moli_courtier::Role::Module {
            ids: vec!["fixture_one".into()],
        })
        .unwrap(),
    );
    let mut rig = Rig {
        hub,
        bus,
        gateway,
        source,
        module,
        stop,
        task,
    };
    let mut session = rig.session(Origin::Ui, CommandPermit::new(|_| true));
    let mut events = rig.hub.subscribe();
    let point = rig.point("press");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    let measured = tokio::time::timeout_at(deadline, async {
        rig.declare().await;
        // #168 admits RAM before schema export. This witness measures live
        // delivery only after the public schema was actually received.
        official_description(&rig.module, &mut session).await?;
        rig.observe(0).await;
        rig.observe(0).await;
        let mut found = Vec::new();
        while found.len() < 2 {
            let packet = session.recv().await?;
            if packet.topic == topic("evt", "fixture_one") {
                found.push(serde_json::from_slice::<serde_json::Value>(&packet.body)?);
            }
        }
        Ok::<_, anyhow::Error>(found)
    })
    .await;
    let present = rig.hub.module_present(&point);
    let state = rig.hub.state(&point);
    let mut compatible = 0;
    while let Ok(event) = events.try_recv() {
        if matches!(event,moli_core::Event::Occurrence{occurrence} if occurrence.point==point) {
            compatible += 1;
        }
    }
    rig.close().await;
    let occurrences = measured.unwrap().unwrap();
    assert_eq!(occurrences[0]["point"], point.as_str());
    assert!(occurrences[1]["rank"].as_u64().unwrap() > occurrences[0]["rank"].as_u64().unwrap());
    assert!(present.is_none());
    assert!(state.is_none());
    assert_eq!(compatible, 2);
}

async fn official_description(
    module: &ModuleContext,
    session: &mut ObserverSession,
) -> anyhow::Result<()> {
    let expected = serde_json::to_vec(&module.description()?)?;
    let frames = module.declarations()?;
    let Some(Frame::Describe {
        catalogue: expected_catalogue,
        ..
    }) = frames.first()
    else {
        anyhow::bail!("description required");
    };
    let total = expected.len().div_ceil(moli_modules::wire::CHUNK);
    let mut next = 0;
    while next < total {
        let packet = session.recv().await?;
        if packet.topic != topic("meta", &module.spec.id) {
            continue;
        }
        let Frame::Describe {
            module: owner,
            generation,
            catalogue,
            index,
            total: parts,
            bytes,
            ..
        } = Frame::decode(&packet.body)?
        else {
            anyhow::bail!("metadata frame required");
        };
        anyhow::ensure!(
            owner == module.spec.id
                && generation == module.generation
                && catalogue == *expected_catalogue,
            "schema identity"
        );
        anyhow::ensure!(
            usize::from(index) == next && usize::from(parts) == total,
            "schema indices/total"
        );
        let wanted = expected
            .chunks(moli_modules::wire::CHUNK)
            .nth(next)
            .ok_or_else(|| anyhow::anyhow!("schema chunk absent"))?;
        anyhow::ensure!(bytes.as_slice() == wanted, "schema content");
        next += 1;
    }
    Ok(())
}
