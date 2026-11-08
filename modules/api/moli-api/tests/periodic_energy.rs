//! Contract tests for the existing REST/MCP routes and the product recorder.
use std::sync::{Arc, Mutex};
use std::time::Duration;

use moli_core::{Access, Device, InstanceId, Kind, PointSpec, Semantic, Unit, Value};
use moli_energy::{Config, Energy};
use moli_runtime::{BoxFuture, Driver, DriverCtx, Hub, HubOptions, spawn_driver};
use serde_json::{Value as Json, json};
use tokio::io::AsyncWriteExt as _;
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

#[path = "support/http.rs"]
mod http_client;

type Message = (Option<f64>, oneshot::Sender<()>);
struct Meter(Mutex<Option<mpsc::Receiver<Message>>>);
impl Driver for Meter {
    fn kind(&self) -> &'static str {
        "synthetic"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        let mut updates = self.0.lock().unwrap().take().unwrap();
        Box::pin(async move {
            let id = ctx.device_id("meter");
            ctx.upsert_device(Device {
                id: id.clone(),
                instance: ctx.instance().clone(),
                native_name: "Meter".into(),
                manufacturer: None,
                model: Some("Synthetic index".into()),
                description: None,
                native_room: None,
                members: vec![],
                points: vec![PointSpec {
                    key: "index".into(),
                    label: "Index".into(),
                    semantic: Semantic::Energy,
                    kind: Kind::Numeric {
                        min: Some(0.0),
                        max: None,
                        step: None,
                    },
                    unit: Some(Unit::KiloWattHour),
                    access: Access {
                        read: true,
                        write: false,
                    },
                }],
            });
            ctx.ready();
            while let Some((value, ack)) = updates.recv().await {
                ctx.set_availability(&id, value.is_some());
                if let Some(value) = value {
                    ctx.set_state(&id, "index", Value::Float(value));
                }
                let _ = ack.send(());
            }
            Ok(())
        })
    }
}

async fn request(
    addr: &str,
    method: &str,
    path: &str,
    body: Option<&Json>,
    extra: &str,
) -> (u16, String, Json) {
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let body = body.map(ToString::to_string).unwrap_or_default();
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\n{extra}Content-Length: {}\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await.unwrap();
    stream.write_all(body.as_bytes()).await.unwrap();
    let bytes = http_client::read_response(&mut stream).await.unwrap();
    let raw = String::from_utf8(bytes).unwrap();
    let (headers, body) = raw.split_once("\r\n\r\n").unwrap();
    let status = headers[9..12].parse().unwrap();
    let mut payload = String::new();
    if headers
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        let mut tail = body;
        loop {
            let (size, rest) = tail.split_once("\r\n").unwrap();
            let n = usize::from_str_radix(size.split(';').next().unwrap(), 16).unwrap();
            if n == 0 {
                break;
            }
            payload.push_str(&rest[..n]);
            tail = &rest[n + 2..];
        }
    } else {
        payload.push_str(body);
    }
    // MCP may return a JSON object or an SSE data event.
    let value = serde_json::from_str(&payload)
        .or_else(|_| {
            serde_json::from_str(
                payload
                    .lines()
                    .find_map(|s| s.strip_prefix("data: "))
                    .unwrap_or("null"),
            )
        })
        .unwrap_or(Json::Null);
    (status, headers.into(), value)
}
fn cookie(headers: &str, name: &str) -> String {
    headers
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            (key.eq_ignore_ascii_case("set-cookie")
                && value.trim().starts_with(&format!("{name}=")))
            .then(|| value.trim().split(';').next().unwrap().to_owned())
        })
        .expect("session cookie")
}

#[tokio::test]
async fn product_counters_are_read_by_rest_and_mcp_but_denied_to_guests() {
    let dir = tempfile::tempdir().unwrap();
    let hub = Hub::new(HubOptions {
        secrets: Some((
            dir.path().join("secrets.enc"),
            moli_runtime::MasterKey::generate().unwrap(),
        )),
        ..HubOptions::default()
    })
    .unwrap();
    let cancel = CancellationToken::new();
    let config: Config = toml_config();
    let (energy, recorder) =
        Energy::start(&hub, &dir.path().join("energy.db"), config, cancel.clone()).unwrap();
    let (tx, rx) = mpsc::channel(4);
    let driver = spawn_driver(
        &hub,
        InstanceId::from("synthetic"),
        Arc::new(Meter(Mutex::new(Some(rx)))),
        cancel.clone(),
    );
    for v in [100.0, 100.5] {
        tokio::time::sleep(Duration::from_millis(5)).await;
        let (ack, wait) = oneshot::channel();
        tx.send((Some(v), ack)).await.unwrap();
        wait.await.unwrap();
    }
    tokio::time::timeout(Duration::from_secs(3), async {
        loop { if serde_json::to_value(energy.summary().await.unwrap()).unwrap()["periodic"][0]["sequence"]==2 { break; }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }).await.unwrap();
    let options = moli_api::Options {
        energy: Some(energy),
        ui_pin: Some(moli_api::UiPin::new("482915")),
        home_path: Some(dir.path().join("home.json")),
        ..moli_api::Options::default()
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let app = moli_api::router(hub.clone(), cancel.clone(), &options)
        .into_make_service_with_connect_info::<std::net::SocketAddr>();
    let server_stop = cancel.clone();
    let server = tokio::spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(server_stop.cancelled_owned())
            .await
            .unwrap();
    });
    let (status, _, summary) = request(&addr, "GET", "/api/energy", None, "").await;
    assert_eq!(status, 200);
    assert_eq!(
        ["current", "previous"]
            .iter()
            .filter_map(|key| summary["periodic"][0][key]["kwh"].as_f64())
            .sum::<f64>(),
        0.5
    );
    assert_eq!(summary["periodic"][0]["basis"], "measured");
    assert_eq!(summary["today"]["total"]["kwh"], 0.0);
    let call = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"energy","arguments":{}}});
    let (status, _, reply) = request(&addr, "POST", "/mcp", Some(&call), "").await;
    assert_eq!(status, 200);
    let text = reply["result"]["content"][0]["text"]
        .as_str()
        .expect("MCP content");
    let mcp: Json = serde_json::from_str(text).unwrap();
    assert_eq!(mcp["periodic"], summary["periodic"]);

    let guest = guest_headers(&addr).await;
    assert_eq!(
        request(&addr, "GET", "/api/energy", None, &guest).await.0,
        403
    );
    assert_eq!(
        request(&addr, "POST", "/mcp", Some(&call), &guest).await.0,
        403
    );
    cancel.cancel();
    recorder.await.unwrap();
    driver.await.unwrap();
    tokio::time::timeout(Duration::from_secs(3), server)
        .await
        .unwrap()
        .unwrap();
}
async fn guest_headers(addr: &str) -> String {
    let (status, headers, _) = request(
        addr,
        "POST",
        "/api/session",
        Some(&json!({"pin":"482915"})),
        "",
    )
    .await;
    assert_eq!(status, 200);
    let owner = format!("Cookie: {}\r\n", cookie(&headers, "moli_session"));
    let (status, _, person) = request(
        addr,
        "POST",
        "/api/people",
        Some(&json!({"name":"Synthetic guest","role":"guest","rooms":[]})),
        &owner,
    )
    .await;
    assert_eq!(status, 201);
    let id = person["id"].as_str().unwrap();
    let (status, _, invite) = request(
        addr,
        "POST",
        &format!("/api/people/{id}/invite"),
        None,
        &owner,
    )
    .await;
    assert_eq!(status, 200);
    let outside = "X-Forwarded-For: 203.0.113.9\r\n";
    let (status, headers, _) = request(
        addr,
        "POST",
        "/api/invitation",
        Some(&json!({"code":invite["code"],"password":"synthetic guest password"})),
        outside,
    )
    .await;
    assert_eq!(status, 200);
    format!(
        "{outside}Cookie: {}\r\nx-moli-origin: ui\r\n",
        cookie(&headers, "moli_person")
    )
}

fn toml_config() -> Config {
    serde_json::from_value(json!({
        "tariff":{"period":"synthetic:meter/tariff","prices":{"peak":0.2}},
        "meter":[{"id":"index","name":"Index","point":"synthetic:meter/index","role":"total","reset":"never"}],
        "periodic":[{"id":"day","name":"Daily","meter":"index","cycle":"day"},{"id":"month","name":"Monthly","meter":"index","cycle":"month"}]
    })).unwrap()
}
