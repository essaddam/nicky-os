//! Current storage backup regressions. All data is synthetic and local.

use super::{StorageLease, backup, check, restore};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "moli-storage-backup-{}-{}-{}",
            std::process::id(),
            moli_core::now_ms(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write(root: &Path, name: &str, bytes: &[u8]) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn current_authorities_round_trip_together_with_database_totals() {
    let fixture = Fixture::new();
    let data = fixture.path("data");
    let saved = fixture.path("saved");
    let fresh = fixture.path("fresh");
    let bundle: [(&str, &[u8]); 9] = [
        ("moli.toml", b"[guard]\nprotected_rooms = ['Protected fixture']\n"),
        ("people.json", br#"{"people":[{"id":"fixture","name":"Fixture","role":"owner","emails":["user@example.com"],"rooms":[]}],"zones":[],"invites":[{"person":"fixture","expires":9999999999999,"code_hmac":"synthetic"}]}"#),
        ("settings.json", br#"{"language":"en","other":42}"#),
        ("assistant.json", br#"{"voice":"alloy","style":"pose","pace":"normal"}"#),
        ("alarm.json", br#"{"version":1,"runtime":{"mode":"night"},"code_locks":{}}"#),
        ("alarm-profiles.json", br#"{"version":1,"profiles":{"fixture-profile":{"profile":{"name":"Fixture","person":"fixture","can_arm":true,"can_disarm":false,"modes":["night"]},"revoked":false,"slot":"fixture-slot"}}}"#),
        ("automations.json", br#"{"automations":[{"id":"fixture","name":"Fixture","enabled":false,"graph":{"nodes":[],"edges":[]},"activation":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}]}"#),
        ("phones.json", br#"{"phones":[]}"#),
        ("helper-counters.json", br#"{"version":1,"values":{"fixture:count":9},"clients":{}}"#),
    ];
    for (name, bytes) in bundle {
        write(&data, name, bytes);
    }
    let key = moli_runtime::MasterKey::new("11".repeat(32));
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(moli_runtime::set_secret(
            &data.join("secrets.enc"),
            &key,
            "core/invite_key",
            "synthetic-invitation-key",
        ))
        .unwrap();
    let encrypted = std::fs::read(data.join("secrets.enc")).unwrap();
    assert!(encrypted.starts_with(b"MOLISEC1"));
    assert!(
        !encrypted
            .windows(24)
            .any(|s| s == b"synthetic-invitation-key")
    );
    write(&data, "addresses.json", b"learned cache");
    write(&data, "master.key", b"synthetic-key-kept-separately");
    write(
        &data,
        "recordings/settings.json",
        br#"{"until":9999999999999}"#,
    );
    write(&data, "recordings/1-1.wav", b"temporary diagnostic audio");
    for name in ["history.db", "energy.db"] {
        let db = rusqlite::Connection::open(data.join(name)).unwrap();
        db.execute_batch(
            "CREATE TABLE totals (value INTEGER); INSERT INTO totals VALUES (42), (8);",
        )
        .unwrap();
    }

    backup(&data, &saved).unwrap();
    restore(&fresh, &saved, false).unwrap();
    for (name, bytes) in bundle {
        assert_eq!(std::fs::read(fresh.join(name)).unwrap(), bytes, "{name}");
    }
    assert_eq!(std::fs::read(fresh.join("secrets.enc")).unwrap(), encrypted);
    for name in ["history.db", "energy.db"] {
        let db = rusqlite::Connection::open(fresh.join(name)).unwrap();
        assert_eq!(
            db.query_row("SELECT SUM(value) FROM totals", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            50
        );
    }
    for name in [
        "addresses.json",
        "master.key",
        "recordings/settings.json",
        "recordings/1-1.wav",
    ] {
        assert!(!saved.join(name).exists(), "excluded: {name}");
        assert!(!fresh.join(name).exists(), "not exported: {name}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(
            std::fs::metadata(&saved).unwrap().permissions().mode() & 0o777,
            0o700
        );
        for name in [
            "people.json",
            "alarm.json",
            "alarm-profiles.json",
            "secrets.enc",
        ] {
            assert_eq!(
                std::fs::metadata(fresh.join(name))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
    }
}

#[test]
fn equal_size_corruption_is_rejected_before_destination_creation() {
    let fixture = Fixture::new();
    write(&fixture.path("data"), "labels.toml", b"x = 1\n");
    backup(&fixture.path("data"), &fixture.path("saved")).unwrap();
    write(&fixture.path("saved"), "labels.toml", b"x = 2\n");
    assert!(restore(&fixture.path("fresh"), &fixture.path("saved"), false).is_err());
    assert!(!fixture.path("fresh").exists());
}

#[test]
fn a_missing_file_is_rejected_without_touching_existing_state() {
    let fixture = Fixture::new();
    write(&fixture.path("data"), "labels.toml", b"x = 1\n");
    backup(&fixture.path("data"), &fixture.path("saved")).unwrap();
    std::fs::remove_file(fixture.path("saved/labels.toml")).unwrap();
    write(&fixture.path("fresh"), "people.json", b"previous people");
    assert!(restore(&fixture.path("fresh"), &fixture.path("saved"), true).is_err());
    assert_eq!(
        std::fs::read(fixture.path("fresh/people.json")).unwrap(),
        b"previous people"
    );
    assert_eq!(std::fs::read_dir(fixture.path("fresh")).unwrap().count(), 1);
}

#[test]
fn unlisted_paths_in_backup_are_rejected_before_mutation() {
    let fixture = Fixture::new();
    write(&fixture.path("data"), "labels.toml", b"x = 1\n");
    backup(&fixture.path("data"), &fixture.path("saved")).unwrap();
    write(&fixture.path("saved"), "unexpected.json", b"{}");
    assert!(restore(&fixture.path("fresh"), &fixture.path("saved"), true).is_err());
    assert!(!fixture.path("fresh").exists());
}

#[test]
fn invalid_and_historical_manifests_are_rejected_before_mutation() {
    let fixture = Fixture::new();
    write(&fixture.path("data"), "labels.toml", b"x = 1\n");
    backup(&fixture.path("data"), &fixture.path("saved")).unwrap();
    let original = std::fs::read(fixture.path("saved/manifest.json")).unwrap();
    let manifest: serde_json::Value = serde_json::from_slice(&original).unwrap();
    let mut variants = vec![b"{".to_vec()];
    variants.push(
        serde_json::to_vec(&serde_json::json!({
            "files": {"labels.toml": 6}, "taken_ms": 42, "moli_os": "0.1.0"
        }))
        .unwrap(),
    );
    let mut bad = manifest.clone();
    bad["files"]["../labels.toml"] = 6.into();
    variants.push(serde_json::to_vec(&bad).unwrap());
    let mut bad = manifest.clone();
    bad["files"].as_object_mut().unwrap().remove("labels.toml");
    variants.push(serde_json::to_vec(&bad).unwrap());
    let mut bad = manifest;
    bad["taken_ms"] = "invalid".into();
    variants.push(serde_json::to_vec(&bad).unwrap());
    for bytes in variants {
        write(&fixture.path("saved"), "manifest.json", &bytes);
        assert!(restore(&fixture.path("fresh"), &fixture.path("saved"), true).is_err());
        assert!(!fixture.path("fresh").exists());
    }
}

#[test]
fn duplicate_manifest_fields_are_rejected_before_mutation() {
    let fixture = Fixture::new();
    write(&fixture.path("data"), "labels.toml", b"x = 1\n");
    backup(&fixture.path("data"), &fixture.path("saved")).unwrap();
    let path = fixture.path("saved/manifest.json");
    let text = std::fs::read_to_string(&path).unwrap();
    let duplicate = text.replacen('{', "{\"taken_ms\":42,", 1);
    std::fs::write(path, duplicate).unwrap();
    assert!(restore(&fixture.path("fresh"), &fixture.path("saved"), true).is_err());
    assert!(!fixture.path("fresh").exists());
}

#[cfg(unix)]
#[test]
fn symlinked_backup_content_is_never_followed() {
    use std::os::unix::fs::symlink;
    let fixture = Fixture::new();
    write(&fixture.path("data"), "labels.toml", b"x = 1\n");
    backup(&fixture.path("data"), &fixture.path("saved")).unwrap();
    std::fs::remove_file(fixture.path("saved/labels.toml")).unwrap();
    symlink(
        fixture.path("data/labels.toml"),
        fixture.path("saved/labels.toml"),
    )
    .unwrap();
    assert!(restore(&fixture.path("fresh"), &fixture.path("saved"), true).is_err());
    assert!(!fixture.path("fresh").exists());
}

#[test]
fn force_does_not_leave_authorities_absent_from_the_backup() {
    let fixture = Fixture::new();
    write(&fixture.path("data"), "labels.toml", b"x = 1\n");
    backup(&fixture.path("data"), &fixture.path("saved")).unwrap();
    write(&fixture.path("fresh"), "people.json", b"previous people");
    write(&fixture.path("fresh"), "energy.db-wal", b"obsolete wal");
    write(&fixture.path("fresh"), "energy.db-shm", b"obsolete shm");
    write(
        &fixture.path("fresh"),
        "master.key",
        b"existing synthetic key",
    );
    assert!(restore(&fixture.path("fresh"), &fixture.path("saved"), false).is_err());
    restore(&fixture.path("fresh"), &fixture.path("saved"), true).unwrap();
    for name in ["people.json", "energy.db-wal", "energy.db-shm"] {
        assert!(!fixture.path("fresh").join(name).exists(), "stale: {name}");
    }
    assert_eq!(
        std::fs::read(fixture.path("fresh/master.key")).unwrap(),
        b"existing synthetic key"
    );
}

#[test]
fn active_writers_refuse_backup_and_restore_and_keep_the_lock_inode() {
    let fixture = Fixture::new();
    let data = fixture.path("data");
    write(&data, "labels.toml", b"x = 1\n");
    let first = StorageLease::writer(&data).unwrap();
    assert!(first.covers(&data).unwrap());
    let second = StorageLease::writer(&data).unwrap();
    assert!(backup(&data, &fixture.path("refused")).is_err());
    assert!(!fixture.path("refused").exists());
    #[cfg(unix)]
    let inode = {
        use std::os::unix::fs::MetadataExt as _;
        std::fs::metadata(data.join(super::STORAGE_LOCK))
            .unwrap()
            .ino()
    };
    drop((first, second));
    backup(&data, &fixture.path("saved")).unwrap();
    let writer = StorageLease::writer(&data).unwrap();
    assert!(restore(&data, &fixture.path("saved"), true).is_err());
    drop(writer);
    restore(&data, &fixture.path("saved"), true).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        assert_eq!(
            std::fs::metadata(data.join(super::STORAGE_LOCK))
                .unwrap()
                .ino(),
            inode
        );
    }
}

#[test]
#[ignore = "Subprocess helper; invoked by the cross-process lease regression"]
fn lease_child_probe() {
    if let Some(root) = std::env::var_os("MOLI_BACKUP_TEST_ROOT") {
        assert!(StorageLease::writer(Path::new(&root)).is_err());
    }
}

#[test]
fn exclusive_maintenance_refuses_a_writer_in_another_process() {
    let fixture = Fixture::new();
    let lease = super::lease::StorageLease::exclusive(&fixture.path("data")).unwrap();
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["lease_child_probe", "--ignored", "--nocapture"])
        .env("MOLI_BACKUP_TEST_ROOT", fixture.path("data"))
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "{}",
        String::from_utf8_lossy(&child.stdout)
    );
    assert!(String::from_utf8_lossy(&child.stdout).contains("1 passed"));
    drop(lease);
    assert!(StorageLease::writer(&fixture.path("data")).is_ok());
}

#[test]
fn write_and_publication_failures_restore_the_entire_previous_generation() {
    for phase in ["write", "displaced", "publish", "sync", "commit"] {
        let fixture = Fixture::new();
        write(&fixture.path("data"), "people.json", b"new people");
        write(&fixture.path("data"), "labels.toml", b"new labels");
        backup(&fixture.path("data"), &fixture.path("saved")).unwrap();
        for (name, bytes) in [
            ("people.json", b"old people".as_slice()),
            ("labels.toml", b"old labels"),
            ("settings.json", b"old settings"),
            ("energy.db-wal", b"old wal"),
            ("master.key", b"existing key"),
        ] {
            write(&fixture.path("fresh"), name, bytes);
        }
        let mut publishes = 0;
        let result = super::transaction::restore(
            &fixture.path("fresh"),
            &fixture.path("saved"),
            true,
            |at| {
                if at == "publish" {
                    publishes += 1;
                }
                if at == phase && (at != "publish" || publishes == 2) {
                    anyhow::bail!("simulated write failure");
                }
                Ok(())
            },
        );
        assert!(result.is_err(), "{phase}");
        for (name, bytes) in [
            ("people.json", b"old people".as_slice()),
            ("labels.toml", b"old labels"),
            ("settings.json", b"old settings"),
            ("energy.db-wal", b"old wal"),
            ("master.key", b"existing key"),
        ] {
            assert_eq!(
                std::fs::read(fixture.path("fresh").join(name)).unwrap(),
                bytes,
                "{phase}: {name}"
            );
        }
        assert!(!fixture.path("fresh").join(super::lease::MARKER).exists());
        assert!(StorageLease::writer(&fixture.path("fresh")).is_ok());
    }
}

#[test]
fn failed_rollback_fences_all_writers_and_preserves_previous_files() {
    let fixture = Fixture::new();
    write(&fixture.path("data"), "people.json", b"new people");
    backup(&fixture.path("data"), &fixture.path("saved")).unwrap();
    write(&fixture.path("fresh"), "people.json", b"old people");
    write(
        &fixture.path("fresh"),
        "secrets.enc",
        b"old encrypted vault",
    );
    let result =
        super::transaction::restore(&fixture.path("fresh"), &fixture.path("saved"), true, |at| {
            if ["displaced", "rollback"].contains(&at) {
                anyhow::bail!("simulated I/O error");
            }
            Ok(())
        });
    assert!(result.is_err());
    assert!(fixture.path("fresh").join(super::lease::MARKER).is_file());
    assert!(StorageLease::writer(&fixture.path("fresh")).is_err());
    assert!(backup(&fixture.path("fresh"), &fixture.path("refused")).is_err());
    assert!(restore(&fixture.path("fresh"), &fixture.path("saved"), true).is_err());
    let previous = std::fs::read_dir(fixture.path("fresh"))
        .unwrap()
        .map(Result::unwrap)
        .find(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with(".moli-restore-previous-")
        })
        .unwrap()
        .path();
    assert_eq!(
        std::fs::read(previous.join("people.json")).unwrap(),
        b"old people"
    );
    assert_eq!(
        std::fs::read(previous.join("secrets.enc")).unwrap(),
        b"old encrypted vault"
    );
}

fn copy_tree(source: &Path, target: &Path) {
    std::fs::create_dir_all(target).unwrap();
    for entry in std::fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target.join(entry.file_name()));
        } else {
            std::fs::copy(entry.path(), target.join(entry.file_name())).unwrap();
        }
    }
}

#[test]
fn local_remote_copy_and_rotation_keep_a_verified_restorable_generation() {
    let fixture = Fixture::new();
    for generation in ["one", "two"] {
        write(
            &fixture.path("data"),
            "settings.json",
            generation.as_bytes(),
        );
        let source = fixture.path(generation);
        backup(&fixture.path("data"), &source).unwrap();
        let pending = fixture.path("remote/pending");
        copy_tree(&source, &pending);
        check(&pending).unwrap();
        let published = fixture.path("remote").join(generation);
        std::fs::rename(pending, &published).unwrap();
        if generation == "two" {
            check(&published).unwrap();
            std::fs::remove_dir_all(fixture.path("remote/one")).unwrap();
        }
    }
    let kept = fixture.path("remote/two");
    let manifest_before = std::fs::read(kept.join("manifest.json")).unwrap();
    check(&kept).unwrap();
    assert_eq!(
        std::fs::read(kept.join("manifest.json")).unwrap(),
        manifest_before
    );
    restore(&fixture.path("fresh"), &kept, false).unwrap();
    assert_eq!(
        std::fs::read(fixture.path("fresh/settings.json")).unwrap(),
        b"two"
    );
    copy_tree(&kept, &fixture.path("remote/damaged"));
    write(&fixture.path("remote/damaged"), "settings.json", b"bad");
    assert!(check(&fixture.path("remote/damaged")).is_err());
    assert!(check(&kept).is_ok());
}

#[test]
fn restore_turns_recording_off_without_exporting_or_deleting_local_audio() {
    let fixture = Fixture::new();
    write(&fixture.path("data"), "labels.toml", b"x = 1\n");
    backup(&fixture.path("data"), &fixture.path("saved")).unwrap();
    write(
        &fixture.path("fresh"),
        "recordings/settings.json",
        br#"{"until":9999999999999}"#,
    );
    write(
        &fixture.path("fresh"),
        "recordings/1-1.wav",
        b"local diagnostic audio",
    );
    restore(&fixture.path("fresh"), &fixture.path("saved"), true).unwrap();
    assert!(!fixture.path("fresh/recordings/settings.json").exists());
    assert_eq!(
        std::fs::read(fixture.path("fresh/recordings/1-1.wav")).unwrap(),
        b"local diagnostic audio"
    );
}

#[test]
fn current_history_protections_and_energy_costs_survive_the_round_trip() {
    let fixture = Fixture::new();
    let data = fixture.path("data");
    let history = moli_history::Store::open(&data.join("history.db")).unwrap();
    history
        .insert(
            &[(
                "fixture:meter/value".into(),
                moli_core::Value::from(42.0),
                1000,
            )],
            false,
        )
        .unwrap();
    history.set_up_floors(365, 1000).unwrap();
    history.suspend(2000, 1).unwrap();
    let floors = history.floors().unwrap();
    drop(history);
    let config: moli_energy::Config = serde_json::from_value(serde_json::json!({
        "meter": [{ "id": "fixture", "name": "Fixture", "point": "fixture:meter/energy", "role": "grid", "price": 0.25 }]
    })).unwrap();
    let imported = moli_energy::import(
        &data.join("energy.db"),
        &config,
        &[
            moli_energy::ImportRow {
                meter: "fixture".into(),
                hour: 3_600_000,
                kwh: 42.0,
            },
            moli_energy::ImportRow {
                meter: "fixture".into(),
                hour: 7_200_000,
                kwh: 8.0,
            },
        ],
    )
    .unwrap();
    assert_eq!(imported.inserted, 2);
    backup(&data, &fixture.path("saved")).unwrap();
    restore(&fixture.path("fresh"), &fixture.path("saved"), false).unwrap();
    let history = moli_history::Store::open(&fixture.path("fresh/history.db")).unwrap();
    assert_eq!(history.floors().unwrap(), floors);
    assert!(history.suspended().unwrap());
    assert_eq!(
        history
            .series("fixture:meter/value", 0, 3000, 10)
            .unwrap()
            .raw
            .len(),
        1
    );
    let energy = rusqlite::Connection::open(fixture.path("fresh/energy.db")).unwrap();
    let totals: (f64, f64) = energy
        .query_row("SELECT SUM(kwh), SUM(cost) FROM energy_hour", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert!((totals.0 - 50.0).abs() < f64::EPSILON);
    assert!((totals.1 - 12.5).abs() < f64::EPSILON);
}

#[test]
fn a_recent_file_and_the_wal_of_a_killed_process_survive_the_round_trip() {
    use moli_storage::{HotStore, Limits};
    let fixture = Fixture::new();
    let (live, data) = (fixture.path("live"), fixture.path("data"));
    std::fs::create_dir(&live).unwrap();
    std::fs::create_dir(&data).unwrap();
    let hot = HotStore::open(&live.join("moli.db"), "UTC", Limits::default()).unwrap();
    let installation = hot.installation().unwrap();
    let history = moli_history::Store::open_hot(hot.clone()).unwrap();
    let point = moli_core::PointId::from("fixture:meter/value");
    history
        .insert(
            &[
                (point.clone(), moli_core::Value::from(42.0), 1000),
                (point.clone(), moli_core::Value::EnumCode(7), 2000),
            ],
            false,
        )
        .unwrap();
    let config: moli_energy::Config = serde_json::from_value(serde_json::json!({
        "meter": [{ "id": "fixture", "name": "Fixture", "point": "fixture:meter/energy", "role": "grid", "price": 0.25 }]
    }))
    .unwrap();
    let hour = moli_energy::ImportRow {
        meter: "fixture".into(),
        hour: 3_600_000,
        kwh: 42.0,
    };
    moli_energy::import_hot(hot.clone(), &config, &[hour]).unwrap();
    // A killed process never checkpoints. Copied while its writer is idle,
    // both files are exactly what the crash leaves behind.
    for name in ["moli.db", "moli.db-wal"] {
        std::fs::copy(live.join(name), data.join(name)).unwrap();
    }
    assert!(std::fs::metadata(data.join("moli.db-wal")).unwrap().len() > 0);
    drop((history, hot));

    backup(&data, &fixture.path("saved")).unwrap();
    check(&fixture.path("saved")).unwrap();
    assert!(!fixture.path("saved/moli.db-wal").exists());
    restore(&fixture.path("fresh"), &fixture.path("saved"), false).unwrap();

    let hot = HotStore::open(&fixture.path("fresh/moli.db"), "UTC", Limits::default()).unwrap();
    assert_eq!(hot.installation().unwrap(), installation);
    let reader = hot.reader().unwrap();
    let (next, pending, kwh, cost): (i64, i64, f64, f64) = reader
        .query_row(
            "SELECT (SELECT next_seq FROM meta), (SELECT COUNT(*) FROM export_journal), (SELECT SUM(kwh) FROM energy_hour), (SELECT SUM(cost) FROM energy_hour)",
            (),
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(
        (next, pending),
        (4, 3),
        "nothing waiting for the archive is lost"
    );
    assert!((kwh - 42.0).abs() < f64::EPSILON && (cost - 10.5).abs() < f64::EPSILON);
    drop(reader);
    let history = moli_history::Store::open_hot(hot.clone()).unwrap();
    let series = history.series(point.as_str(), 0, 3000, 10).unwrap();
    assert_eq!(
        series.raw,
        [
            (1000, moli_core::Value::Float(42.0)),
            (2000, moli_core::Value::EnumCode(7))
        ]
    );

    // Before the disk was lost, the archive received two operations more. The
    // restored house reuses their numbers: they must never count as archived.
    let later = [3000, 4000, 5000].map(|at| (point.clone(), moli_core::Value::from(1.0), at));
    history.insert(&later, false).unwrap();
    let ahead = moli_storage::journal::ArchiveStatus {
        durable_upto: 5,
        published_upto: 5,
        generation: 1,
    };
    let journal = moli_storage::journal::Journal::new(hot);
    assert!(matches!(
        journal.acknowledge(ahead, 1),
        Err(moli_storage::StorageError::ArchiveAhead)
    ));
    assert_eq!(journal.stats().unwrap().pending_operations, 6);
}

#[test]
fn a_house_without_the_recent_file_keeps_the_manifest_the_previous_version_reads() {
    let fixture = Fixture::new();
    let (saved, fresh) = (fixture.path("saved"), fixture.path("fresh"));
    write(&fixture.path("data"), "labels.toml", b"x = 1\n");
    backup(&fixture.path("data"), &saved).unwrap();
    let read = || -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(saved.join("manifest.json")).unwrap()).unwrap()
    };
    let rewrite = |change: &dyn Fn(&mut Vec<serde_json::Value>)| {
        let mut manifest = read();
        change(manifest["absent"].as_array_mut().unwrap());
        write(
            &saved,
            "manifest.json",
            &serde_json::to_vec(&manifest).unwrap(),
        );
    };
    // That version knows 29 files and two databases, and refuses any other
    // name: this is what makes going back to it possible.
    let absent = read()["absent"].as_array().unwrap().clone();
    assert_eq!(absent.len(), 29 + 2 - 1);
    assert!(!absent.contains(&"moli.db".into()));
    check(&saved).unwrap();
    // As with every absent authority, a newer one never survives beside it,
    // nor does what an interrupted repair left of it.
    let leftovers = [
        "moli.db",
        "moli.db-wal",
        "moli.db.privacy.tmp",
        "moli.db.privacy.tmp-wal",
    ];
    for name in leftovers {
        write(&fresh, name, b"newer recent file");
    }
    assert!(restore(&fresh, &saved, false).is_err());
    restore(&fresh, &saved, true).unwrap();
    for name in leftovers {
        assert!(!fresh.join(name).exists(), "{name}");
    }
    // Naming it as absent stays valid; no other omission is excused.
    rewrite(&|absent| absent.push("moli.db".into()));
    check(&saved).unwrap();
    rewrite(&|absent| absent.retain(|name| name != "people.json"));
    assert!(check(&saved).is_err());
}

#[test]
fn encrypted_sessions_and_invitation_key_reopen_with_the_same_master_key() {
    let fixture = Fixture::new();
    let data = fixture.path("data");
    std::fs::create_dir(&data).unwrap();
    let key = moli_runtime::MasterKey::new("11".repeat(32));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let entries = [
        ("invite_key", "synthetic-invitation-key"),
        ("ui_sessions", "synthetic-pin-sessions"),
        ("person/fixture/password", "synthetic-password-verifier"),
    ];
    runtime.block_on(async {
        for (name, value) in entries {
            moli_runtime::set_secret(
                &data.join("secrets.enc"),
                &key,
                &format!("core/{name}"),
                value,
            )
            .await
            .unwrap();
        }
    });
    backup(&data, &fixture.path("saved")).unwrap();
    restore(&fixture.path("fresh"), &fixture.path("saved"), false).unwrap();
    let hub = moli_runtime::Hub::new(moli_runtime::HubOptions {
        secrets: Some((fixture.path("fresh/secrets.enc"), key)),
        ..Default::default()
    })
    .unwrap();
    for (name, value) in entries {
        assert_eq!(hub.core_secret(name).as_deref(), Some(value));
    }
    assert!(!fixture.path("saved/master.key").exists());
    assert!(!fixture.path("fresh/master.key").exists());
}

#[test]
fn real_stage_file_creation_failure_leaves_live_files_unchanged() {
    let fixture = Fixture::new();
    write(&fixture.path("data"), "labels.toml", b"new labels");
    backup(&fixture.path("data"), &fixture.path("saved")).unwrap();
    write(&fixture.path("fresh"), "labels.toml", b"old labels");
    let result = super::transaction::restore(
        &fixture.path("fresh"),
        &fixture.path("saved"),
        true,
        |phase| {
            if phase == "write" {
                let stage = std::fs::read_dir(fixture.path("fresh"))
                    .unwrap()
                    .map(Result::unwrap)
                    .find(|e| {
                        e.file_name()
                            .to_string_lossy()
                            .starts_with(".moli-restore-stage-")
                    })
                    .unwrap()
                    .path();
                std::fs::create_dir(stage.join("labels.toml")).unwrap();
            }
            Ok(())
        },
    );
    assert!(result.is_err());
    assert_eq!(
        std::fs::read(fixture.path("fresh/labels.toml")).unwrap(),
        b"old labels"
    );
    assert!(!fixture.path("fresh").join(super::lease::MARKER).exists());
}

#[test]
fn sqlite_verification_is_read_only_and_rejects_invalid_database_content() {
    let fixture = Fixture::new();
    write(&fixture.path("data"), "labels.toml", b"x = 1\n");
    let db = rusqlite::Connection::open(fixture.path("data/history.db")).unwrap();
    db.execute_batch("CREATE TABLE t (value); INSERT INTO t VALUES (42);")
        .unwrap();
    drop(db);
    backup(&fixture.path("data"), &fixture.path("saved")).unwrap();
    let names_before: Vec<_> = std::fs::read_dir(fixture.path("saved"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    let bytes_before = std::fs::read(fixture.path("saved/history.db")).unwrap();
    check(&fixture.path("saved")).unwrap();
    assert_eq!(
        std::fs::read(fixture.path("saved/history.db")).unwrap(),
        bytes_before
    );
    assert_eq!(
        std::fs::read_dir(fixture.path("saved")).unwrap().count(),
        names_before.len()
    );
    assert!(!fixture.path("saved/history.db-wal").exists());
    assert!(!fixture.path("saved/history.db-shm").exists());
    write(
        &fixture.path("saved"),
        "history.db",
        b"not a SQLite database",
    );
    let (size, hash) = super::files::digest(&fixture.path("saved/history.db")).unwrap();
    let path = fixture.path("saved/manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    manifest["files"]["history.db"] = size.into();
    manifest["sha256"]["history.db"] = hash.into();
    std::fs::write(path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert!(restore(&fixture.path("fresh"), &fixture.path("saved"), true).is_err());
    assert!(!fixture.path("fresh").exists());
}

#[test]
fn an_existing_backup_subdirectory_is_not_recursively_included() {
    let fixture = Fixture::new();
    let data = fixture.path("data");
    write(&data, "labels.toml", b"x = 1\n");
    for name in ["backup/one", "backup/two"] {
        backup(&data, &data.join(name)).unwrap();
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(data.join(name).join("manifest.json")).unwrap())
                .unwrap();
        assert_eq!(manifest["files"].as_object().unwrap().len(), 1);
    }
    assert!(backup(&data, &data.join("people.json")).is_err());
    assert!(backup(&data, &data.join("plan/backup")).is_err());
}
