//! The real demo reset must preserve the storage lease acquired by startup.

use super::{Config, DEMO_MARKER, backup, demo_fresh};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

struct Demo {
    root: PathBuf,
    config: Config,
}

impl Demo {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "moli-backup-demo-{}-{}-{}",
            std::process::id(),
            moli_core::now_ms(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&root).unwrap();
        let data = root.join("data");
        let seed = root.join("seed");
        std::fs::create_dir(&seed).unwrap();
        std::fs::write(seed.join("home.json"), b"{\"fixture\":true}").unwrap();
        let path = root.join("moli.toml");
        std::fs::write(
            &path,
            format!(
                "[server]\ndemo = true\ndata_dir = {}\ndemo_seed = {}\n",
                serde_json::to_string(&data).unwrap(),
                serde_json::to_string(&seed).unwrap()
            ),
        )
        .unwrap();
        Self {
            root,
            config: Config::load(&path).unwrap(),
        }
    }

    fn data(&self) -> &Path {
        &self.config.server.data_dir
    }

    fn maintenance_refused(&self) {
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "backup_demo_tests::demo_maintenance_child_probe",
                "--exact",
                "--ignored",
                "--nocapture",
            ])
            .env("MOLI_BACKUP_DEMO_TEST_ROOT", &self.root)
            .output()
            .unwrap();
        assert!(
            child.status.success(),
            "{}",
            String::from_utf8_lossy(&child.stdout)
        );
        assert!(String::from_utf8_lossy(&child.stdout).contains("1 passed"));
        assert!(!self.root.join("refused").exists());
    }
}

impl Drop for Demo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
#[ignore = "Subprocess helper for the live demo lease regression"]
fn demo_maintenance_child_probe() {
    if let Some(root) = std::env::var_os("MOLI_BACKUP_DEMO_TEST_ROOT") {
        let root = Path::new(&root);
        assert!(backup::backup(&root.join("data"), &root.join("refused")).is_err());
    }
}

#[test]
fn a_new_demo_accepts_only_its_startup_lease_as_empty() {
    let fixture = Demo::new();
    let _lease = backup::StorageLease::writer(fixture.data()).unwrap();
    demo_fresh(&fixture.config).unwrap();
    assert!(fixture.data().join(DEMO_MARKER).is_file());
    assert_eq!(
        std::fs::read(fixture.data().join("home.json")).unwrap(),
        b"{\"fixture\":true}"
    );
    fixture.maintenance_refused();
}

#[cfg(unix)]
#[test]
fn resetting_an_existing_demo_keeps_the_same_locked_inode() {
    use std::os::unix::fs::MetadataExt as _;
    let fixture = Demo::new();
    let _lease = backup::StorageLease::writer(fixture.data()).unwrap();
    std::fs::write(fixture.data().join(DEMO_MARKER), b"fixture demo").unwrap();
    std::fs::write(fixture.data().join("state.json"), b"old fixture state").unwrap();
    let path = fixture.data().join(backup::STORAGE_LOCK);
    let before = std::fs::metadata(&path).unwrap().ino();
    demo_fresh(&fixture.config).unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().ino(), before);
    assert!(!fixture.data().join("state.json").exists());
    fixture.maintenance_refused();
}

#[cfg(unix)]
#[test]
fn a_seed_cannot_replace_the_live_storage_control_file() {
    use std::os::unix::fs::MetadataExt as _;
    let fixture = Demo::new();
    let _lease = backup::StorageLease::writer(fixture.data()).unwrap();
    std::fs::write(fixture.data().join(DEMO_MARKER), b"fixture demo").unwrap();
    std::fs::write(
        fixture.root.join("seed/.moli-storage.lock"),
        b"not a live lease",
    )
    .unwrap();
    let path = fixture.data().join(backup::STORAGE_LOCK);
    let before = std::fs::metadata(&path).unwrap().ino();
    demo_fresh(&fixture.config).unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().ino(), before);
    assert!(std::fs::read(&path).unwrap().is_empty());
    fixture.maintenance_refused();
}

#[test]
fn the_lease_does_not_make_a_foreign_data_directory_a_demo() {
    let fixture = Demo::new();
    let _lease = backup::StorageLease::writer(fixture.data()).unwrap();
    std::fs::write(
        fixture.data().join("people.json"),
        b"foreign fictional data",
    )
    .unwrap();
    assert!(demo_fresh(&fixture.config).is_err());
    assert_eq!(
        std::fs::read(fixture.data().join("people.json")).unwrap(),
        b"foreign fictional data"
    );
    assert!(!fixture.data().join(DEMO_MARKER).exists());
}
