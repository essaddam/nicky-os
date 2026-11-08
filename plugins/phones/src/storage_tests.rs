//! Synthetic registries only; never open the installation's phone data.
use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "moli-private-phones-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn path(&self) -> PathBuf {
        self.0.join("phones.json")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn contents() -> File {
    File {
        phones: vec![Phone {
            id: "fixture-phone".into(),
            name: "Fixture".into(),
            platform: "ios".into(),
            model: "fixture-model".into(),
            token_sha256: "0".repeat(64),
            created_ms: 1,
            push_token: Some("fixture-private-push-marker".into()),
            person: None,
        }],
        home: None,
    }
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[cfg(unix)]
#[test]
fn existing_registry_is_private_before_it_is_returned_without_changing_its_contents() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    let bytes = serde_json::to_vec(&contents()).unwrap();
    std::fs::write(fixture.path(), &bytes).unwrap();
    std::fs::set_permissions(fixture.path(), std::fs::Permissions::from_mode(0o644)).unwrap();
    let registry = Registry::open(fixture.path()).unwrap();
    assert_eq!(mode(&fixture.path()), 0o600);
    assert_eq!(std::fs::read(fixture.path()).unwrap(), bytes);
    assert_eq!(registry.phones()[0].id, "fixture-phone");
}

#[cfg(unix)]
#[test]
fn save_does_not_reuse_a_public_temporary_file() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    let registry = Registry::open(fixture.path()).unwrap();
    let tmp = fixture.path().with_extension("json.tmp");
    std::fs::write(&tmp, b"unrelated synthetic content").unwrap();
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644)).unwrap();
    registry.save(&contents()).unwrap();
    assert_eq!(mode(&fixture.path()), 0o600);
    assert_eq!(std::fs::read(&tmp).unwrap(), b"unrelated synthetic content");
    let saved: File = serde_json::from_slice(&std::fs::read(fixture.path()).unwrap()).unwrap();
    assert_eq!(saved.phones[0].push_token, contents().phones[0].push_token);
}

#[test]
fn failed_rename_keeps_the_existing_destination_and_leaves_no_private_temporary_data() {
    let fixture = Fixture::new();
    std::fs::create_dir(fixture.path()).unwrap();
    let sentinel = fixture.path().join("sentinel");
    std::fs::write(&sentinel, b"original").unwrap();
    let registry = Registry {
        path: fixture.path(),
        file: Mutex::new(File::default()),
    };
    assert!(registry.save(&contents()).is_err());
    assert_eq!(std::fs::read(sentinel).unwrap(), b"original");
    assert_eq!(std::fs::read_dir(&fixture.0).unwrap().count(), 1);
}

#[test]
fn replacement_is_complete_and_missing_parent_is_an_error() {
    let fixture = Fixture::new();
    std::fs::write(fixture.path(), b"{\"phones\":[]}").unwrap();
    let registry = Registry::open(fixture.path()).unwrap();
    registry.save(&contents()).unwrap();
    let loaded = Registry::open(fixture.path()).unwrap();
    assert_eq!(loaded.phones().len(), 1);
    let absent = Registry {
        path: fixture.0.join("absent/phones.json"),
        file: Mutex::new(File::default()),
    };
    assert!(absent.save(&contents()).is_err());
    assert_eq!(std::fs::read_dir(&fixture.0).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn the_new_temporary_is_empty_and_private_before_the_first_write() {
    let fixture = Fixture::new();
    let (path, file) = storage::temporary(&fixture.path()).unwrap();
    assert_eq!(file.metadata().unwrap().len(), 0);
    assert_eq!(mode(&path), 0o600);
    drop(file);
    std::fs::remove_file(path).unwrap();
}

#[cfg(unix)]
#[test]
fn existing_owner_access_and_legacy_temporary_permissions_are_repaired() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    let bytes = serde_json::to_vec(&contents()).unwrap();
    std::fs::write(fixture.path(), &bytes).unwrap();
    let legacy = fixture.path().with_extension("json.tmp");
    std::fs::write(&legacy, b"fixture-private-legacy-content").unwrap();
    std::fs::set_permissions(&legacy, std::fs::Permissions::from_mode(0o644)).unwrap();
    std::fs::set_permissions(fixture.path(), std::fs::Permissions::from_mode(0o000)).unwrap();
    let registry = Registry::open(fixture.path()).unwrap();
    assert_eq!(mode(&fixture.path()), 0o600);
    assert_eq!(mode(&legacy), 0o600);
    assert_eq!(std::fs::read(fixture.path()).unwrap(), bytes);
    assert_eq!(
        std::fs::read(legacy).unwrap(),
        b"fixture-private-legacy-content"
    );
    assert_eq!(registry.phones().len(), 1);
}
