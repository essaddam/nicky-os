//! New API gate contracts; no browser or physical-device claim.
use moli_courtier::{MqttBus, Role};
use moli_modules::ModuleLink;
use moli_runtime::{Hub, HubOptions, mqtt::HubMqtt};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use tokio_util::sync::CancellationToken;
async fn headers(stream: &mut TcpStream) -> String {
    tokio::time::timeout(Duration::from_secs(2), async {
        let mut out = Vec::new();
        loop {
            let mut byte = [0u8];
            stream.read_exact(&mut byte).await.unwrap();
            out.push(byte[0]);
            assert!(out.len() <= 8192);
            if out.ends_with(b"\r\n\r\n") {
                return String::from_utf8(out).unwrap();
            }
        }
    })
    .await
    .unwrap()
}
async fn fixture() -> (
    String,
    CancellationToken,
    tokio::task::JoinHandle<()>,
    tokio::task::JoinHandle<anyhow::Result<()>>,
    MqttBus,
) {
    let hub = Hub::new(HubOptions::default()).unwrap();
    let stop = CancellationToken::new();
    let bus = MqttBus::start().unwrap();
    let (gateway, transport) = HubMqtt::start(
        hub.clone(),
        ModuleLink::Local(bus.link(Role::Hub).unwrap()),
        vec![],
        stop.clone(),
    )
    .await
    .unwrap();
    let options = moli_api::Options {
        mqtt: Some(gateway),
        ui_pin: Some(moli_api::UiPin::new("482915")),
        ..Default::default()
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let shutdown = stop.clone();
    let task = tokio::spawn(async move {
        axum::serve(
            listener,
            moli_api::router(hub, shutdown.clone(), &options)
                .into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .with_graceful_shutdown(shutdown.cancelled_owned())
        .await
        .unwrap();
    });
    (addr, stop, task, transport, bus)
}
#[tokio::test]
async fn v7_t04_socket_does_not_accept_an_unproven_ui_or_system_principal() {
    let (addr, stop, server, transport, bus) = fixture().await;
    let mut stream = TcpStream::connect(&addr).await.unwrap();
    let request = format!(
        "GET /api/modules-fixture/mqtt HTTP/1.1\r\nHost: {addr}\r\nOrigin: http://{addr}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Protocol: mqtt\r\nx-moli-origin: ui\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let reply = headers(&mut stream).await;
    stop.cancel();
    server.await.unwrap();
    transport.await.unwrap().unwrap();
    bus.stop().unwrap();
    assert!(reply.starts_with("HTTP/1.1 403"));
    let forged=br#"{"v":1,"kind":"request","epoch":"x","id":"x","point":"fixture:device/on","value":true,"generation":"x","catalogue":1,"origin":"system"}"#;
    assert!(moli_modules::wire::Frame::decode(forged).is_err());
}
#[tokio::test]
async fn v7_t15_cookie_revocation_closes_the_live_socket_and_fragments_are_bounded() {
    let (addr, stop, server, transport, bus) = fixture().await;
    let mut login = TcpStream::connect(&addr).await.unwrap();
    let body = r#"{"pin":"482915"}"#;
    login.write_all(format!("POST /api/session HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
    let reply = headers(&mut login).await;
    let cookie = reply
        .lines()
        .find_map(|line| {
            line.strip_prefix("set-cookie: ")
                .or_else(|| line.strip_prefix("Set-Cookie: "))
        })
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let mut socket = TcpStream::connect(&addr).await.unwrap();
    socket.write_all(format!("GET /api/modules-fixture/mqtt HTTP/1.1\r\nHost: {addr}\r\nOrigin: http://{addr}\r\nCookie: {cookie}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Protocol: mqtt\r\n\r\n").as_bytes()).await.unwrap();
    let upgraded = headers(&mut socket).await;
    let mut logout = TcpStream::connect(&addr).await.unwrap();
    logout.write_all(format!("DELETE /api/session HTTP/1.1\r\nHost: {addr}\r\nCookie: {cookie}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").as_bytes()).await.unwrap();
    let _ = headers(&mut logout).await;
    // Revocation does not wait for another MQTT packet; the periodic live
    // session check closes the socket. No private body/credential is decoded.
    let mut close = [0u8; 2];
    let received = tokio::time::timeout(Duration::from_secs(2), socket.read(&mut close)).await;
    // A second authenticated socket sends two individually bounded fragments
    // whose combined WebSocket message exceeds the configured4Kio ceiling.
    let mut login2 = TcpStream::connect(&addr).await.unwrap();
    login2.write_all(format!("POST /api/session HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
    let header2 = headers(&mut login2).await;
    let cookie2 = header2
        .lines()
        .find_map(|line| {
            line.strip_prefix("set-cookie: ")
                .or_else(|| line.strip_prefix("Set-Cookie: "))
        })
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let mut fragmented = TcpStream::connect(&addr).await.unwrap();
    fragmented.write_all(format!("GET /api/modules-fixture/mqtt HTTP/1.1\r\nHost: {addr}\r\nOrigin: http://{addr}\r\nCookie: {cookie2}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Protocol: mqtt\r\n\r\n").as_bytes()).await.unwrap();
    let _ = headers(&mut fragmented).await;
    for opcode in [0x02, 0x80] {
        let mut frame = vec![opcode, 0xfe, 0x0b, 0xb8, 0, 0, 0, 0];
        frame.extend(vec![0; 3000]);
        fragmented.write_all(&frame).await.unwrap();
    }
    let mut frame = [0u8; 2];
    let bounded = tokio::time::timeout(Duration::from_secs(2), fragmented.read(&mut frame)).await;
    stop.cancel();
    server.await.unwrap();
    transport.await.unwrap().unwrap();
    bus.stop().unwrap();
    assert!(
        bounded.is_ok(),
        "oversized fragmented message must terminate the socket"
    );
    assert!(upgraded.starts_with("HTTP/1.1 101"));
    assert!(matches!(received, Ok(Ok(0))) || matches!(received,Ok(Ok(n)) if n>0&&close[0]&0x0f==8));
    let mut stream = bytes::BytesMut::from(&[0x30, 0xff, 0xff, 0xff, 0xff, 0x7f][..]);
    assert!(moli_courtier::mqttbytes::v4::Packet::read(&mut stream, 4096).is_err());
}
