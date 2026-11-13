//! A failed clean-session link must never reconnect from its cleanup path.
use moli_core::{PointId, Value};
use moli_courtier::{Credentials, MqttBus, Peer, Role};
use moli_modules::{
    ModuleLink,
    wire::{Frame, nonce, topic},
};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn cleanup_after_a_tcp_failure_does_not_reconnect_or_drain_an_old_command() {
    let bus = MqttBus::start().unwrap();
    let mut observer = bus
        .link(Role::Module {
            ids: vec!["one".into()],
        })
        .unwrap();
    observer
        .subscribe_ready(&topic("cmd", "one"))
        .await
        .unwrap();
    let credentials = Credentials {
        client_id: "core".into(),
        token: nonce().unwrap(),
    };
    let peers = vec![Peer {
        credentials: credentials.clone(),
        role: Role::Hub,
        generation: "core".into(),
    }];
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let first_stop = CancellationToken::new();
    let first = tokio::spawn(moli_courtier::serve_tcp(
        listener,
        bus.clone(),
        peers.clone(),
        first_stop.clone(),
    ));
    let mut link = ModuleLink::remote(address.port(), &credentials, Role::Hub)
        .await
        .unwrap();
    first_stop.cancel();
    first.await.unwrap().unwrap();
    assert!(
        tokio::time::timeout(Duration::from_secs(2), link.recv())
            .await
            .unwrap()
            .is_err()
    );
    let old = Frame::Command {
        v: 1,
        module: "one".into(),
        generation: nonce().unwrap(),
        catalogue: 1,
        id: nonce().unwrap(),
        point: PointId::from("one:device/on"),
        value: Value::Bool(true),
        expires_ms: moli_core::now_ms() + 5000,
    };
    // Models an already-claimed sender racing with detection of the link loss.
    // The client channel can still accept a request, but it must be discarded.
    link.publish(&topic("cmd", "one"), &old.encode().unwrap())
        .unwrap();
    let listener = tokio::net::TcpListener::bind(address).await.unwrap();
    let second_stop = CancellationToken::new();
    let second = tokio::spawn(moli_courtier::serve_tcp(
        listener,
        bus.clone(),
        peers,
        second_stop.clone(),
    ));
    let flushed = link.flush_disconnect().await;
    let replay = tokio::time::timeout(Duration::from_millis(100), observer.recv()).await;
    drop(link);
    second_stop.cancel();
    second.await.unwrap().unwrap();
    drop(observer);
    bus.stop().unwrap();
    assert!(
        replay.is_err(),
        "an old queued command must never cross a new connection"
    );
    assert!(
        flushed.is_err(),
        "cleanup cannot open a fresh connection after failure"
    );
}
