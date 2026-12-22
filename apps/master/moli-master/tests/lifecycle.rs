//! Runs the production collector against a private opt-in StateFile witness.
#[path = "../src/supervise.rs"]
pub mod supervise;
use moli_modules::plan::{Boot, Layout, Mode};
use std::time::Duration;
#[tokio::test]
async fn v7_t14_stop_keeps_admitted_business_work_owned_until_real_child_exit() {
    let executable = std::path::PathBuf::from(
        std::env::var_os("MOLI_V7_STOP_FIXTURE")
            .expect("allocated fixture executable/hash required"),
    );
    let root = std::env::temp_dir().join(format!(
        "moli-v7-write-witness-{}",
        moli_modules::wire::nonce().unwrap()
    ));
    std::fs::create_dir(&root).unwrap();
    // The test-only child reads this one variable; production master paths
    // remain hardcoded adjacent executables and accept no HTTP program path.
    let boot = Boot::Core {
        facade_credentials: None,
        services: None,
        port: None,
        credentials: None,
        layout: Layout {
            mode: Mode::Merged,
            modules: vec![],
            groups: vec![],
        },
    };
    let child = supervise::start_with_environment(
        &executable,
        &[],
        &boot,
        true,
        "MOLI_V7_WRITE_WITNESS",
        root.as_os_str(),
    )
    .await
    .unwrap();
    let mut stop = tokio::spawn(async move {
        let mut children = [child];
        supervise::stop(&mut children).await
    });
    let requested = tokio::time::timeout(Duration::from_secs(2), async {
        while !root.join("stop_requested").is_file() {
            tokio::task::yield_now().await;
        }
    })
    .await;
    let held = tokio::time::timeout(Duration::from_millis(50), &mut stop)
        .await
        .is_err();
    std::fs::write(root.join("release"), b"release").unwrap();
    stop.await.unwrap().unwrap();
    let value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("business.json")).unwrap()).unwrap();
    std::fs::remove_dir_all(root).unwrap();
    assert!(requested.is_ok());
    assert!(held);
    assert_eq!(value["committed"], 1);
}
