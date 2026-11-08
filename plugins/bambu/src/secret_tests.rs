//! A latent Debug hazard, reproduced with a fake code and no TLS connection.
use super::*;
use moli_core::InstanceId;
use moli_runtime::{Hub, HubOptions, spawn_driver};
use std::fmt::Write as _;
use std::sync::Mutex;
use tokio::sync::oneshot;

struct Fixture(Mutex<Option<oneshot::Sender<String>>>);

impl Driver for Fixture {
    fn kind(&self) -> &'static str {
        "bambu"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let config = Config {
                host: "127.0.0.1".into(),
                serial: "fixture-printer".into(),
                name: None,
            };
            let tls = PinnedTls::new(Some("11".repeat(32)))?;
            let options = mqtt_options(ctx, &config, "fixture-bambu-private-marker".into(), &tls);
            let credentials = options.0.credentials().unwrap();
            assert_eq!(credentials.username, "bblp");
            assert_eq!(credentials.password, "fixture-bambu-private-marker");
            assert_eq!(options.0.broker_address(), ("127.0.0.1".into(), 8883));
            assert_eq!(options.0.keep_alive(), Duration::from_secs(30));
            let mut rendered = format!("{options:?}");
            let (_client, events) = options.into_client();
            let _ = write!(rendered, "{events:?}");
            if let Some(sender) = self.0.lock().unwrap().take() {
                let _ = sender.send(rendered);
            }
            ctx.cancelled().await;
            Ok(())
        })
    }
}

#[tokio::test]
async fn access_code_is_not_exposed_by_the_native_mqtt_configuration_debug() {
    let hub = Hub::new(HubOptions::default()).unwrap();
    let (tx, rx) = oneshot::channel();
    // No direct tokio-util dependency is needed just to infer this token type.
    #[allow(clippy::default_trait_access)]
    let task = spawn_driver(
        &hub,
        InstanceId::from("fixture"),
        Arc::new(Fixture(Mutex::new(Some(tx)))),
        Default::default(),
    );
    let rendered = tokio::time::timeout(Duration::from_secs(2), rx)
        .await
        .unwrap()
        .unwrap();
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    assert!(
        !rendered.contains("fixture-bambu-private-marker"),
        "Debug exposed a synthetic access code"
    );
}
