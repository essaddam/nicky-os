use http::Request;
use http_body_util::Full;
use moli_net::{Body, ConnectTimeout, WebLimits, WebUrl, web_bounded};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::Notify;
#[tokio::test]
async fn a_tls_handshake_uses_the_connection_deadline_not_the_exchange_deadline() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let cancel = Arc::new(Notify::new());
    let stop = cancel.clone();
    let task = tokio::spawn(async move {
        let (stream, _) = tokio::select! {
            accepted = listener.accept() => accepted.unwrap(),
            () = stop.notified() => return,
        };
        stop.notified().await;
        drop(stream);
    });
    let result = web_bounded(
        &WebUrl {
            host: "127.0.0.1".into(),
            port,
            tls: true,
            path: "/".into(),
        },
        Request::get("/").body(Full::new(Body::new())).unwrap(),
        WebLimits {
            connect: Duration::from_millis(30),
            exchange: Duration::from_millis(500),
            max_body: 128,
        },
    )
    .await;
    cancel.notify_one();
    task.await.unwrap();
    let error = result.unwrap_err();
    assert!(
        error.downcast_ref::<ConnectTimeout>().is_some(),
        "the dedicated connection limit must win: {error:#}"
    );
}
