//! Internal cache invariants; public dispatch is exercised by integration tests.
use super::*;
use moli_core::{Access, Kind, PointSpec, Semantic};

fn point(index: usize) -> PointId {
    PointId::from(format!("fixture:account-{index}/sign_in"))
}

fn held(hub: &Hub, index: usize) -> u64 {
    hub.hold(
        &point(index),
        &Value::from("fixture-private-cache-marker"),
        &CommandMetadata {
            origin: Origin::Api,
            actor: None,
            request_id: None,
            correlation: None,
        },
        "fixture",
        false,
        None,
    )
    .unwrap()
}

#[tokio::test]
async fn private_cache_is_opaque_and_removed_on_denial() {
    let hub = Hub::new(HubOptions::default()).unwrap();
    let id = held(&hub, 0);
    assert!(
        !format!("{:?}", hub.0.approvals.lock().unwrap()).contains("fixture-private-cache-marker")
    );
    hub.resolve_approval(id, &point(0), false, Origin::Ui, None)
        .await
        .unwrap();
    let approvals = hub.0.approvals.lock().unwrap();
    assert!(approvals.pending.is_empty() && approvals.private_values.is_empty());
}

#[tokio::test]
async fn private_cache_follows_replacement_capacity_and_expiration() {
    let hub = Hub::new(HubOptions::default()).unwrap();
    let first = held(&hub, 0);
    let replacement = held(&hub, 0);
    assert_ne!(first, replacement);
    assert!(
        !hub.0
            .approvals
            .lock()
            .unwrap()
            .private_values
            .contains_key(&first)
    );
    for index in 1..=MAX_PENDING {
        held(&hub, index);
    }
    {
        let mut approvals = hub.0.approvals.lock().unwrap();
        assert_eq!(approvals.pending.len(), MAX_PENDING);
        assert_eq!(approvals.private_values.len(), MAX_PENDING);
        assert!(!approvals.private_values.contains_key(&replacement));
        for request in approvals.pending.values_mut() {
            Arc::make_mut(request).expires = 0;
        }
    }
    hub.expire_approvals();
    let approvals = hub.0.approvals.lock().unwrap();
    assert!(approvals.pending.is_empty() && approvals.private_values.is_empty());
}

#[tokio::test]
async fn missing_private_input_never_becomes_a_null_driver_command() {
    let hub = Hub::new(HubOptions::default()).unwrap();
    let instance = InstanceId::from("fixture");
    let mut commands = hub.register_driver(&instance, "alexa", "fixture".into());
    hub.upsert_device(Device {
        id: DeviceId::new(&instance, "account-0"),
        instance,
        native_name: "Fixture".into(),
        manufacturer: None,
        model: None,
        description: None,
        native_room: None,
        members: Vec::new(),
        points: vec![PointSpec {
            key: "sign_in".into(),
            label: "Fixture".into(),
            kind: Kind::Text,
            access: Access {
                read: true,
                write: true,
            },
            unit: None,
            semantic: Semantic::Config,
        }],
    });
    let id = held(&hub, 0);
    hub.0
        .approvals
        .lock()
        .unwrap()
        .private_values
        .remove(&id)
        .unwrap();
    assert!(matches!(
        hub.resolve_approval(id, &point(0), true, Origin::Ui, None)
            .await,
        Err(ApprovalError::Unknown)
    ));
    assert!(commands.try_recv().is_err());
    assert!(hub.approvals().is_empty());
}
