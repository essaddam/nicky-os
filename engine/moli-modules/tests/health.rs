//! Contact proofs are local to an incarnation, never inferred from wall dates.
use anyhow::Result;
use moli_core::{Device, PointId, Value};
use moli_modules::{
    Adapter, BoxFuture, Command, ModuleContext, Observation,
    fixtures::synthetic::Synthetic,
    health::{Cadence, Health, MAX_HEARTBEAT_MS, MAX_PERIOD_MS},
    plan::Module,
    services::Services,
    wire::{Frame, Issue, nonce},
};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

struct CachedProvider {
    revision: Arc<AtomicU64>,
    heartbeat_ms: u64,
}
impl Adapter for CachedProvider {
    fn health(&self) -> Health {
        Health {
            heartbeat_ms: self.heartbeat_ms,
            ..Health::default()
        }
    }
    fn take_description(&mut self) -> Vec<Device> {
        vec![Synthetic::new("sample").device("device")]
    }
    fn observe(&self, _: u64) -> BoxFuture<'_, Result<Vec<Observation>>> {
        Box::pin(async move {
            Ok(vec![Observation {
                revision: Some(self.revision.load(Ordering::Acquire)),
                point: "sample:device/on".into(),
                value: Value::Bool(true),
            }])
        })
    }
    fn execute<'a>(&'a self, _: Command, _: &'a Services) -> BoxFuture<'a, Result<Issue>> {
        Box::pin(async { Ok(Issue::NotSent) })
    }
}
fn context(revision: Arc<AtomicU64>) -> ModuleContext {
    ModuleContext::with_adapter(
        Module {
            id: "sample".into(),
            kind: "cache".into(),
            enabled: true,
            source_ref: "fixture".into(),
        },
        nonce().unwrap(),
        Box::new(CachedProvider {
            revision,
            heartbeat_ms: 10_000,
        }),
        Services::unavailable("sample"),
    )
    .unwrap()
}
fn proof(frames: &[Frame]) -> (u64, u64) {
    frames
        .iter()
        .find_map(|frame| {
            if let Frame::Observe {
                contact, sequence, ..
            } = frame
            {
                Some((*contact, *sequence))
            } else {
                None
            }
        })
        .unwrap()
}
#[tokio::test]
async fn polling_the_same_provider_revision_does_not_manufacture_a_new_contact() {
    let revision = Arc::new(AtomicU64::new(900));
    let mut context = context(revision.clone());
    let initial = context.observations(0).await.unwrap();
    let first = proof(&initial);
    assert!(
        initial
            .iter()
            .all(|frame| !matches!(frame, Frame::Observe { cached: true, .. }))
    );
    let initial_source = initial
        .iter()
        .find_map(|frame| {
            if let Frame::Observe { source_ms, .. } = frame {
                Some(*source_ms)
            } else {
                None
            }
        })
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    let repeated = context.observations(1).await.unwrap();
    let repeated_source = repeated
        .iter()
        .find_map(|frame| {
            if let Frame::Observe { source_ms, .. } = frame {
                Some(*source_ms)
            } else {
                None
            }
        })
        .unwrap();
    assert_eq!(
        repeated_source, initial_source,
        "a cached provider record keeps its original source timestamp"
    );
    assert!(
        repeated
            .iter()
            .all(|frame| !matches!(frame, Frame::Observe { cached: false, .. }))
    );
    let cached = proof(&repeated);
    assert_eq!(first.0, cached.0);
    assert!(cached.1 > first.1);
    let repair = context
        .resynchronize("same_record".into(), false, moli_core::now_ms() + 2000)
        .await
        .unwrap();
    assert!(
        repair
            .iter()
            .filter_map(|frame| if let Frame::Observe { source_ms, .. } = frame {
                Some(*source_ms)
            } else {
                None
            })
            .all(|source| source == initial_source)
    );
    // The source clock can move backwards; the source attests a changed record.
    revision.store(1, Ordering::Release);
    let new = proof(&context.observations(2).await.unwrap());
    assert!(new.0 > cached.0);
    let resync = context
        .resynchronize("repair".into(), false, moli_core::now_ms() + 2000)
        .await
        .unwrap();
    assert_eq!(proof(&resync).0, new.0);
    assert!(
        resync
            .iter()
            .all(|frame| !matches!(frame, Frame::Observe { cached: false, .. }))
    );
}
#[tokio::test]
async fn an_explicit_point_contact_does_not_consume_a_source_sequence() {
    let mut context = context(Arc::new(AtomicU64::new(0)));
    let observed = proof(&context.observations(0).await.unwrap());
    let Frame::Seen {
        sequence, points, ..
    } = context.seen()
    else {
        unreachable!()
    };
    assert_eq!(sequence, observed.1);
    assert!(points.is_empty());
    let point = PointId::from("sample:device/on");
    let frame = context
        .confirm_points(std::slice::from_ref(&point))
        .unwrap();
    let Frame::Seen {
        sequence, points, ..
    } = &frame
    else {
        unreachable!()
    };
    assert_eq!(*sequence, observed.1);
    assert!(points[0].contact > observed.0);
    assert!(frame.encode().is_ok());
    assert!(context.confirm_points(&[point.clone(), point]).is_err());
    assert!(
        context
            .confirm_points(&["sample:device/press".into()])
            .is_err()
    );
}
#[test]
fn health_defaults_are_explicit_and_declared_bounds_are_validated() {
    let context = context(Arc::new(AtomicU64::new(0)));
    let description = context.description().unwrap();
    let id = description.devices[0].id.clone();
    assert_eq!(description.health.heartbeat_ms, 10_000);
    assert_eq!(description.health.devices[&id], Cadence::default());
    assert_eq!(Cadence::default().timeout().unwrap().as_secs(), 180);
    assert_eq!(
        Cadence {
            period_ms: Some(300_000),
            missed_reports: 2
        }
        .timeout()
        .unwrap()
        .as_secs(),
        900
    );
    assert!(
        Cadence {
            period_ms: None,
            missed_reports: 0
        }
        .timeout()
        .is_none()
    );
    let mut health = Health {
        heartbeat_ms: MAX_HEARTBEAT_MS + 1,
        ..Health::default()
    };
    assert!(health.validate(&description.devices).is_err());
    health.heartbeat_ms = 0;
    assert!(health.validate(&description.devices).is_err());
    assert!(
        Cadence {
            period_ms: Some(MAX_PERIOD_MS + 1),
            missed_reports: 0
        }
        .validate()
        .is_err()
    );
    assert!(
        Cadence {
            period_ms: Some(0),
            missed_reports: 0
        }
        .validate()
        .is_err()
    );
    assert!(
        Cadence {
            period_ms: Some(1),
            missed_reports: 101
        }
        .validate()
        .is_err()
    );
    let omitted: Health = serde_json::from_str("{}").unwrap();
    assert_eq!(omitted, Health::default());
}

#[tokio::test]
async fn heartbeat_deadline_is_independent_from_the_one_second_poll_tick() {
    use moli_courtier::{MqttBus, Role};
    use moli_modules::ModuleLink;
    use tokio_util::sync::CancellationToken;
    let bus = MqttBus::start().unwrap();
    let mut hub = ModuleLink::Local(bus.link(Role::Hub).unwrap());
    hub.subscribe("moli/v1/in/+").await.unwrap();
    let source = ModuleLink::Local(
        bus.link(Role::Module {
            ids: vec!["sample".into()],
        })
        .unwrap(),
    );
    let module = ModuleContext::with_adapter(
        Module {
            id: "sample".into(),
            kind: "cache".into(),
            enabled: true,
            source_ref: "fixture".into(),
        },
        nonce().unwrap(),
        Box::new(CachedProvider {
            revision: Arc::new(AtomicU64::new(1)),
            heartbeat_ms: 1500,
        }),
        Services::unavailable("sample"),
    )
    .unwrap();
    let stop = CancellationToken::new();
    let task = tokio::spawn(moli_modules::host::run(source, vec![module], stop.clone()));
    let beat = tokio::time::timeout(std::time::Duration::from_millis(1800), async {
        loop {
            let packet = hub.recv().await.unwrap();
            if let Frame::Seen { points, .. } = Frame::decode(&packet.body).unwrap() {
                break points;
            }
        }
    })
    .await;
    stop.cancel();
    task.await.unwrap().unwrap();
    drop(hub);
    bus.stop().unwrap();
    assert!(
        beat.is_ok(),
        "a 1500 ms heartbeat must not wait for the next 1 s poll tick"
    );
    assert!(beat.unwrap().is_empty());
}

#[test]
fn cached_marker_is_required_and_typed_on_module_observations() {
    let mut frame = serde_json::json!({"v":1,"kind":"observe","module":"sample","generation":"source","catalogue":1,"sequence":1,"point":"sample:device/on","value":true,"source_ms":1,"contact":1,"cached":false});
    assert!(Frame::decode(&serde_json::to_vec(&frame).unwrap()).is_ok());
    frame.as_object_mut().unwrap().remove("cached");
    assert!(Frame::decode(&serde_json::to_vec(&frame).unwrap()).is_err());
    frame["cached"] = serde_json::json!("false");
    assert!(Frame::decode(&serde_json::to_vec(&frame).unwrap()).is_err());
}
