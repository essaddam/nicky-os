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

#[test]
fn a_core_waits_for_the_file_an_import_is_about_to_let_go() {
    let directory = Directory::new();
    let path = directory.0.join("moli.db");
    let limits = Limits::default();
    let held = HotStore::open(&path, "UTC", limits).unwrap();
    assert!(wait_for(&path, "UTC", limits, Duration::ZERO).is_err());
    let import = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(250));
        drop(held);
    });
    wait_for(&path, "UTC", limits, Duration::from_secs(30)).unwrap();
    import.join().unwrap();
}

#[test]
fn an_older_history_is_never_hidden_behind_an_empty_recent_file() {
    let directory = Directory::new();
    let mut config = directory.config();
    config.storage.hot_backend = HotBackend::Turso;
    assert!(!unmigrated(&directory.0), "a new house may start on Turso");
    for name in ["history.db", "energy.db"] {
        std::fs::write(directory.0.join(name), b"older database").unwrap();
        assert_eq!(
            prepare_environment(&config).unwrap_err().to_string(),
            moli_i18n::tr!("serveur.archive.reprise_absente")
        );
        assert!(!directory.0.join("moli.db").exists());
        assert!(!directory.0.join(TMP).exists());
        // SQLite never asks.
        prepare_environment(&directory.config()).unwrap();
        std::fs::remove_file(directory.0.join(name)).unwrap();
    }
    std::fs::write(directory.0.join("history.db"), b"older database").unwrap();
    std::fs::write(directory.0.join("moli.db"), b"already on Turso").unwrap();
    assert!(!unmigrated(&directory.0));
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
async fn an_import_refuses_a_running_server_that_owns_another_database() {
    let directory = Directory::new();
    let [first, second] = ["first", "second"].map(|name| {
        let path = directory.0.join(name).join("moli.db");
        HotStore::open(&path, "UTC", Limits::default()).unwrap()
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let energy: moli_energy::Config = serde_json::from_value(serde_json::json!({
        "timezone": "UTC",
        "meter": [{"id":"total","name":"Total","point":"fixture:meter/e","role":"total"}]
    }))
    .unwrap();
    let mut config = directory.config();
    config.server.data_dir = directory.0.join("first");
    config.server.listen = listener.local_addr().unwrap();
    config.storage.hot_backend = HotBackend::Turso;
    config.energy = Some(energy.clone());
    let hub = Hub::new(HubOptions::default()).unwrap();
    let cancel = CancellationToken::new();
    let (metered, metering) =
        moli_energy::Energy::start_hot(&hub, second.clone(), energy, cancel.clone()).unwrap();
    let options = moli_api::Options {
        energy: Some(metered),
        recent: moli_api::Recent {
            selected: true,
            store: Some(second.clone()),
            ..moli_api::Recent::default()
        },
        ..moli_api::Options::default()
    };
    let app = moli_api::router(hub, cancel.clone(), &options)
        .into_make_service_with_connect_info::<std::net::SocketAddr>();
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let result = tokio::task::spawn_blocking(move || {
        super::import(
            &config,
            &[moli_energy::ImportRow {
                meter: "total".into(),
                hour: 3_600_000,
                kwh: 1.0,
            }],
        )
    })
    .await
    .unwrap();
    server.abort();
    cancel.cancel();
    metering.await.unwrap();
    assert!(
        result.is_err(),
        "a different local server must not receive another installation's hours"
    );
    for store in [&first, &second] {
        let hours: i64 = store
            .reader()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM energy_hour", (), |row| row.get(0))
            .unwrap();
        assert_eq!(hours, 0);
    }
}

#[test]
fn only_an_empty_spill_directory_is_ignored_when_a_demo_house_starts() {
    let directory = Directory::new();
    let tmp = directory.0.join(TMP);
    assert!(!is_unused_tmp(&tmp));
    std::fs::create_dir(&tmp).unwrap();
    assert!(is_unused_tmp(&tmp));
    assert!(!is_unused_tmp(&directory.0));
    std::fs::write(tmp.join("kept"), b"synthetic").unwrap();
    assert!(!is_unused_tmp(&tmp));
}

#[test]
fn a_build_without_the_engine_says_what_it_leaves_unread_and_stops_no_house() {
    let turso = "[storage]\nhot_backend = \"turso\"\n";
    let sqlite = "[storage]\nhot_backend = \"sqlite\"\n";
    let other = "[server]\nlisten = \"127.0.0.1:0\"\n";
    // The configuration in the backup, whether it takes the place of the one
    // Moli reads, and whether it is refused there.
    for (config, replaced, refused) in [
        (Some(turso), true, true),
        (Some(turso), false, false),
        (Some(sqlite), true, false),
        (Some(other), true, false),
        (None, true, false),
        (Some("not a configuration"), true, false),
    ] {
        let backup = Directory::new();
        if let Some(text) = config {
            std::fs::write(backup.0.join("moli.toml"), text).unwrap();
        }
        let case = format!("{config:?} {replaced}");
        for unread in [false, true] {
            if unread {
                std::fs::write(backup.0.join("moli.db"), "").unwrap();
            }
            let word = restorable(&backup.0, replaced, false);
            assert_eq!(word.is_err(), refused, "{case}");
            assert_eq!(word.is_ok_and(|word| word.is_some()), unread && !refused);
            assert_eq!(restorable(&backup.0, replaced, true).unwrap(), None);
        }
    }
}
