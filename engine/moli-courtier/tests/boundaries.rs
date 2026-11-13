//! New production boundary contracts. NOT_RUN until an allocated check window.
use moli_courtier::{MqttBus, Role};
#[tokio::test]
async fn t04_observer_cannot_publish_official_topics_or_subscribe_another_scope() {
    let bus = MqttBus::start().unwrap();
    let link = bus
        .link(Role::Observer {
            session: "observer".into(),
            modules: vec!["one".into()],
        })
        .unwrap();
    let writer = link.publisher();
    for topic in [
        "moli/v1/in/one",
        "moli/v1/val/one",
        "moli/v1/cmd/one",
        "moli/v1/req/other",
    ] {
        assert!(writer.publish(topic, b"{}", false).is_err());
    }
    assert!(writer.subscribe("moli/v1/val/two").is_err());
    drop(link);
    bus.stop().unwrap();
}
#[tokio::test]
async fn t06_retained_never_reaches_the_owned_router() {
    let bus = MqttBus::start().unwrap();
    let link = bus
        .link(Role::Module {
            ids: vec!["one".into()],
        })
        .unwrap();
    assert!(
        link.publisher()
            .publish("moli/v1/in/one", b"{}", true)
            .is_err()
    );
    drop(link);
    bus.stop().unwrap();
}
#[tokio::test]
async fn t12_t14_closed_admission_refuses_new_links_and_joins_router() {
    let bus = MqttBus::start().unwrap();
    bus.close_admission();
    assert!(bus.link(Role::Hub).is_err());
    bus.stop().unwrap();
}
#[tokio::test]
async fn t12_a_slow_subscriber_causes_refusal_or_explicit_rupture() {
    let bus = MqttBus::start().unwrap();
    let mut slow = bus.link(Role::Hub).unwrap();
    slow.subscribe_ready("moli/v1/in/+").await.unwrap();
    let source = bus
        .link(Role::Module {
            ids: vec!["one".into()],
        })
        .unwrap();
    let tx = source.publisher();
    let mut refused = None;
    for number in 0..4096 {
        let bytes = number.to_string().into_bytes();
        if tx.publish("moli/v1/in/one", &bytes, false).is_err() {
            refused = Some(bytes);
            break;
        }
    }
    let mut rupture = false;
    let mut replayed = false;
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        for _ in 0..4097 {
            match tokio::time::timeout(std::time::Duration::from_millis(50), slow.recv()).await {
                Ok(Ok(frame)) => {
                    if Some(&frame.body) == refused.as_ref() {
                        replayed = true;
                    }
                }
                Ok(Err(_)) => {
                    rupture = true;
                    break;
                }
                Err(_) => break,
            }
        }
    })
    .await
    .unwrap();
    drop(source);
    drop(slow);
    bus.stop().unwrap();
    assert!(refused.is_some() || rupture);
    assert!(
        !replayed,
        "a failed local admission must leave no packet for a later wakeup"
    );
}
