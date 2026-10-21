use moli_history::{Family, HotBackend, StorageConfig};

#[test]
fn selecting_the_hot_backend_preserves_the_configured_retention() {
    for backend in ["sqlite", "turso"] {
        let parsed = toml::from_str::<StorageConfig>(&format!("hot_backend = '{backend}'"));
        assert!(parsed.is_ok(), "known backend {backend}: {parsed:?}");
        let (_, retention) = parsed.unwrap().compile(30).unwrap();
        assert_eq!(retention.days("fixture:state/value", Family::States), 30);
        assert_eq!(retention.days("fixture:power/value", Family::Power), 30);
    }
}

#[test]
fn an_unknown_hot_backend_is_refused() {
    assert!(toml::from_str::<StorageConfig>("hot_backend = 'remote'").is_err());
}

#[test]
fn sqlite_remains_the_default_backend() {
    let parsed: StorageConfig = toml::from_str("").unwrap();
    assert_eq!(parsed.hot_backend, HotBackend::Sqlite);
}
