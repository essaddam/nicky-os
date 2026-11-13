use super::*;
use std::{sync::mpsc, time::Duration};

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
