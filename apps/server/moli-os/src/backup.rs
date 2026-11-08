//! Offline, integrity-checked backup of the current file storage.
//! All participating writers hold a shared storage lease; backup and restore
//! hold it exclusively. The master key is never part of an archive.

#[path = "backup/files.rs"]
mod files;
#[path = "backup/format.rs"]
mod format;
#[path = "backup/lease.rs"]
mod lease;
#[path = "backup/transaction.rs"]
mod transaction;

use std::path::Path;

pub use lease::StorageLease;

/// The stable control inode must also survive a demo's data reset.
pub const STORAGE_LOCK: &str = lease::LOCK;

#[cfg(test)]
#[path = "backup_storage_tests.rs"]
mod storage_tests;

pub fn backup(data_dir: &Path, dir: &Path) -> anyhow::Result<()> {
    format::take(data_dir, dir)
}

pub fn check(dir: &Path) -> anyhow::Result<()> {
    let manifest = format::verify(dir)?;
    println!(
        "{}",
        moli_i18n::tr!("backup.verified", count = manifest.files.len())
    );
    Ok(())
}

pub fn restore(data_dir: &Path, dir: &Path, force: bool) -> anyhow::Result<()> {
    transaction::restore(data_dir, dir, force, |_| Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_registry_is_included_in_official_backup_and_restore() {
        let root = std::env::temp_dir().join(format!(
            "moli-migration-backup-{}-{}",
            std::process::id(),
            moli_core::now_ms()
        ));
        let data = root.join("data");
        let saved = root.join("saved");
        let restored = root.join("restored");
        std::fs::create_dir_all(&data).unwrap();
        let original = br#"{"schema":1,"bindings":[]}"#;
        std::fs::write(data.join("migration.json"), original).unwrap();

        backup(&data, &saved).unwrap();
        assert_eq!(
            std::fs::read(saved.join("migration.json")).unwrap(),
            original
        );
        restore(&restored, &saved, false).unwrap();
        assert_eq!(
            std::fs::read(restored.join("migration.json")).unwrap(),
            original
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn auto_h3_backup_keeps_temporal_definitions_and_canonical_values() {
        let root = std::env::temp_dir().join(format!(
            "moli-h3-backup-{}-{}",
            std::process::id(),
            moli_core::now_ms()
        ));
        let data = root.join("data");
        let saved = root.join("saved");
        let fresh = root.join("fresh");
        std::fs::create_dir_all(&data).unwrap();
        let bytes=br#"{"version":1,"values":{"fixture:sample":{"spec":{"format":"datetime","timezone":"Europe/Paris"},"value":"2026-10-25T01:30:00Z"}}}"#;
        std::fs::write(data.join("helper-datetimes.json"), bytes).unwrap();
        backup(&data, &saved).unwrap();
        restore(&fresh, &saved, false).unwrap();
        assert_eq!(
            std::fs::read(fresh.join("helper-datetimes.json")).unwrap(),
            bytes
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn auto_h1_backup_restores_both_delivery_horizons_and_activation_lineages() {
        let root = std::env::temp_dir().join(format!(
            "moli-h1-backup-{}-{}",
            std::process::id(),
            moli_core::now_ms()
        ));
        let data = root.join("data");
        let saved = root.join("saved");
        let fresh = root.join("fresh");
        std::fs::create_dir_all(&data).unwrap();
        let bundle = [
            ("helper-timers.json", br#"{"version":1,"timers":{"fixture:clock":{"generation":1,"pending":true,"audience":[]}},"clients":{}}"#.as_slice()),
            ("automation-occurrences.json", br#"{"version":1,"sources":{"fixture":{"highest":1}},"pending":{}}"#.as_slice()),
            ("automations.json", br#"[{"id":"expiry","activation":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}]"#.as_slice()),
        ];
        for (name, bytes) in bundle {
            std::fs::write(data.join(name), bytes).unwrap();
        }
        backup(&data, &saved).unwrap();
        restore(&fresh, &saved, false).unwrap();
        for (name, bytes) in bundle {
            assert_eq!(std::fs::read(fresh.join(name)).unwrap(), bytes, "{name}");
        }
        std::fs::write(saved.join("helper-timers.json"), b"damaged").unwrap();
        assert!(restore(&root.join("other"), &saved, false).is_err());
        assert!(!root.join("other").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn auto_h2_backup_restores_counter_values_and_receipts_together() {
        let root = std::env::temp_dir().join(format!(
            "moli-h2-backup-{}-{}",
            std::process::id(),
            moli_core::now_ms()
        ));
        let data = root.join("data");
        let saved = root.join("saved");
        let fresh = root.join("fresh");
        std::fs::create_dir_all(&data).unwrap();
        let contents = br#"{"version":1,"values":{"fixture:count":9},"clients":{"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa":{"highest":1,"requests":{"1":{"point":"fixture:count/increment","outcome":"applied"}}}}}"#;
        std::fs::write(data.join("helper-counters.json"), contents).unwrap();
        backup(&data, &saved).unwrap();
        assert_eq!(
            std::fs::read(saved.join("helper-counters.json")).unwrap(),
            contents
        );
        restore(&fresh, &saved, false).unwrap();
        assert_eq!(
            std::fs::read(fresh.join("helper-counters.json")).unwrap(),
            contents
        );
        std::fs::write(saved.join("helper-counters.json"), b"damaged").unwrap();
        assert!(restore(&root.join("other"), &saved, false).is_err());
        assert!(!root.join("other").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn auto_h4_backup_restore_does_not_republish_an_acknowledged_request() {
        use moli_core::{Event, Origin, PointId, Value};
        use moli_runtime::{Hub, HubOptions, StateFile, spawn_driver};
        use std::sync::Arc;
        use std::time::Duration;
        use tokio_util::sync::CancellationToken;

        let root = std::env::temp_dir().join(format!(
            "moli-h4-backup-{}-{}",
            std::process::id(),
            moli_core::now_ms()
        ));
        let data = root.join("data");
        let saved = root.join("saved");
        let fresh = root.join("fresh");
        std::fs::create_dir_all(&data).unwrap();
        // A valid, empty consumer state also belongs to the official backup.
        StateFile::new(Some(data.join("automation-occurrences.json")), 1024 * 1024)
            .write(&serde_json::json!({ "version": 1, "windows": {}, "pending": {} }))
            .await
            .unwrap();
        let point = PointId::from("fixture:button/press");
        let request = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa:1".to_owned();
        for (boot, directory) in [&data, &fresh].into_iter().enumerate() {
            let hub = Hub::new(HubOptions {
                button_state_path: Some(directory.join("button-occurrences.json")),
                ..Default::default()
            })
            .unwrap();
            let cancel = CancellationToken::new();
            let config = serde_json::from_value(serde_json::json!({ "helper": [
                { "id": "button", "name": "Simulated button", "kind": "button" }
            ] }))
            .unwrap();
            spawn_driver(
                &hub,
                "fixture".into(),
                Arc::new(moli_helpers::Helpers::new(config).unwrap()),
                cancel.clone(),
            );
            for _ in 0..200 {
                if hub.device(&"fixture:button".into()).is_some() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            assert!(hub.device(&"fixture:button".into()).is_some());
            let mut events = hub.subscribe();
            hub.command_with_request_id(
                &point,
                Value::Null,
                Origin::Ui,
                None,
                Some(request.clone()),
            )
            .await
            .unwrap();
            let mut published = 0;
            while let Ok(event) = events.try_recv() {
                published += usize::from(matches!(event, Event::Occurrence { .. }));
            }
            assert_eq!(
                published,
                usize::from(boot == 0),
                "a request acknowledged before backup is not new after restore"
            );
            if boot == 0 {
                backup(&data, &saved).unwrap();
                let manifest: serde_json::Value =
                    serde_json::from_slice(&std::fs::read(saved.join("manifest.json")).unwrap())
                        .unwrap();
                for name in ["button-occurrences.json", "automation-occurrences.json"] {
                    assert!(
                        manifest["files"][name].is_u64(),
                        "backup must include {name}"
                    );
                }
                restore(&fresh, &saved, false).unwrap();
                for name in ["button-occurrences.json", "automation-occurrences.json"] {
                    assert_eq!(
                        std::fs::read(data.join(name)).unwrap(),
                        std::fs::read(fresh.join(name)).unwrap()
                    );
                }
            }
            cancel.cancel();
        }
        std::fs::write(saved.join("button-occurrences.json"), b"damaged").unwrap();
        let other = root.join("other");
        assert!(restore(&other, &saved, false).is_err());
        assert!(
            !other.exists(),
            "validate all occurrence files before restoring anything"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_backup_restores_into_an_empty_home() {
        let base = std::env::temp_dir().join(format!("moli-backup-{}", std::process::id()));
        let (data, saved, fresh) = (base.join("data"), base.join("saved"), base.join("fresh"));
        std::fs::create_dir_all(&data).unwrap();
        let db = rusqlite::Connection::open(data.join("history.db")).unwrap();
        db.execute_batch(
            "PRAGMA journal_mode = WAL; CREATE TABLE t (v INTEGER); INSERT INTO t VALUES (42);",
        )
        .unwrap();
        std::fs::write(data.join("labels.toml"), "x = 1\n").unwrap();
        std::fs::write(data.join("assistant-exchanges.jsonl"), "{}\n").unwrap();
        std::fs::create_dir_all(data.join("plan")).unwrap();
        std::fs::write(data.join("plan").join("0123456789abcdef.png"), b"png").unwrap();
        std::fs::write(data.join("plan").join("notes.txt"), b"not a plan").unwrap();

        backup(&data, &saved).unwrap();
        assert!(
            backup(&data, &saved).is_err(),
            "never into a non-empty folder"
        );
        restore(&fresh, &saved, false).unwrap();
        let back = rusqlite::Connection::open(fresh.join("history.db")).unwrap();
        let v: i64 = back.query_row("SELECT v FROM t", [], |r| r.get(0)).unwrap();
        assert_eq!(v, 42);
        assert_eq!(
            std::fs::read_to_string(fresh.join("labels.toml")).unwrap(),
            "x = 1\n"
        );
        assert_eq!(
            std::fs::read_to_string(fresh.join("assistant-exchanges.jsonl")).unwrap(),
            "{}\n",
            "Moli's exchanges come back"
        );
        assert_eq!(
            std::fs::read(fresh.join("plan").join("0123456789abcdef.png")).unwrap(),
            b"png",
            "the plan's images come back"
        );
        assert!(!fresh.join("plan").join("notes.txt").exists());
        assert!(
            restore(&fresh, &saved, false).is_err(),
            "no overwrite without --force"
        );
        restore(&fresh, &saved, true).unwrap();
        // A damaged backup restores nothing.
        std::fs::write(saved.join("labels.toml"), "x = 12345\n").unwrap();
        let other = base.join("other");
        assert!(restore(&other, &saved, false).is_err());
        assert!(!other.join("history.db").exists(), "nothing half-restored");
        drop((db, back));
        let _ = std::fs::remove_dir_all(base);
    }
}

#[cfg(test)]
mod weekly_backup_tests {
    #[test]
    fn auto_h5_backup_keeps_dependency_heads_and_projection_together() {
        let root = std::env::temp_dir().join(format!(
            "moli-h5-backup-{}-{}",
            std::process::id(),
            moli_core::now_ms()
        ));
        let data = root.join("data");
        let saved = root.join("saved");
        let fresh = root.join("fresh");
        std::fs::create_dir_all(&data).unwrap();
        let bytes = br#"{"schema":1,"records":[]}"#;
        std::fs::write(data.join("dependencies.json"), bytes).unwrap();
        super::backup(&data, &saved).unwrap();
        super::restore(&fresh, &saved, false).unwrap();
        assert_eq!(
            std::fs::read(fresh.join("dependencies.json")).unwrap(),
            bytes
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
