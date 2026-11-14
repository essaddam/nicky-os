//! Exact E1-drop/E2-reuse interleaving, without a production test hook.
use super::*;
use moli_modules::wire::Issue;
use std::time::{Duration, Instant};
#[tokio::test]
async fn v7_f2_retiring_an_epoch_preserves_the_new_epoch_route_and_result() {
    let bus = moli_courtier::MqttBus::start().unwrap();
    let mut wire = bus.link(moli_courtier::Role::Hub).unwrap();
    wire.subscribe_ready("moli/v1/res/+").await.unwrap();
    wire.subscribe_ready("moli/v1/req/+").await.unwrap();
    let publisher = moli_modules::link::LinkPublisher::Local(wire.publisher());
    let (events, _) = broadcast::channel(64);
    let gateway = Gateway::new(publisher.clone(), events, vec![], CancellationToken::new());
    let context = || ObserverContext {
        origin: Origin::Ui,
        actor: "synthetic".into(),
        permit: CommandPermit::new(|_| true),
    };
    let old = gateway.open(context()).unwrap();
    let slot = old.id.clone();
    let epoch = old.epoch.clone();
    let (mut next, retired, slot_removed, old_reserved, new_reserved) = {
        // E1 can retire its session slot, but its route cleanup cannot acquire
        // this mutex until E2 has used the ordinary route reservation helper.
        let mut routes = gateway.routes.lock().unwrap();
        let old_reserved = reserve_route(
            &mut routes,
            "old_correlation".into(),
            Route {
                emitted: false,
                session: slot.clone(),
                epoch: epoch.clone(),
                id: "old".into(),
            },
        );
        let retired = std::thread::spawn(move || drop(old));
        let deadline = Instant::now() + Duration::from_secs(2);
        while gateway.sessions.lock().unwrap().contains_key(&slot) && Instant::now() < deadline {
            std::thread::yield_now();
        }
        let removed = !gateway.sessions.lock().unwrap().contains_key(&slot);
        let next = gateway.open(context()).unwrap();
        let new_reserved = reserve_route(
            &mut routes,
            "new_correlation".into(),
            Route {
                emitted: false,
                session: next.id.clone(),
                epoch: next.epoch.clone(),
                id: "new".into(),
            },
        );
        (next, retired, removed, old_reserved, new_reserved)
    };
    let joined = retired.join();
    let (old_gone, new_present) = {
        let routes = gateway.routes.lock().unwrap();
        (
            !routes.contains_key("old_correlation"),
            routes.contains_key("new_correlation"),
        )
    };
    let completed = super::super::endpoint::complete_route(
        &gateway.routes,
        &publisher,
        "new_correlation",
        Issue::Simulation,
    );
    let response = tokio::time::timeout(Duration::from_secs(2), async {
        let packet = wire.recv().await?;
        gateway.forward(packet);
        next.recv().await
    })
    .await;
    let old_frame = Frame::Snapshot {
        v: 1,
        epoch: epoch.clone(),
        id: "late_old_epoch".into(),
    };
    let sent = next.publish(&next.request_topic(), &old_frame.encode().unwrap(), false);
    let packet = tokio::time::timeout(Duration::from_secs(2), wire.recv()).await;
    let refused = if let Ok(Ok(packet)) = packet {
        refuses_epoch(&gateway, &publisher, &next.id, &packet.body)
    } else {
        false
    };
    let same_slot = next.id == slot;
    let different_epoch = next.epoch != epoch;
    drop(next);
    drop(wire);
    let stopped = bus.stop();
    assert!(slot_removed && same_slot && different_epoch);
    assert!(old_reserved.is_ok() && new_reserved.is_ok() && joined.is_ok());
    assert!(old_gone && new_present);
    assert!(matches!(completed, Ok(true)));
    let body: serde_json::Value = serde_json::from_slice(&response.unwrap().unwrap().body).unwrap();
    assert_eq!(body["request_id"], "new");
    assert_eq!(body["status"], "non_envoye");
    assert!(sent.is_ok() && refused);
    assert!(stopped.is_ok());
}

fn refuses_epoch(
    gateway: &Gateway,
    publisher: &LinkPublisher,
    session: &str,
    bytes: &[u8],
) -> bool {
    let owners = BTreeMap::new();
    let hub = Hub::new(crate::HubOptions::default()).unwrap();
    let rank = AtomicU64::new(0);
    let mut tasks = JoinSet::new();
    dispatch(
        &Dispatch {
            gateway,
            hub: &hub,
            owners: &owners,
            publisher,
            rank: &rank,
        },
        &mut tasks,
        session,
        bytes,
    )
    .is_err()
        && tasks.is_empty()
}

#[tokio::test]
async fn a_genuinely_lagging_observer_still_ruptures_without_closing_a_fast_peer() {
    let bus = moli_courtier::MqttBus::start().unwrap();
    let wire = bus.link(moli_courtier::Role::Hub).unwrap();
    let publisher = LinkPublisher::Local(wire.publisher());
    let (events, _) = broadcast::channel(moli_courtier::CAPACITY);
    let gateway = Gateway::new(publisher, events, vec![], CancellationToken::new());
    let context = || ObserverContext {
        origin: Origin::Ui,
        actor: "synthetic".into(),
        permit: CommandPermit::new(|_| true),
    };
    let mut slow = gateway.open(context()).unwrap();
    let mut fast = gateway.open(context()).unwrap();
    for rank in 0..=moli_courtier::CAPACITY {
        let packet = Message {
            topic: topic("sys", "$hub"),
            body: serde_json::to_vec(&serde_json::json!({"v":1,"rank":rank})).unwrap(),
        };
        gateway.forward(packet.clone());
        assert_eq!(fast.recv().await.unwrap().body, packet.body);
    }
    assert!(
        slow.recv().await.is_err(),
        "a real loss cannot be silently ignored"
    );
    let request = Frame::Snapshot {
        v: 1,
        epoch: slow.epoch.clone(),
        id: "after_gap".into(),
    };
    assert!(
        slow.publish(&slow.request_topic(), &request.encode().unwrap(), false)
            .is_err()
    );
    assert!(gateway.enabled());
    let packet = Message {
        topic: topic("sys", "$hub"),
        body: br#"{"v":1,"rank":65}"#.to_vec(),
    };
    gateway.forward(packet.clone());
    assert_eq!(fast.recv().await.unwrap().body, packet.body);
    drop(slow);
    drop(fast);
    drop(gateway);
    drop(wire);
    bus.stop().unwrap();
}
