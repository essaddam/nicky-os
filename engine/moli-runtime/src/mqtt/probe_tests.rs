use super::*;

#[test]
fn driver_context_raw_value_is_linked_to_the_facade_entry_before_admission() {
    let hub = crate::Hub::new(crate::HubOptions::default()).unwrap();
    let stop = tokio_util::sync::CancellationToken::new();
    let spec = crate::mqtt::legacy::Spec {
        module: moli_modules::Module {
            id: "proof".into(),
            kind: "synthetic".into(),
            source_ref: "proof_source".into(),
            enabled: true,
        },
        cadence: moli_modules::health::Cadence::default(),
        devices: std::collections::BTreeMap::default(),
    };
    let _facade = crate::mqtt::legacy::Facade::prepare(&hub, &[spec], stop.clone()).unwrap();
    let (_sender, commands) = tokio::sync::mpsc::channel(1);
    let ctx = crate::DriverCtx::new(hub.clone(), "proof".into(), commands, stop);
    let equipment = moli_modules::fixtures::synthetic::Synthetic::new("proof").device("device");
    ctx.upsert_device(equipment.clone());
    let (mut capture, mut receiver) = Capture::start(&["proof_source".into()], 8).unwrap();
    ctx.set_state(&equipment.id, "on", Value::Bool(false));
    assert!(capture.try_freeze());
    let Event::Produced { call, value, .. } = receiver.try_recv().unwrap() else {
        panic!("raw source missing")
    };
    let Event::Presented(presented) = receiver.try_recv().unwrap() else {
        panic!("facade entry missing")
    };
    assert_eq!(presented.call, Some(call));
    assert_eq!(presented.value, value);
    assert_eq!(presented.schema, equipment.point("on").unwrap().clone());
    assert_eq!(presented.revision, 1);
    assert_eq!(presented.contact, 1);
    assert!(matches!(
        receiver.try_recv(),
        Ok(Event::Enqueued {
            contact: 1,
            accepted: true,
            ..
        })
    ));
    assert!(receiver.try_recv().is_err());
    assert!(hub.state(&PointId::new(&equipment.id, "on")).is_none());
    assert_eq!(capture.losses(), 0);
}

fn produced() -> Event {
    Event::Produced {
        source: "proof_source".into(),
        call: 1,
        module: "proof".into(),
        device: "proof:device".into(),
        key: "on".into(),
        value: moli_core::Value::Bool(false),
        pulse: false,
    }
}

#[test]
fn inactive_or_foreign_capture_does_not_evaluate_the_payload() {
    record("not_captured", || {
        panic!("inactive capture evaluated payload")
    });
    let (_capture, mut receiver) = Capture::start(&["proof_source".into()], 2).unwrap();
    record("not_captured", || {
        panic!("foreign capture evaluated payload")
    });
    assert!(receiver.try_recv().is_err());
}

#[test]
fn capture_overflow_is_visible_and_never_retries_an_event() {
    let (mut capture, mut receiver) = Capture::start(&["proof_source".into()], 1).unwrap();
    record("proof_source", produced);
    record("proof_source", produced);
    assert_eq!(capture.losses(), 1);
    assert!(capture.try_freeze());
    assert!(matches!(receiver.try_recv(), Ok(Event::Produced { .. })));
    assert!(receiver.try_recv().is_err());
    record("proof_source", || {
        panic!("frozen capture evaluated payload")
    });
}

#[test]
fn identical_native_values_keep_distinct_call_ids_and_freeze_waits_for_the_call() {
    let hub = crate::Hub::new(crate::HubOptions::default()).unwrap();
    let spec = super::super::legacy::Spec {
        module: moli_modules::Module {
            id: "proof".into(),
            kind: "synthetic".into(),
            source_ref: "proof_source".into(),
            enabled: true,
        },
        cadence: moli_modules::health::Cadence::default(),
        devices: std::collections::BTreeMap::default(),
    };
    let _facade = super::super::legacy::Facade::prepare(
        &hub,
        &[spec],
        tokio_util::sync::CancellationToken::new(),
    )
    .unwrap();
    let (mut capture, mut receiver) = Capture::start(&["proof_source".into()], 4).unwrap();
    let point = DeviceId::from("proof:device");
    for call in [1, 2] {
        let guard = native_call(&hub, &point, "on", &Value::Bool(false), false).unwrap();
        assert_eq!(current_call("proof_source"), Some(call));
        assert!(!capture.try_freeze());
        drop(guard);
        assert_eq!(current_call("proof_source"), None);
        assert!(
            matches!(receiver.try_recv(), Ok(Event::Produced { call: actual, value: Value::Bool(false), .. }) if actual==call)
        );
    }
    assert!(capture.try_freeze());
    assert_eq!(capture.losses(), 0);
}

#[test]
fn export_decisions_are_observed_without_changing_the_frame() {
    let (mut capture, mut receiver) = Capture::start(&["proof_source".into()], 4).unwrap();
    let frame = Frame::Observe {
        v: 1,
        module: "proof".into(),
        generation: "proof_generation".into(),
        catalogue: 1,
        sequence: 1,
        point: "proof:device/on".into(),
        value: Value::Bool(false),
        source_ms: 1,
        contact: 1,
        cached: false,
        pulse: false,
    };
    prepared("proof_source", &frame, Some(1));
    let bytes =
        br#"{"stamp":{"generation":"proof_generation"},"point":"proof:device/on","value":false}"#;
    exported("proof", "val", bytes, Publication::Refused);
    assert!(capture.try_freeze());
    assert!(matches!(receiver.try_recv(), Ok(Event::Prepared(_))));
    let Event::Export {
        bytes: actual,
        decision,
        ..
    } = receiver.try_recv().unwrap()
    else {
        panic!("export trace missing")
    };
    assert_eq!(actual, bytes);
    assert!(matches!(decision, Publication::Refused));
    assert_eq!(capture.losses(), 0);
}
