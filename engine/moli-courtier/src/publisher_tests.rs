use super::*;
use std::{sync::mpsc, time::Duration};

#[tokio::test]
async fn local_admission_reports_refusal_without_admission_or_link_failure() {
    let bus = MqttBus::start().unwrap();
    let mut reader = bus.link(Role::Hub).unwrap();
    reader.subscribe_ready("moli/v1/in/+").await.unwrap();
    let source = bus
        .link(Role::Module {
            ids: vec!["one".into()],
        })
        .unwrap();
    let publisher = source.publisher();
    publisher
        .tx
        .lock()
        .unwrap()
        .buffer()
        .resize_with(CAPACITY, || {
            rumqttd::protocol::Packet::PingReq(rumqttd::protocol::PingReq)
        });
    assert_eq!(
        publisher.admit("moli/v1/in/one", b"not_enqueued", false),
        Publication::Refused
    );
    assert_eq!(publisher.tx.lock().unwrap().buffer().len(), CAPACITY);
    assert!(bus.healthy());
    publisher.tx.lock().unwrap().buffer().clear();
    assert_eq!(
        publisher.admit("moli/v1/in/one", b"admitted", false),
        Publication::Admitted
    );
    let packet = tokio::time::timeout(Duration::from_secs(2), reader.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(packet.body, b"admitted");
    publisher.closed.cancel();
    assert_eq!(
        publisher.admit("moli/v1/in/one", b"closed", false),
        Publication::Closed
    );
    drop(source);
    drop(reader);
    bus.stop().unwrap();
}

#[tokio::test]
async fn publisher_serializes_contention_and_rechecks_closure_before_enqueue() {
    for close_while_waiting in [false, true] {
        let bus = MqttBus::start().unwrap();
        let mut observer = bus.link(Role::Hub).unwrap();
        observer.subscribe_ready("moli/v1/in/+").await.unwrap();
        let link = bus
            .link(Role::Module {
                ids: vec!["fixture".into()],
            })
            .unwrap();
        let publisher = link.publisher();
        let (blocked, outcome, joined) = {
            let held = publisher.tx.lock().unwrap();
            let sender = publisher.clone();
            let (entered, admission) = mpsc::channel();
            let (result, received) = mpsc::channel();
            let worker = std::thread::spawn(move || {
                entered.send(()).unwrap();
                let outcome = sender.publish("moli/v1/in/fixture", b"fixture", false);
                result.send(outcome).unwrap();
            });
            let started = admission.recv_timeout(Duration::from_secs(1)).is_ok();
            let early = received.recv_timeout(Duration::from_millis(100));
            let blocked = started && matches!(early, Err(mpsc::RecvTimeoutError::Timeout));
            if close_while_waiting {
                publisher.closed.cancel();
            }
            drop(held);
            let joined = worker.join();
            let outcome = match early {
                Ok(result) => Some(result),
                Err(_) => received.recv_timeout(Duration::from_secs(1)).ok(),
            };
            (blocked, outcome, joined)
        };
        let message = tokio::time::timeout(Duration::from_millis(100), observer.recv()).await;
        drop(publisher);
        drop(link);
        drop(observer);
        let stopped = bus.stop();
        assert!(
            blocked,
            "contention must serialize instead of reporting a false busy"
        );
        assert!(joined.is_ok() && stopped.is_ok());
        if close_while_waiting {
            let error = outcome.unwrap().unwrap_err();
            assert_eq!(error.to_string(), "link closed");
            assert!(
                message.is_err(),
                "closing a queued publisher must prevent admission"
            );
        } else {
            assert!(outcome.unwrap().is_ok());
            assert_eq!(message.unwrap().unwrap().body, b"fixture");
        }
    }
}

#[tokio::test]
async fn a_full_local_admission_waits_without_closing_or_replaying_and_honours_stop() {
    for outcome in 0..3 {
        let bus = MqttBus::start().unwrap();
        let mut reader = bus.link(Role::Hub).unwrap();
        reader.subscribe_ready("moli/v1/in/+").await.unwrap();
        let source = bus
            .link(Role::Module {
                ids: vec!["one".into()],
            })
            .unwrap();
        let publisher = source.publisher();
        {
            let tx = publisher.tx.lock().unwrap();
            let mut buffer = tx.buffer();
            buffer.resize_with(CAPACITY, || {
                rumqttd::protocol::Packet::PingReq(rumqttd::protocol::PingReq)
            });
        }
        let stop = CancellationToken::new();
        let sender = publisher.clone();
        let interrupted = stop.clone();
        let waiting = tokio::spawn(async move {
            sender
                .publish_ready(
                    "moli/v1/in/one",
                    br#"{"expires_ms":1234567890,"id":"single"}"#,
                    &interrupted,
                )
                .await
        });
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert!(!waiting.is_finished());
        if outcome == 1 {
            stop.cancel();
        } else if outcome == 0 {
            publisher.tx.lock().unwrap().buffer().clear();
        }
        let result = waiting.await.unwrap();
        if outcome != 0 {
            publisher.tx.lock().unwrap().buffer().clear();
        }
        if outcome != 0 {
            assert!(result.is_err());
        } else {
            result.unwrap();
            let packet = tokio::time::timeout(Duration::from_secs(2), reader.recv())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(packet.body, br#"{"expires_ms":1234567890,"id":"single"}"#);
        }
        assert!(
            tokio::time::timeout(Duration::from_millis(20), reader.recv())
                .await
                .is_err()
        );
        assert!(bus.healthy());
        drop(source);
        drop(reader);
        bus.stop().unwrap();
    }
}
