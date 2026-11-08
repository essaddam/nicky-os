//! Real Echo metadata and Hub, with an in-memory sink for native operations.
use super::*;
use moli_core::{InstanceId, Origin, PointId};
use moli_runtime::{CommandError, Hub, HubOptions, spawn_driver};
use serde_json::Value as Json;
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, oneshot};

fn speaker() -> Echo {
    Echo {
        serial: "fixture-speaker".into(),
        device_type: "fixture-type".into(),
        name: "Fixture".into(),
        family: "ECHO".into(),
        group: false,
        members: Vec::new(),
        online: true,
    }
}

struct Fixture {
    sent: mpsc::UnboundedSender<Json>,
    ready: Mutex<Option<oneshot::Sender<()>>>,
}

impl Driver for Fixture {
    fn kind(&self) -> &'static str {
        "alexa"
    }

    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let echo = speaker();
            let id = ctx.device_id(&echo.serial);
            ctx.upsert_device(echo::device(ctx, &id, &echo));
            ctx.ready();
            if let Some(ready) = self.ready.lock().unwrap().take() {
                let _ = ready.send(());
            }
            while let Some(command) = ctx.next_command().await {
                let payload = match (&*command.key, &command.value) {
                    ("command", Value::Text(words)) => {
                        api::text_command(&echo, "fixture", "fr-FR", words)
                    }
                    ("volume", value) => {
                        // The real Hub validates and normalizes this 0..100 numeric point.
                        #[allow(clippy::cast_possible_truncation)]
                        let level = value.as_f64().unwrap().round() as i64;
                        api::volume(&echo, "fixture", "fr-FR", level)
                    }
                    ("say", Value::Text(words)) => api::speak(&echo, "fixture", "fr-FR", words),
                    _ => panic!("unexpected synthetic command"),
                };
                self.sent.send(payload).unwrap();
                command.reply(Ok(()));
            }
            Ok(())
        })
    }
}

#[tokio::test]
async fn free_voice_commands_require_approval_but_volume_and_speech_stay_available() {
    let hub = Hub::new(HubOptions::default()).unwrap();
    let (sent, mut operations) = mpsc::unbounded_channel();
    let (ready, ready_rx) = oneshot::channel();
    // Infer the token type without adding a test-only workspace dependency.
    #[allow(clippy::default_trait_access)]
    let task = spawn_driver(
        &hub,
        InstanceId::from("fixture"),
        Arc::new(Fixture {
            sent,
            ready: Mutex::new(Some(ready)),
        }),
        Default::default(),
    );
    tokio::time::timeout(Duration::from_secs(2), ready_rx)
        .await
        .unwrap()
        .unwrap();
    let command = PointId::from("fixture:fixture-speaker/command");
    for origin in [
        Origin::Assistant,
        Origin::Mcp,
        Origin::Api,
        Origin::Household,
    ] {
        assert!(matches!(
            hub.command(&command, Value::from("open the door"), origin, None)
                .await,
            Err(CommandError::NeedsApproval { .. })
        ));
        assert!(
            operations.try_recv().is_err(),
            "held command reached the transport"
        );
    }
    hub.command(&command, Value::from("fixture command"), Origin::Ui, None)
        .await
        .unwrap();
    assert_eq!(operations.try_recv().unwrap()["type"], "Alexa.TextCommand");
    for (key, value, expected) in [
        ("volume", Value::Int(25), "Alexa.DeviceControls.Volume"),
        ("say", Value::from("hello"), "Alexa.Speak"),
    ] {
        hub.command(
            &PointId::from(format!("fixture:fixture-speaker/{key}")),
            value,
            Origin::Assistant,
            None,
        )
        .await
        .unwrap();
        assert_eq!(operations.try_recv().unwrap()["type"], expected);
    }
    assert!(operations.try_recv().is_err());
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
}
