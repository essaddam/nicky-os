//! Fixed-price DTO regressions through the existing REST/MCP routes after reopen.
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

async fn wait_consumed(energy: &Energy, ts: u64, kwh: f64) {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let summary = serde_json::to_value(energy.summary().await.unwrap()).unwrap();
            if summary["periodic"].as_array().is_some_and(|rows| {
                rows.len() == 2
                    && rows.iter().all(|r| {
                        r["consumed_at"].as_u64() == Some(ts)
                            && r["source_kwh"].as_f64() == Some(kwh)
                    })
            }) {
                return;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("recorder ingestion, not merely publication ACK");
}

async fn harvest(tasks: impl IntoIterator<Item = tokio::task::JoinHandle<()>>) {
    let mut errors = Vec::new();
    for mut task in tasks {
        match tokio::time::timeout(Duration::from_secs(5), &mut task).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => errors.push(error.to_string()),
            Err(_) => {
                task.abort();
                let _ = task.await;
                errors.push("owned task did not stop within its deadline".into());
            }
        }
    }
    assert!(errors.is_empty(), "task collection failed: {errors:?}");
}

async fn record_indexes(hub: &Hub, path: &std::path::Path) -> Json {
    let recorder_stop = CancellationToken::new();
    let (energy, recorder) =
        Energy::start(hub, path, fixed_config(), recorder_stop.clone()).unwrap();
    let driver_stop = CancellationToken::new();
    let (tx, rx) = mpsc::channel(2);
    let driver = spawn_driver(
        hub,
        InstanceId::from("synthetic"),
        Arc::new(Meter(Mutex::new(Some(rx)))),
        driver_stop.clone(),
    );
    let work_hub = Hub::clone(hub);
    let work_energy = energy.clone();
    let mut ingest = tokio::spawn(async move {
        let mut previous = moli_core::now_ms();
        for value in [100.0, 100.5] {
            tokio::time::timeout(Duration::from_secs(2), async {
                while moli_core::now_ms() <= previous {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            let (ack, wait) = oneshot::channel();
            tx.send((Some(value), ack)).await.unwrap();
            wait.await.unwrap();
            let sample = work_hub.state(&"synthetic:meter/index".into()).unwrap();
            previous = sample.ts;
            wait_consumed(&work_energy, sample.ts, value).await;
        }
        serde_json::to_value(work_energy.summary().await.unwrap()).unwrap()
    });
    let ingested = tokio::time::timeout(Duration::from_secs(12), &mut ingest).await;
    if ingested.is_err() {
        ingest.abort();
        let _ = ingest.await;
    }
    recorder_stop.cancel();
    driver_stop.cancel();
    harvest([recorder, driver]).await;
    drop(energy);
    ingested
        .expect("bounded recorder scenario")
        .expect("recorder scenario task")
}

#[tokio::test]
async fn fixed_costs_survive_reopen_and_match_rest_mcp_with_guest_denial() {
    let dir = tempfile::tempdir().unwrap();
    let hub = Hub::new(HubOptions {
        secrets: Some((
            dir.path().join("secrets.enc"),
            moli_runtime::MasterKey::generate().unwrap(),
        )),
        ..HubOptions::default()
    })
    .unwrap();
    let path = dir.path().join("energy.db");
    let before = record_indexes(&hub, &path).await;

    let cancel = CancellationToken::new();
    let (energy, recorder) = Energy::start(&hub, &path, fixed_config(), cancel.clone()).unwrap();
    let options = moli_api::Options {
        energy: Some(energy.clone()),
        ui_pin: Some(moli_api::UiPin::new("482915")),
        home_path: Some(dir.path().join("home.json")),
        ..moli_api::Options::default()
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let app = moli_api::router(hub, cancel.clone(), &options)
        .into_make_service_with_connect_info::<std::net::SocketAddr>();
    let server_stop = cancel.clone();
    let server = tokio::spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(server_stop.cancelled_owned())
            .await
            .unwrap();
    });
    let mut requests = tokio::spawn(async move {
        let rest = request(&addr, "GET", "/api/energy", None, "").await;
        let call = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"energy","arguments":{}}});
        let mcp = request(&addr, "POST", "/mcp", Some(&call), "").await;
        let guest = guest_headers(&addr).await;
        let denied_rest = request(&addr, "GET", "/api/energy", None, &guest).await.0;
        let denied_mcp = request(&addr, "POST", "/mcp", Some(&call), &guest).await.0;
        (rest, mcp, denied_rest, denied_mcp)
    });
    let outcome = tokio::time::timeout(Duration::from_secs(20), &mut requests).await;
    if outcome.is_err() {
        requests.abort();
        let _ = requests.await;
    }
    cancel.cancel();
    harvest([recorder, server]).await;
    drop(options);
    drop(energy);
    let (rest, mcp, denied_rest, denied_mcp) = outcome
        .expect("bounded API scenario")
        .expect("API scenario task");
    // The intended functional failure is evaluated after every task is harvested.
    assert_eq!(rest.0, 200);
    assert_eq!(mcp.0, 200);
    assert_eq!(denied_rest, 403);
    assert_eq!(denied_mcp, 403);
    let mcp_summary: Json = serde_json::from_str(
        mcp.2["result"]["content"][0]["text"]
            .as_str()
            .expect("MCP content"),
    )
    .unwrap();
    assert_eq!(mcp_summary["periodic"], rest.2["periodic"]);
    for (row, previous) in rest.2["periodic"]
        .as_array()
        .unwrap()
        .iter()
        .zip(before["periodic"].as_array().unwrap())
    {
        let windows: Vec<_> = ["current", "previous"]
            .iter()
            .map(|key| &row[key])
            .filter(|w| w["kwh"].is_number())
            .collect();
        assert_eq!(
            windows
                .iter()
                .map(|w| w["kwh"].as_f64().unwrap())
                .sum::<f64>(),
            0.5
        );
        let cost: f64 = windows
            .iter()
            .map(|w| {
                w["cost"]
                    .as_f64()
                    .expect("REST must expose the persisted fixed cost")
            })
            .sum();
        assert!((cost - 0.1).abs() < 1e-10);
        assert_eq!(row["pricing"]["currency"], "EUR");
        assert_eq!(row["pricing"], previous["pricing"]);
        assert_eq!(row["sequence"], previous["sequence"]);
    }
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

fn fixed_config() -> Config {
    serde_json::from_value(json!({
        "currency":"EUR",
        "tariff":{"period":"synthetic:meter/tariff","prices":{"peak":0.9}},
        "meter":[{"id":"index","name":"Index","point":"synthetic:meter/index","role":"total","reset":"never","price":0.2}],
        "periodic":[{"id":"day","name":"Daily","meter":"index","cycle":"day"},{"id":"month","name":"Monthly","meter":"index","cycle":"month"}]
    })).unwrap()
}
