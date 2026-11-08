//! Private approval payloads keep the existing decision/target checks.
use moli_core::{Access, Device, InstanceId, Kind, Origin, PointId, PointSpec, Semantic, Value};
use moli_runtime::{
    ApprovalError, BoxFuture, CommandError, Driver, DriverCtx, Hub, HubOptions, spawn_driver,
};
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

struct Fixture(
    mpsc::UnboundedSender<Value>,
    std::sync::Mutex<Option<oneshot::Sender<()>>>,
);
impl Driver for Fixture {
    fn kind(&self) -> &'static str {
        "alexa"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            ctx.upsert_device(Device {
                id: ctx.device_id("account"),
                instance: ctx.instance().clone(),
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
            ctx.ready();
            if let Some(ready) = self.1.lock().unwrap().take() {
                let _ = ready.send(());
            }
            while let Some(command) = ctx.next_command().await {
                assert!(
                    !format!("{command:?}").contains("fixture-private"),
                    "private input in CommandRequest Debug"
                );
                self.0.send(command.value.clone()).unwrap();
                command.reply(Ok(()));
            }
            Ok(())
        })
    }
}

async fn pending(hub: &Hub, point: &PointId, value: &str) -> u64 {
    match hub
        .command(point, Value::from(value), Origin::Mcp, None)
        .await
    {
        Err(CommandError::NeedsApproval { id, .. }) => id,
        other => panic!("expected private approval, got {other:?}"),
    }
}

#[tokio::test]
async fn superseded_denied_and_mismatched_private_approvals_never_replay_the_wrong_input() {
    let mut options = HubOptions::default();
    options.guard.protect_unassigned = true;
    let hub = Hub::new(options).unwrap();
    let (tx, mut values) = mpsc::unbounded_channel();
    let (ready, ready_rx) = oneshot::channel();
    let task = spawn_driver(
        &hub,
        InstanceId::from("fixture"),
        Arc::new(Fixture(tx, std::sync::Mutex::new(Some(ready)))),
        CancellationToken::new(),
    );
    ready_rx.await.unwrap();
    let point = PointId::from("fixture:account/sign_in");
    let first = pending(&hub, &point, "fixture-private-first").await;
    let second = pending(&hub, &point, "fixture-private-second").await;
    assert_ne!(first, second);
    assert_eq!(hub.approvals().len(), 1);
    assert_eq!(hub.approvals()[0].value, Value::Null);
    assert!(matches!(
        hub.resolve_approval(first, &point, true, Origin::Ui, None)
            .await,
        Err(ApprovalError::Unknown)
    ));
    assert!(matches!(
        hub.resolve_approval(
            second,
            &PointId::from("fixture:wrong/sign_in"),
            true,
            Origin::Ui,
            None
        )
        .await,
        Err(ApprovalError::Mismatch)
    ));
    assert!(matches!(
        hub.resolve_approval(second, &point, true, Origin::Api, None)
            .await,
        Err(ApprovalError::HumanOnly)
    ));
    hub.resolve_approval(second, &point, true, Origin::Ui, None)
        .await
        .unwrap();
    assert_eq!(
        values.try_recv().unwrap(),
        Value::from("fixture-private-second")
    );
    let third = pending(&hub, &point, "fixture-private-third").await;
    hub.resolve_approval(third, &point, false, Origin::Ui, None)
        .await
        .unwrap();
    assert!(hub.approvals().is_empty());
    assert!(values.try_recv().is_err());
    let public = serde_json::to_string(&hub.journal(20)).unwrap();
    for value in [
        "fixture-private-first",
        "fixture-private-second",
        "fixture-private-third",
    ] {
        assert!(!public.contains(value));
    }
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
}
