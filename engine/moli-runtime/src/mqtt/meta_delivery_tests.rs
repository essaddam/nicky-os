//! The API calls this exact helper only for actually subscribed deliveries.
use super::*;

fn observer(actor: &Actor) -> crate::mqtt::ObserverSession {
    actor
        .gateway
        .open(crate::mqtt::ObserverContext {
            origin: Origin::Ui,
            actor: "synthetic".into(),
            permit: crate::CommandPermit::new(|_| true),
        })
        .unwrap()
}
fn chunk(
    index: u16,
    total: u16,
    bytes: &[u8],
    generation: &str,
    catalogue: u32,
) -> moli_courtier::Message {
    moli_courtier::Message {
        topic: topic("meta", "one"),
        body: Frame::Describe {
            v: 1,
            module: "one".into(),
            generation: generation.into(),
            catalogue,
            index,
            total,
            bytes: bytes.to_vec(),
        }
        .encode()
        .unwrap(),
    }
}
#[tokio::test]
async fn only_exact_incomplete_duplicates_are_hidden_and_real_holes_close_only_the_session() {
    let f = Fixture::new().await;
    let mut session = observer(&f.actor);
    let zero = chunk(0, 2, b"first", "generation", 1);
    let suffix = chunk(1, 2, b"last", "generation", 1);
    assert!(
        !session.deliver(&suffix).unwrap(),
        "late suffix is not a received prefix"
    );
    assert!(session.deliver(&zero).unwrap());
    assert!(!session.deliver(&zero).unwrap());
    assert!(session.deliver(&suffix).unwrap());
    assert!(
        session.deliver(&zero).unwrap(),
        "completed snapshot starts again at zero"
    );
    assert!(!session.deliver(&zero).unwrap());
    assert!(session.deliver(&suffix).unwrap());
    // Changed identity drops the old incomplete prefix; it does not inherit hashes.
    let next = chunk(0, 2, b"new", "generation", 2);
    assert!(session.deliver(&next).unwrap());
    assert!(
        session
            .deliver(&chunk(0, 2, b"new", "next_generation", 1))
            .unwrap()
    );
    // Occurrences are never swallowed by the metadata automaton.
    let event = moli_courtier::Message {
        topic: topic("evt", "one"),
        body: br#"{"v":1}"#.to_vec(),
    };
    assert!(session.deliver(&event).unwrap());
    for invalid in [
        chunk(0, 3, b"different", "generation", 1),
        chunk(1, 2, b"last", "generation", 1),
        chunk(2, 3, b"gap", "generation", 1),
        chunk(1, 2, b"last", "other_generation", 1),
    ] {
        let mut broken = observer(&f.actor);
        assert!(
            broken
                .deliver(&chunk(0, 3, b"first", "generation", 1))
                .unwrap()
        );
        assert!(broken.deliver(&invalid).is_err());
        assert!(broken.recv().await.is_err(), "rupture bypasses MQTT output");
        assert!(session.deliver(&event).unwrap(), "other session survives");
    }
    // recv does not count a packet discarded by the API subscription filter.
    let mut filtered = observer(&f.actor);
    f.actor.gateway.forward(zero.clone());
    assert_eq!(filtered.recv().await.unwrap().body, zero.body);
    assert!(
        filtered.deliver(&zero).unwrap(),
        "first actual subscribed meta0"
    );
    let old_epoch = filtered.epoch.clone();
    drop(filtered);
    let mut fresh = observer(&f.actor);
    assert_ne!(fresh.epoch, old_epoch);
    assert!(
        fresh.deliver(&zero).unwrap(),
        "no state survives a new session epoch"
    );
    drop(fresh);
    drop(session);
    drop(f.actor);
    drop(f.system);
    drop(f.receiver);
    f.bus.stop().unwrap();
}
