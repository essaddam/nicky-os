//! Product-kit contracts prepared for the allocated synthetic vertical, not POC results.
use moli_core::{PointId, Value};
use moli_modules::{
    ModuleContext,
    plan::Module,
    wire::{Frame, nonce},
};
fn fixture() -> ModuleContext {
    ModuleContext::new(
        Module {
            id: "fixture_one".into(),
            kind: "ariston".into(),
            enabled: true,
            source_ref: "source_one".into(),
        },
        nonce().unwrap(),
    )
    .unwrap()
}
#[tokio::test]
async fn t02_t08_fixture_observations_keep_canonical_catalogues_and_source_times() {
    let mut module = fixture();
    let description = module.description().unwrap();
    assert!(!description.devices.is_empty());
    let first = module.observations(0).await.unwrap();
    let again = module.observations(0).await.unwrap();
    assert_eq!(first.len(), again.len());
    assert!(first.iter().zip(&again).all(|(a,b)|matches!((a,b),(Frame::Observe{catalogue:a,source_ms:at,..},Frame::Observe{catalogue:b,source_ms:bt,..}) if a==b && bt>=at)));
}
#[tokio::test]
async fn t06_cancel_before_command_and_duplicate_are_rejected_without_encoding() {
    let mut module = fixture();
    let generation = module.generation.clone();
    let until = moli_core::now_ms() + 3000;
    let cancel = Frame::Cancel {
        v: 1,
        module: "fixture_one".into(),
        generation: generation.clone(),
        id: "once".into(),
        expires_ms: until,
    };
    module.accept(cancel).await.unwrap();
    let point = PointId::new(&module.description().unwrap().devices[0].id, "on");
    let command = Frame::Command {
        v: 1,
        module: "fixture_one".into(),
        generation,
        catalogue: 1,
        id: "once".into(),
        point,
        value: Value::Bool(true),
        expires_ms: until,
    };
    assert!(module.accept(command).await.is_err());
    assert_eq!(module.encoded, 0);
}
#[test]
fn t09_duplicate_source_ownership_is_refused_before_planning_actors() {
    use moli_modules::plan::{Layout, Mode};
    let module = Module {
        id: "one".into(),
        kind: "ariston".into(),
        enabled: true,
        source_ref: "same".into(),
    };
    let layout = Layout {
        mode: Mode::Merged,
        modules: vec![
            module.clone(),
            Module {
                id: "another".into(),
                ..module
            },
        ],
        groups: vec![],
    };
    assert!(layout.plan().is_err());
}
#[tokio::test]
async fn t06_old_expired_and_duplicate_commands_never_reencode() {
    let mut module = fixture();
    let point = PointId::new(&module.description().unwrap().devices[0].id, "on");
    let command = Frame::Command {
        v: 1,
        module: "fixture_one".into(),
        generation: module.generation.clone(),
        catalogue: 1,
        id: "one".into(),
        point: point.clone(),
        value: Value::Bool(true),
        expires_ms: moli_core::now_ms() + 3000,
    };
    let mut expired = command.clone();
    if let Frame::Command { expires_ms, .. } = &mut expired {
        *expires_ms = 0;
    }
    assert!(module.accept(expired).await.is_err());
    let mut old = command.clone();
    if let Frame::Command { generation, .. } = &mut old {
        *generation = "old_generation".into();
    }
    assert!(module.accept(old).await.is_err());
    assert_eq!(module.encoded, 0);
    assert!(module.accept(command.clone()).await.unwrap().is_some());
    assert!(module.accept(command).await.is_err());
    assert_eq!(module.encoded, 1);
}
