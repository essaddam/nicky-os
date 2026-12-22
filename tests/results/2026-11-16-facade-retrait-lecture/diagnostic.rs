
// Private diagnostic only. Both cases use the existing real local-link Rig.
#[derive(Debug)]
struct PrivateReadEvidence {
    read: bool,
    cached_prepared: usize,
    exported: usize,
    arrived: usize,
    sequence_before: u64,
    sequence_after: u64,
    repairs_before: u8,
    repairs_after: u8,
    generation: String,
    catalogue: u32,
}

async fn private_read_revocation_case(rig: &mut Rig, read: bool) -> Result<PrivateReadEvidence> {
    let id = DeviceId::from("one:device");
    let point = PointId::new(&id,"on");
    let mut device = Synthetic::new("one").device("device");
    let initial_spec = device.point("on").unwrap().clone();
    anyhow::ensure!(initial_spec.access.read, "control point must initially be readable");
    rig.context.upsert_device(device.clone());
    rig.context.set_state(&id,"on",Value::Bool(false));
    rig.context.ready();
    rig.transfer().await?;
    while rig.fixture.actor.next_metadata().is_some(){rig.fixture.actor.step_metadata()?;}
    rig.transfer().await?;
    anyhow::ensure!(rig.fixture.actor.hub.module_present(&point).is_some_and(|p|p.0==Value::Bool(false)),"initial observation must be admitted");
    let first_generation = rig.fixture.actor.owners["one"].generation.lock().unwrap().clone().unwrap();
    anyhow::ensure!(rig.fixture.actor.owners["one"].candidate.is_none() && rig.fixture.actor.owners["one"].resync.is_none(),"initial source must be settled");
    device.native_name="Updated synthetic version".into();
    device.points.iter_mut().find(|p|p.key.as_ref()=="on").unwrap().access.read=read;
    rig.context.upsert_device(device);
    rig.transfer().await?;
    while rig.fixture.actor.next_metadata().is_some(){rig.fixture.actor.step_metadata()?;}
    let owner=&rig.fixture.actor.owners["one"];
    let installed=owner.description.as_ref().unwrap().devices.iter().find(|d|d.id==id).unwrap().point("on").unwrap();
    anyhow::ensure!(installed.access.read==read && installed.key==initial_spec.key && installed.kind==initial_spec.kind && installed.unit==initial_spec.unit,"installed definition must differ only in the requested read permission");
    let hub_definition=rig.fixture.actor.hub.describe(&id).unwrap().0;
    anyhow::ensure!(hub_definition.point("on").unwrap().access.read==read,"revocation must already be in Hub model");
    let generation=owner.generation.lock().unwrap().clone().unwrap();
    let catalogue=owner.catalogue.load(Ordering::Acquire);
    anyhow::ensure!(generation!=first_generation && catalogue==2,"a real replacement must be installed");
    anyhow::ensure!(owner.candidate.is_none() && owner.metadata_ready.load(Ordering::Acquire),"metadata must be installed and exported");
    anyhow::ensure!(rig.facade.private_schema_ready_for_read_test("one"),"exact native schema gate must be Ready before replay");
    let sequence_before=owner.sequence;
    let repairs_before=owner.resync_attempts;
    println!("PRIVATE_READ_CATALOGUE {}",serde_json::json!({"read":read,"hub_read":hub_definition.point("on").unwrap().access.read,"generation":generation,"catalogue":catalogue,"metadata_ready":true,"schema_ready":true,"sequence":sequence_before,"repairs":repairs_before}));
    let frames=rig.facade.frames_for_contract_test("one")?;
    let cached_prepared=frames.iter().filter(|f|matches!(f,Frame::Observe{point:p,cached:true,..} if p==&point)).count();
    let mut exported=0;let mut arrived=0;
    for frame in frames {
        let bytes=frame.encode()?;
        let target=matches!(&frame,Frame::Observe{point:p,cached:true,..}if p==&point);
        if target {
            let Frame::Observe{generation:ref g,catalogue:c,sequence,source_ms,contact,cached,pulse,value:ref v,..}=frame else{unreachable!()};
            anyhow::ensure!(*g==generation && c==catalogue && sequence==sequence_before+1 && cached && !pulse && *v==Value::Bool(false),"replay identity/type/sequence must be otherwise valid");
            println!("PRIVATE_READ_PREPARED {}",serde_json::json!({"read":read,"point":point.as_str(),"generation":g,"catalogue":c,"sequence":sequence,"source_ms":source_ms,"contact":contact,"cached":cached,"pulse":pulse,"value":false}));
        }
        let decision=rig.publisher.admit(&topic("in","one"),&bytes);
        anyhow::ensure!(decision==moli_courtier::Publication::Admitted,"local publication must be admitted");
        if target{exported+=1;}
        tokio::time::timeout(Duration::from_secs(2),async{
            loop{
                let packet=rig.fixture.actor.link.recv().await?;
                let exact=packet.topic==topic("in","one") && packet.body==bytes;
                rig.fixture.actor.packet(packet);
                if exact{return Ok::<_,anyhow::Error>(());}
            }
        }).await??;
        if target{arrived+=1;}
    }
    let owner=&rig.fixture.actor.owners["one"];
    let evidence=PrivateReadEvidence{read,cached_prepared,exported,arrived,sequence_before,sequence_after:owner.sequence,repairs_before,repairs_after:owner.resync_attempts,generation,catalogue};
    println!("PRIVATE_READ_INGEST {}",serde_json::json!({"read":read,"prepared":cached_prepared,"exported":exported,"arrived":arrived,"sequence_before":sequence_before,"sequence_after":owner.sequence,"repairs_before":repairs_before,"repairs_after":owner.resync_attempts,"terminal":owner.terminal}));
    Ok(evidence)
}

async fn private_read_revocation_run(read:bool) {
    let source=format!("r_{}",nonce().unwrap());
    let (mut capture,mut events)=Capture::start(std::slice::from_ref(&source),moli_modules::wire::MAX_POINTS).unwrap();
    let mut rig=Rig::start(Mode::Merged,&source).await.unwrap();
    let result=private_read_revocation_case(&mut rig,read).await;
    assert!(capture.try_freeze());
    let mut recorded=Vec::new();while let Some(event)=events.recv().await{recorded.push(event);}
    let losses=capture.losses();
    rig.close().await.unwrap();
    let e=result.unwrap();
    assert_eq!(losses,0);
    let prepared=recorded.iter().filter(|event|matches!(event,ProbeEvent::Prepared(p)if matches!(&p.frame,Frame::Observe{generation,catalogue,cached:true,..}if generation==&e.generation&&catalogue==&e.catalogue))).count();
    assert_eq!(prepared,e.cached_prepared,"independent Prepared hook must agree with drained frames");
    let replay_business=recorded.iter().filter(|event|matches!(event,ProbeEvent::Business(b)if b.stamp.as_ref().is_some_and(|s|s.generation==e.generation))).count();
    println!("PRIVATE_READ_PROBE {}",serde_json::json!({"read":e.read,"prepared":prepared,"replay_business":replay_business,"losses":losses}));
    if read {
        assert_eq!(e.cached_prepared,1);
        assert_eq!(e.exported,1);assert_eq!(e.arrived,1);
        assert_eq!(e.sequence_after,e.sequence_before+1);
        assert_eq!(e.repairs_after,e.repairs_before);
    }else{
        // These diagnostic facts are checked before the normative red invariant.
        assert_eq!(e.sequence_after,e.sequence_before,"Hub must reject the forbidden cached observation");
        assert_eq!(e.repairs_after,e.repairs_before+1);
        assert_eq!(replay_business,0);
        assert_eq!(e.cached_prepared,0,"a revoked read permission must prevent preparation of a cached Observe");
        assert_eq!(e.exported,0,"a revoked read permission must prevent export of a cached Observe");
    }
}

#[tokio::test]
async fn private_read_revocation_control_keeps_read(){private_read_revocation_run(true).await;}
#[tokio::test]
async fn private_read_revocation_forbidden_replay_is_absent(){private_read_revocation_run(false).await;}
