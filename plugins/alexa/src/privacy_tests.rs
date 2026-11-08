//! Exercise the actual account point and Hub sinks with a fake callback URL.
use super::*;
use moli_core::{Event, InstanceId, Origin, PointId};
use moli_runtime::{Hub, HubOptions, spawn_driver};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;

struct FixturePath(PathBuf);
impl Drop for FixturePath {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Fixture {
    ready: Mutex<Option<oneshot::Sender<()>>>,
    private_inputs: Arc<Mutex<Vec<Value>>>,
}

impl Driver for Fixture {
    fn kind(&self) -> &'static str {
        "alexa"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            ctx.upsert_device(account_device(ctx, &ctx.device_id("account")));
            ctx.ready();
            if let Some(ready) = self.ready.lock().unwrap().take() {
                let _ = ready.send(());
            }
            while let Some(command) = ctx.next_command().await {
                self.private_inputs
                    .lock()
                    .unwrap()
                    .push(command.value.clone());
                command.reply(Ok(()));
            }
            Ok(())
        })
    }
}

#[tokio::test]
async fn pasted_callback_reaches_the_driver_but_not_the_public_journal_or_event() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = FixturePath(
        std::env::temp_dir().join(format!("moli-alexa-privacy-{}-{stamp}", std::process::id())),
    );
    std::fs::create_dir(&directory.0).unwrap();
    let journal = directory.0.join("journal.jsonl");
    let hub = Hub::new(HubOptions {
        journal_path: Some(journal.clone()),
        ..HubOptions::default()
    })
    .unwrap();
    let mut events = hub.subscribe();
    let inputs = Arc::new(Mutex::new(Vec::new()));
    let (ready, ready_rx) = oneshot::channel();
    #[allow(clippy::default_trait_access)]
    let task = spawn_driver(
        &hub,
        InstanceId::from("fixture"),
        Arc::new(Fixture {
            ready: Mutex::new(Some(ready)),
            private_inputs: Arc::clone(&inputs),
        }),
        Default::default(),
    );
    tokio::time::timeout(Duration::from_secs(2), ready_rx)
        .await
        .unwrap()
        .unwrap();
    let marker = "fixture-alexa-private-callback-marker";
    let url =
        format!("https://www.amazon.com/ap/maplanding?openid.oa2.authorization_code={marker}");
    hub.command(
        &PointId::from("fixture:account/sign_in"),
        Value::from(url.as_str()),
        Origin::Ui,
        None,
    )
    .await
    .unwrap();
    assert_eq!(
        inputs.lock().unwrap().as_slice(),
        &[Value::from(url.as_str())]
    );
    let memory = serde_json::to_string(&hub.journal(10)).unwrap();
    let mut serialized_events = String::new();
    while let Ok(event) = events.try_recv() {
        if matches!(event, Event::Journal { .. }) {
            serialized_events.push_str(&serde_json::to_string(&event).unwrap());
        }
    }
    let mut disk = String::new();
    for _ in 0..200 {
        disk = std::fs::read_to_string(&journal).unwrap_or_default();
        if !disk.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    assert!(
        !disk.is_empty(),
        "journal writer did not persist the fixture"
    );
    assert!(!serialized_events.is_empty());
    for (name, sink) in [
        ("journal memory", memory),
        ("journal disk", disk),
        ("event serialization", serialized_events),
    ] {
        assert!(!sink.contains(marker), "fake callback reached {name}");
    }
}
