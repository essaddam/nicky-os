//! Guard regressions using the real catalogue, Hub and MQTT publish encoder.
use super::*;
use moli_core::{InstanceId, Origin, PointId, Semantic, Value};
use moli_runtime::{CommandError, Hub, HubOptions, spawn_driver};
use rumqttc::Request;
use serde_json::{Value as Json, json};
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;

fn definitions(exposes: &Json) -> Vec<u8> {
    serde_json::to_vec(&json!([{
        "ieee_address":"fixture-door", "friendly_name":"door", "type":"Router",
        "definition":{"exposes":exposes}
    }]))
    .unwrap()
}

fn lock_exposes() -> Json {
    json!([
        {"type":"lock", "features":[
            {"name":"state", "property":"state", "type":"binary", "access":7,
             "value_on":"LOCK", "value_off":"UNLOCK"}
        ]},
        {"property":"child_lock", "type":"binary", "access":7,
         "value_on":"LOCK", "value_off":"UNLOCK"},
        {"property":"light", "type":"binary", "access":7,
         "value_on":"ON", "value_off":"OFF"}
    ])
}

struct Fixture {
    client: AsyncClient,
    ready: Mutex<Option<oneshot::Sender<()>>>,
}

impl Driver for Fixture {
    fn kind(&self) -> &'static str {
        "z2m"
    }

    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let catalog =
                Catalog::from_bridge_devices(ctx.instance(), &definitions(&lock_exposes()))?;
            for entry in catalog.entries() {
                ctx.upsert_device(entry.device.clone());
            }
            ctx.ready();
            if let Some(ready) = self.ready.lock().unwrap().take() {
                let _ = ready.send(());
            }
            while let Some(command) = ctx.next_command().await {
                on_command(&self.client, "fixture", &catalog, command);
            }
            Ok(())
        })
    }
}

#[tokio::test]
async fn unlock_is_held_before_mqtt_while_locking_and_comfort_still_publish() {
    let hub = Hub::new(HubOptions::default()).unwrap();
    // Never poll this event loop: clean() only drains the in-memory request queue.
    let (client, mut mqtt) =
        AsyncClient::new(MqttOptions::new("guard-fixture", "127.0.0.1", 1), 16);
    let (ready, ready_rx) = oneshot::channel();
    let task = spawn_driver(
        &hub,
        InstanceId::from("fixture"),
        Arc::new(Fixture {
            client,
            ready: Mutex::new(Some(ready)),
        }),
        tokio_util::sync::CancellationToken::new(),
    );
    tokio::time::timeout(Duration::from_secs(2), ready_rx)
        .await
        .unwrap()
        .unwrap();
    let door = PointId::from("fixture:fixture-door/state");
    for origin in [
        Origin::Mcp,
        Origin::Api,
        Origin::Assistant,
        Origin::Household,
    ] {
        assert!(matches!(
            hub.command(&door, Value::Bool(false), origin, None).await,
            Err(CommandError::NeedsApproval { .. })
        ));
        mqtt.clean();
        assert!(
            mqtt.pending.is_empty(),
            "held unlock reached the MQTT queue"
        );
    }
    for (key, value, origin, expected) in [
        ("state", true, Origin::Mcp, json!({"state":"LOCK"})),
        ("state", false, Origin::Ui, json!({"state":"UNLOCK"})),
        (
            "child_lock",
            false,
            Origin::Mcp,
            json!({"child_lock":"UNLOCK"}),
        ),
        ("light", true, Origin::Mcp, json!({"light":"ON"})),
    ] {
        hub.command(
            &PointId::from(format!("fixture:fixture-door/{key}")),
            Value::Bool(value),
            origin,
            None,
        )
        .await
        .unwrap();
        mqtt.clean();
        let Some(Request::Publish(publish)) = mqtt.pending.pop_front() else {
            panic!("missing publication")
        };
        assert_eq!(publish.topic, "fixture/door/set");
        assert_eq!(
            serde_json::from_slice::<Json>(&publish.payload).unwrap(),
            expected
        );
        assert!(!publish.retain);
        assert!(mqtt.pending.is_empty());
    }
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
}

#[test]
fn grouped_and_flat_lock_states_are_recognized_without_classifying_child_locks() {
    for exposes in [
        lock_exposes(),
        json!([
            {"property":"state", "type":"binary", "access":7, "category":"config",
             "value_on":"LOCK", "value_off":"UNLOCK"}
        ]),
    ] {
        let catalog =
            Catalog::from_bridge_devices(&InstanceId::from("fixture"), &definitions(&exposes))
                .unwrap();
        let entry = catalog.by_name("door").unwrap();
        assert_eq!(
            entry.device.point("state").unwrap().semantic,
            Semantic::Lock
        );
        if let Some(child) = entry.device.point("child_lock") {
            assert_ne!(child.semantic, Semantic::Lock);
        }
    }
}

#[test]
fn reversed_lock_wire_values_keep_true_as_locked() {
    let catalog = Catalog::from_bridge_devices(
        &InstanceId::from("fixture"),
        &definitions(&json!([
            {"type":"lock", "features":[
                {"name":"state", "property":"state_l1", "type":"binary", "access":7,
                 "value_on":"UNLOCK", "value_off":"LOCK"}
            ]}
        ])),
    )
    .unwrap();
    let entry = catalog.by_name("door").unwrap();
    assert_eq!(
        entry.device.point("state_l1").unwrap().semantic,
        Semantic::Lock
    );
    assert_eq!(
        entry.encode("state_l1", &Value::Bool(true)),
        json!({"state_l1":"LOCK"})
    );
    let decoded = entry.decode(json!({"state_l1":"LOCK"}).as_object().unwrap());
    assert_eq!(decoded[0].1, Value::Bool(true));
}

#[test]
fn unfamiliar_lock_encodings_remain_guarded_in_both_directions() {
    let catalog = Catalog::from_bridge_devices(
        &InstanceId::from("fixture"),
        &definitions(&json!([{
            "type":"lock", "features":[
                {"name":"state", "property":"state", "type":"binary", "access":7,
                 "value_on":"OPEN", "value_off":"CLOSE", "category":"config"},
                {"name":"state", "property":"reported_state", "type":"enum", "access":1,
                 "values":["locked","unlocked"]}
            ]
        }])),
    )
    .unwrap();
    let entry = catalog.by_name("door").unwrap();
    assert_eq!(
        entry.device.point("state").unwrap().semantic,
        Semantic::Control
    );
    let report = entry.device.point("reported_state").unwrap();
    assert_eq!(report.semantic, Semantic::Lock);
    assert!(!report.access.write);
}
