use super::*;
use moli_runtime::{Hub, HubOptions, MasterKey};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "moli-recent-start-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn config(&self) -> Config {
        let mut config: Config = toml::from_str("").unwrap();
        config.server.data_dir = self.0.clone();
        config.automations.timezone = "UTC".into();
        config
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn sqlite_default_never_opens_the_recent_database_or_starts_archive_work() {
    let directory = Directory::new();
    let config = directory.config();
    let mut recent = open(&config).await;
    let hub = Hub::new(HubOptions::default()).unwrap();
    let cancel = CancellationToken::new();
    assert!(!recent.selected);
    assert!(recent.store.is_none());
    assert!(export(&config, &hub, &mut recent, &cancel).is_none());
    assert!(!directory.0.join("moli.db").exists());
    assert!(!directory.0.join("tmp").exists());
}

#[tokio::test]
async fn a_failed_recent_open_is_visible_while_the_hub_can_still_run() {
    let directory = Directory::new();
    let mut config = directory.config();
    config.storage.hot_backend = HotBackend::Turso;
    std::fs::write(directory.0.join("moli.db"), b"broken recent database").unwrap();
    let recent = open(&config).await;
    assert!(recent.selected);
    assert!(recent.store.is_none());
    assert!(recent.error.is_some());
    let hub = Hub::new(HubOptions::default()).unwrap();
    assert_eq!(hub.stats().drivers_running, 0);
}

#[tokio::test(flavor = "current_thread")]
async fn an_archive_task_requires_the_configured_vault_secret_and_is_joined_on_cancel() {
    let directory = Directory::new();
    let mut config = directory.config();
    config.storage.hot_backend = HotBackend::Turso;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    config.archive = Some(crate::config::ArchiveConfig {
        url: format!("http://{}", listener.local_addr().unwrap()),
        token_secret: "archive_token".into(),
        ..crate::config::ArchiveConfig::default()
    });
    let hub = Hub::new(HubOptions {
        secrets: Some((
            directory.0.join("secrets.enc"),
            MasterKey::new("11".repeat(32)),
        )),
        ..HubOptions::default()
    })
    .unwrap();
    let mut recent = open(&config).await;
    assert!(recent.store.is_some());
    let cancel = CancellationToken::new();
    assert!(export(&config, &hub, &mut recent, &cancel).is_none());
    assert!(recent.error.is_some());
    hub.store_secret(&"archive".into(), "archive_token", &"x".repeat(32))
        .await
        .unwrap();
    recent.error = None;
    let task = export(&config, &hub, &mut recent, &cancel)
        .expect("the configured vault entry enables the client");
    assert!(recent.archive.is_some());
    assert!(recent.error.is_none());
    // No task can poll on this current-thread runtime before cancellation below.
    cancel.cancel();
    task.await.unwrap();
    drop(listener);
    drop(recent);
    drop(hub);
}

#[tokio::test]
async fn maintenance_refuses_a_running_server_that_owns_another_database() {
    let directory = Directory::new();
    let first = HotStore::open(
        &directory.0.join("first").join("moli.db"),
        "UTC",
        Limits::default(),
    )
    .unwrap();
    let second = HotStore::open(
        &directory.0.join("second").join("moli.db"),
        "UTC",
        Limits::default(),
    )
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut config = directory.config();
    config.server.data_dir = directory.0.join("first");
    config.server.listen = listener.local_addr().unwrap();
    config.storage.hot_backend = HotBackend::Turso;
    let hub = Hub::new(HubOptions::default()).unwrap();
    let options = moli_api::Options {
        recent: moli_api::Recent {
            selected: true,
            store: Some(second.clone()),
            ..moli_api::Recent::default()
        },
        ..moli_api::Options::default()
    };
    let app = moli_api::router(hub, CancellationToken::new(), &options)
        .into_make_service_with_connect_info::<std::net::SocketAddr>();
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let target = directory.0.join("moli.db");
    let requested = target.clone();
    let result = tokio::task::spawn_blocking(move || super::snapshot(&config, &requested))
        .await
        .unwrap();
    server.abort();
    assert!(
        result.is_err(),
        "a different local server must not snapshot the wrong installation"
    );
    assert!(!target.exists());
    drop(first);
    drop(second);
}
