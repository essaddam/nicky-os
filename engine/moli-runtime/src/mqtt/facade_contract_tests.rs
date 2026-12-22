use super::*;

fn observation(f: &Fixture, value: Value, contact: u64, cached: bool, pulse: bool) -> Frame {
    Frame::Observe {
        v: 1,
        module: f.owner.spec.id.clone(),
        generation: f.owner.generation.lock().unwrap().clone().unwrap(),
        catalogue: f.owner.catalogue.load(Ordering::Acquire),
        sequence: f.owner.sequence + 1,
        point: f.point(),
        value,
        source_ms: 1,
        contact,
        cached,
        pulse,
    }
}

fn status(f: &Fixture, online: bool, contact: u64, cached: bool) -> Frame {
    Frame::Availability {
        v: 1,
        module: f.owner.spec.id.clone(),
        generation: f.owner.generation.lock().unwrap().clone().unwrap(),
        catalogue: f.owner.catalogue.load(Ordering::Acquire),
        sequence: f.owner.sequence + 1,
        device: f.point().split().unwrap().0,
        online,
        contact,
        cached,
    }
}

#[tokio::test]
async fn facade_contract_pulse_is_live_only_never_cached_or_in_resync() {
    let mut f = Fixture::new(Cadence::default()).await;
    let mut events = f.hub.subscribe();
    f.apply(observation(&f, Value::Bool(false), 1, false, true));
    let count = |events: &mut tokio::sync::broadcast::Receiver<moli_core::Event>| {
        std::iter::from_fn(|| events.try_recv().ok())
            .filter(|e| matches!(e, moli_core::Event::Occurrence { .. }))
            .count()
    };
    assert_eq!(count(&mut events), 1);
    f.apply(observation(&f, Value::Bool(false), 2, true, true));
    assert_eq!(count(&mut events), 0);
    recovery::request(&f.hub, &mut f.owner, false, &f.publisher, &f.rank);
    f.apply(observation(&f, Value::Bool(false), 3, false, true));
    assert_eq!(
        count(&mut events),
        0,
        "a resynchronization must not create a pulse"
    );
    f.close();
}

#[tokio::test]
async fn facade_contract_availability_needs_a_new_live_owned_proof_to_reactivate() {
    let mut f = Fixture::new(Cadence::default()).await;
    f.readings().await;
    let device = f.point().split().unwrap().0;
    f.apply(status(&f, false, 20, false));
    f.tick(Instant::now());
    assert!(!health::available(&f.owner, &device, Instant::now()));
    f.apply(status(&f, true, 21, true));
    f.tick(Instant::now());
    assert!(
        !health::available(&f.owner, &device, Instant::now()),
        "cached positive status reactivated the device"
    );
    f.apply(status(&f, true, 20, false));
    assert!(!health::available(&f.owner, &device, Instant::now()));
    f.apply(status(&f, true, 22, false));
    assert!(health::available(&f.owner, &device, Instant::now()));
    let mut foreign = status(&f, false, 23, false);
    if let Frame::Availability { device, .. } = &mut foreign {
        *device = DeviceId::from("other:device");
    }
    assert!(ingest::apply(&f.hub, &mut f.owner, foreign, &f.publisher, &f.rank).is_err());
    assert!(health::available(&f.owner, &device, Instant::now()));
    f.close();
}

#[tokio::test]
async fn facade_contract_quality_and_unknown_values_never_renew_health() {
    let mut f = Fixture::new(Cadence {
        period_ms: Some(1000),
        missed_reports: 0,
    })
    .await;
    f.readings().await;
    let point = f.point();
    let start = Instant::now();
    assert_eq!(f.hub.module_present(&point).unwrap().1.quality, "simulated");
    f.apply(observation(&f, Value::Null, 10, true, false));
    assert_eq!(f.hub.module_present(&point).unwrap().1.quality, "unknown");
    f.apply(observation(&f, Value::Bool(false), 11, true, false));
    assert_eq!(f.hub.module_present(&point).unwrap().1.quality, "cached");
    f.tick(start + Duration::from_secs(1));
    assert!(!health::available(
        &f.owner,
        &point.split().unwrap().0,
        start + Duration::from_secs(1)
    ));
    f.close();
}

#[tokio::test]
async fn facade_contract_handover_keeps_age_only_for_unchanged_devices_and_never_after_loss() {
    let mut f = Fixture::new(Cadence {
        period_ms: Some(1000),
        missed_reports: 0,
    })
    .await;
    f.readings().await;
    let now = Instant::now();
    let first = f.point().split().unwrap().0;
    let second = DeviceId::from("one:second");
    health::report(&mut f.owner, &PointId::new(&second, "on"), 50, now).unwrap();
    let mut description = f.owner.description.clone().unwrap();
    description.devices[0].native_name = "Changed device".into();
    description.health.devices.insert(
        second.clone(),
        Cadence {
            period_ms: Some(1000),
            missed_reports: 0,
        },
    );
    let generation = moli_modules::wire::nonce().unwrap();
    f.apply(Frame::Replace {
        v: 1,
        module: "one".into(),
        generation: f.module.generation.clone(),
        next_generation: generation.clone(),
        catalogue: 2,
    });
    describe(&mut f, &description, &generation, 2);
    assert!(
        !health::available(&f.owner, &first, now),
        "a changed device inherited the old contact"
    );
    assert!(health::available(
        &f.owner,
        &second,
        now + Duration::from_millis(900)
    ));
    assert!(!health::available(
        &f.owner,
        &second,
        now + Duration::from_millis(1000)
    ));
    assert!(
        health::report(
            &mut f.owner,
            &PointId::new(&second, "on"),
            1,
            now + Duration::from_secs(2)
        )
        .unwrap(),
        "proof floors must belong to the new generation"
    );
    ingest::lost(&f.hub, &mut f.owner, &f.publisher, &f.rank);
    let next = moli_modules::wire::nonce().unwrap();
    describe(&mut f, &description, &next, 3);
    assert!(!health::available(
        &f.owner,
        &second,
        now + Duration::from_secs(2)
    ));
    f.close();
}

fn describe(f: &mut Fixture, description: &Description, generation: &str, catalogue: u32) {
    let bytes = serde_json::to_vec(description).unwrap();
    let total = u16::try_from(bytes.len().div_ceil(moli_modules::wire::CHUNK)).unwrap();
    for (index, part) in bytes.chunks(moli_modules::wire::CHUNK).enumerate() {
        f.apply(Frame::Describe {
            v: 1,
            module: f.owner.spec.id.clone(),
            generation: generation.into(),
            catalogue,
            index: u16::try_from(index).unwrap(),
            total,
            bytes: part.to_vec(),
        });
    }
}
