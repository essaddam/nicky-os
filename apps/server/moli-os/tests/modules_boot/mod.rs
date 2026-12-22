//! Included by the real server binary: configuration fails before storage opens.
use super::*;
#[test]
fn v7_facade_accepts_existing_driver_without_opening_storage() {
    let config: Config = toml::from_str(
        "[modules]\nmode='merged'\nmodules=[]\n[[driver]]\nid='local_helpers'\nkind='helpers'\n",
    )
    .unwrap();
    assert!(modules::validate(&config).is_ok());
}

#[test]
fn v7_t09_invalid_ownership_or_group_leaves_the_core_storage_absent() {
    let root = std::env::temp_dir().join(format!(
        "moli-v7-invalid-{}",
        moli_modules::wire::nonce().unwrap()
    ));
    std::fs::create_dir(&root).unwrap();
    let data = root.join("data");
    let head = format!(
        "[server]\ndata_dir={}\n",
        toml::Value::String(data.to_string_lossy().into_owned())
    );
    let duplicate = "[modules]\nmode='merged'\n[[modules.modules]]\nid='one'\nkind='ariston'\nsource_ref='same'\n[[modules.modules]]\nid='two'\nkind='ariston'\nsource_ref='same'\n";
    let group = "[modules]\nmode='grouped'\n[[modules.modules]]\nid='one'\nkind='ariston'\nsource_ref='one'\n[[modules.groups]]\nid='group'\nmodules=['missing']\n";
    for body in [duplicate, group] {
        let path = root.join("invalid.toml");
        std::fs::write(&path, format!("{head}{body}")).unwrap();
        assert!(Config::load(&path).is_err());
        assert!(
            !data.exists(),
            "no lease, Hub or vault at a configuration rejection"
        );
    }
    std::fs::remove_dir_all(root).unwrap();
}
