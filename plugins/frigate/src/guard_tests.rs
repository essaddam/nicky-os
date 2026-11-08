//! Real camera metadata, Hub and MQTT encoder; no broker is contacted.
use super::*;
use moli_core::{InstanceId, Origin, PointId};
use moli_runtime::{CommandError, Hub, HubOptions, spawn_driver};
use rumqttc::Request;
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;

struct Fixture {
    client: AsyncClient,
    ready: Mutex<Option<oneshot::Sender<()>>>,
}

impl Driver for Fixture {
    fn kind(&self) -> &'static str {
        "frigate"
    }

    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let cameras = BTreeSet::from(["fixture-camera".to_owned()]);
            ctx.upsert_device(camera_device(ctx, "fixture-camera"));
            ctx.set_state(
                &ctx.device_id("fixture-camera"),
                "motion",
                Value::Bool(true),
            );
            ctx.ready();
            if let Some(ready) = self.ready.lock().unwrap().take() {
                let _ = ready.send(());
            }
            while let Some(command) = ctx.next_command().await {
                reply(&self.client, "fixture", ctx, &cameras, command);
            }
            Ok(())
        })
    }
}

#[tokio::test]
async fn surveillance_switches_are_held_before_mqtt_and_humans_can_still_control_them() {
    let hub = Hub::new(HubOptions::default()).unwrap();
    let (client, mut mqtt) =
        AsyncClient::new(MqttOptions::new("guard-fixture", "127.0.0.1", 1), 16);
    let (ready, ready_rx) = oneshot::channel();
    // Infer the token type without adding a test-only workspace dependency.
    #[allow(clippy::default_trait_access)]
    let task = spawn_driver(
        &hub,
        InstanceId::from("fixture"),
        Arc::new(Fixture {
            client,
            ready: Mutex::new(Some(ready)),
        }),
        Default::default(),
    );
    tokio::time::timeout(Duration::from_secs(2), ready_rx)
        .await
        .unwrap()
        .unwrap();
    for (topic, key, _) in SWITCHES {
        let point = PointId::from(format!("fixture:fixture-camera/{key}"));
        for origin in [Origin::Mcp, Origin::Assistant, Origin::Household] {
            assert!(matches!(
                hub.command(&point, Value::Bool(false), origin, None).await,
                Err(CommandError::NeedsApproval { .. })
            ));
            mqtt.clean();
            assert!(
                mqtt.pending.is_empty(),
                "held surveillance command was published"
            );
        }
        hub.command(&point, Value::Bool(false), Origin::Ui, None)
            .await
            .unwrap();
        mqtt.clean();
        let Some(Request::Publish(publish)) = mqtt.pending.pop_front() else {
            panic!("missing publication")
        };
        assert_eq!(publish.topic, format!("fixture/fixture-camera/{topic}/set"));
        assert_eq!(publish.payload.as_ref(), b"OFF");
        assert!(!publish.retain);
        assert!(mqtt.pending.is_empty());
    }
    assert_eq!(
        hub.state(&PointId::from("fixture:fixture-camera/motion"))
            .unwrap()
            .value,
        Value::Bool(true)
    );
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
}
