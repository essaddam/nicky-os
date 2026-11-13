//! Owned periodic REST regressions; compile/run only after an allocated window.
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::AsyncWriteExt as _;
use tokio_util::sync::CancellationToken;

#[path = "support/http.rs"]
mod http_client;

async fn request(
    addr: &str,
    method: &str,
    path: &str,
    body: &str,
    extra: &str,
) -> (u16, String, Value) {
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Type: application/json\r\n{extra}Content-Length: {}\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await.unwrap();
    // An owner/body rejection can finish before the peer accepts the upload.
    // Still read its strictly framed reply; never turn a truncated reply into OK.
    let _ = stream.write_all(body.as_bytes()).await;
    let raw = if method == "POST" && matches!(path, "/api/session" | "/api/invitation") {
        http_client::read_response_with_timeout(&mut stream, Duration::from_secs(60)).await
    } else {
        http_client::read_response(&mut stream).await
    }
    .unwrap();
    let text = String::from_utf8(raw).unwrap();
    let (headers, body) = text.split_once("\r\n\r\n").unwrap();
    let mut payload = String::new();
    if headers
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        let mut rest = body;
        loop {
            let (length, tail) = rest.split_once("\r\n").unwrap();
            let length = usize::from_str_radix(length.split(';').next().unwrap(), 16).unwrap();
            if length == 0 {
                break;
            }
            payload.push_str(&tail[..length]);
            rest = &tail[length + 2..];
        }
    } else {
        payload.push_str(body);
    }
    (
        headers[9..12].parse().unwrap(),
        headers.into(),
        serde_json::from_str(&payload).unwrap_or(Value::Null),
    )
}

fn config(delta: bool) -> moli_energy::Config {
    let value = if delta {
        json!({"periodic":[{"id":"day","name":"Daily","cycle":"day","delta":{"producer":"synthetic_source"}}]})
    } else {
        json!({"meter":[{"id":"index","name":"Index","point":"synthetic:meter/index","role":"total","reset":"never"}],
            "periodic":[{"id":"day","name":"Daily","cycle":"day","meter":"index"}]})
    };
    serde_json::from_value(value).unwrap()
}

async fn scenario(
    delta: bool,
) -> (
    tempfile::TempDir,
    String,
    CancellationToken,
    Vec<tokio::task::JoinHandle<()>>,
) {
    scenario_with_demo(delta, false).await
}
async fn scenario_with_demo(
    delta: bool,
    demo: bool,
) -> (
    tempfile::TempDir,
    String,
    CancellationToken,
    Vec<tokio::task::JoinHandle<()>>,
) {
    let dir = tempfile::tempdir().unwrap();
    let hub = moli_runtime::Hub::new(moli_runtime::HubOptions {
        secrets: Some((
            dir.path().join("secrets.enc"),
            moli_runtime::MasterKey::generate().unwrap(),
        )),
        ..moli_runtime::HubOptions::default()
    })
    .unwrap();
    let cancel = CancellationToken::new();
    let (energy, recorder) = moli_energy::Energy::start(
        &hub,
        &dir.path().join("energy.db"),
        config(delta),
        cancel.clone(),
    )
    .unwrap();
    let options = moli_api::Options {
        energy: Some(energy),
        ui_pin: Some(moli_api::UiPin::new("482915")),
        home_path: Some(dir.path().join("home.json")),
        demo,
        ..moli_api::Options::default()
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let app = moli_api::router(hub, cancel.clone(), &options)
        .into_make_service_with_connect_info::<std::net::SocketAddr>();
    let stop = cancel.clone();
    let server = tokio::spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(stop.cancelled_owned())
            .await
            .unwrap();
    });
    (dir, addr, cancel, vec![recorder, server])
}

async fn owner(addr: &str) -> String {
    let (status, headers, _) =
        request(addr, "POST", "/api/session", r#"{"pin":"482915"}"#, "").await;
    assert_eq!(status, 200);
    let cookie = headers
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            (key.eq_ignore_ascii_case("set-cookie") && value.trim().starts_with("moli_session="))
                .then(|| value.trim().split(';').next().unwrap().to_owned())
        })
        .unwrap();
    format!("Cookie: {cookie}\r\n")
}

async fn harvest(cancel: CancellationToken, tasks: Vec<tokio::task::JoinHandle<()>>) {
    cancel.cancel();
    let mut failed = false;
    for mut task in tasks {
        match tokio::time::timeout(Duration::from_secs(5), &mut task).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => failed = true,
            Err(_) => {
                task.abort();
                let _ = task.await;
                failed = true;
            }
        }
    }
    assert!(!failed, "owned fixture tasks must be harvested");
}

#[tokio::test]
async fn owned_periodic_route_requires_owner_before_body_and_get_never_mutates() {
    let (_dir, addr, cancel, tasks) = scenario(false).await;
    let mut work = tokio::spawn(async move {
        let denied = request(
            &addr,
            "POST",
            "/api/energy/periodic/day",
            &"x".repeat(9000),
            "x-moli-origin: ui\r\n",
        )
        .await
        .0;
        let headers = owner(&addr).await;
        let first = request(&addr, "GET", "/api/energy/periodic/day", "", &headers).await;
        let again = request(&addr, "GET", "/api/energy/periodic/day", "", &headers).await;
        let cross = request(
            &addr,
            "POST",
            "/api/energy/periodic/day",
            "{}",
            &(headers + "Origin: http://foreign.example\r\n"),
        )
        .await
        .0;
        (denied, first, again, cross)
    });
    let result = tokio::time::timeout(Duration::from_secs(75), &mut work).await;
    if result.is_err() {
        work.abort();
        let _ = work.await;
    }
    harvest(cancel, tasks).await;
    let (denied, first, again, cross) = result.unwrap().unwrap();
    assert_eq!(
        denied, 403,
        "owner gate must run before JSON/body rejection"
    );
    assert_eq!(
        first.0, 200,
        "functional baseline red: C8 has no owned resource"
    );
    assert_eq!(first.2, again.2);
    assert_eq!(first.2["control_revision"], 0);
    assert_eq!(cross, 403);
}

#[tokio::test]
async fn owned_periodic_rest_delta_counts_first_sample_and_duplicate_without_a_hub_point() {
    let (_dir, addr, cancel, tasks) = scenario(true).await;
    let mut work = tokio::spawn(async move {
        let headers = owner(&addr).await;
        let view = request(&addr, "GET", "/api/energy/periodic/day", "", &headers)
            .await
            .2;
        let ts = view["activated_at"].as_u64().unwrap() + 1;
        while moli_core::now_ms() < ts {
            tokio::task::yield_now().await;
        }
        let body = json!({"kind":"delta_sample","producer":"synthetic_source","delivery_sequence":1,"ts":ts,"kwh":0.3}).to_string();
        let accepted = request(&addr, "POST", "/api/energy/periodic/day", &body, &headers).await;
        let duplicate = request(&addr, "POST", "/api/energy/periodic/day", &body, &headers).await;
        let summary = request(&addr, "GET", "/api/energy", "", "").await.2;
        let observed = ["current", "previous"]
            .iter()
            .map(|name| &summary["periodic"][0][*name])
            .find(|window| window["kwh"].is_number())
            .unwrap();
        let cycle = observed["from"].as_u64().unwrap();
        let control = json!({"kind":"correction","request_id":"adjustment","expected_revision":0,
            "cycle_start":cycle,"bucket":"unpriced","delta_kwh":-0.1})
        .to_string();
        let adjusted = request(
            &addr,
            "POST",
            "/api/energy/periodic/day",
            &control,
            &headers,
        )
        .await;
        let control_retry = request(
            &addr,
            "POST",
            "/api/energy/periodic/day",
            &control,
            &headers,
        )
        .await;
        let delivery_retry =
            request(&addr, "POST", "/api/energy/periodic/day", &body, &headers).await;
        let net = request(&addr, "GET", "/api/energy", "", "").await.2;
        let too_big = request(
            &addr,
            "POST",
            "/api/energy/periodic/day",
            &"x".repeat(9000),
            &headers,
        )
        .await
        .0;
        (
            accepted,
            duplicate,
            summary,
            too_big,
            adjusted,
            control_retry,
            delivery_retry,
            net,
            cycle,
        )
    });
    let result = tokio::time::timeout(Duration::from_secs(75), &mut work).await;
    if result.is_err() {
        work.abort();
        let _ = work.await;
    }
    harvest(cancel, tasks).await;
    let (
        accepted,
        duplicate,
        summary,
        too_big,
        adjusted,
        control_retry,
        delivery_retry,
        net,
        cycle,
    ) = result.unwrap().unwrap();
    assert_eq!(accepted.0, 200);
    assert_eq!(duplicate.0, 200);
    assert_eq!(duplicate.2["duplicate"], true);
    let quantity: f64 = ["current", "previous"]
        .iter()
        .filter_map(|name| summary["periodic"][0][*name]["kwh"].as_f64())
        .sum();
    assert_eq!(quantity, 0.3);
    assert!(summary["periodic"][0]["point"].is_null());
    assert_eq!(too_big, 413);
    assert_eq!(adjusted.0, 200);
    assert_eq!(control_retry.2["duplicate"], true);
    assert_eq!(delivery_retry.2["duplicate"], true);
    assert_adjusted_window(&net, cycle);
}

fn person_cookie(headers: &str) -> String {
    headers
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            (key.eq_ignore_ascii_case("set-cookie") && value.trim().starts_with("moli_person="))
                .then(|| value.trim().split(';').next().unwrap().to_owned())
        })
        .unwrap()
}
async fn guest(addr: &str, owner: &str) -> String {
    let draft = json!({"name":"Synthetic guest","role":"guest","rooms":[]}).to_string();
    let (status, _, person) = request(addr, "POST", "/api/people", &draft, owner).await;
    assert_eq!(status, 201);
    let id = person["id"].as_str().unwrap();
    let (status, _, invitation) =
        request(addr, "POST", &format!("/api/people/{id}/invite"), "", owner).await;
    assert_eq!(status, 200);
    let body = json!({"code":invitation["code"],"password":"synthetic guest password"}).to_string();
    let (status, headers, _) = request(
        addr,
        "POST",
        "/api/invitation",
        &body,
        "X-Forwarded-For: 203.0.113.9\r\n",
    )
    .await;
    assert_eq!(status, 200);
    format!(
        "X-Forwarded-For: 203.0.113.9\r\nCookie: {}\r\nx-moli-origin: ui\r\n",
        person_cookie(&headers)
    )
}

#[tokio::test]
async fn owned_periodic_guest_stranger_and_demo_visitor_cannot_write_or_inspect() {
    let (_dir, addr, cancel, tasks) = scenario(false).await;
    let mut work = tokio::spawn(async move {
        let headers = owner(&addr).await;
        let guest = guest(&addr, &headers).await;
        let mut codes = Vec::new();
        for header in [
            guest.as_str(),
            "X-Forwarded-For: 203.0.113.10\r\nx-moli-origin: ui\r\n",
        ] {
            codes.push(
                request(&addr, "GET", "/api/energy/periodic/day", "", header)
                    .await
                    .0,
            );
            codes.push(
                request(&addr, "POST", "/api/energy/periodic/day", "{}", header)
                    .await
                    .0,
            );
        }
        let view = request(&addr, "GET", "/api/energy/periodic/day", "", &headers)
            .await
            .2;
        (codes, view)
    });
    let result = tokio::time::timeout(Duration::from_secs(90), &mut work).await;
    if result.is_err() {
        work.abort();
        let _ = work.await;
    }
    harvest(cancel, tasks).await;
    let (codes, view) = result.unwrap().unwrap();
    assert!(codes.into_iter().all(|code| code == 403));
    assert_eq!(view["control_revision"], 0);
    let (_dir, addr, cancel, tasks) = scenario_with_demo(false, true).await;
    let mut work = tokio::spawn(async move {
        let headers = owner(&addr).await + "X-Forwarded-For: 203.0.113.9\r\n";
        let inspect = request(&addr, "GET", "/api/energy/periodic/day", "", &headers).await;
        let response = request(
            &addr,
            "POST",
            "/api/energy/periodic/day",
            "{}",
            "x-moli-origin: ui\r\n",
        )
        .await;
        (inspect, response)
    });
    let result = tokio::time::timeout(Duration::from_secs(75), &mut work).await;
    if result.is_err() {
        work.abort();
        let _ = work.await;
    }
    harvest(cancel, tasks).await;
    let (inspect, response) = result.unwrap().unwrap();
    assert_eq!(response.0, 403);
    assert_eq!(inspect.0, 403);
}

#[tokio::test]
async fn owned_periodic_rate_limit_cannot_be_raised_by_ui_and_rejections_do_not_advance() {
    let (_dir, addr, cancel, tasks) = scenario(false).await;
    let mut work = tokio::spawn(async move {
        let headers = owner(&addr).await + "x-moli-origin: ui\r\n";
        let body = json!({"kind":"correction","request_id":"no_balance","expected_revision":0,
            "cycle_start":0,"bucket":"unpriced","delta_kwh":0.1})
        .to_string();
        let mut statuses = Vec::new();
        for _ in 0..31 {
            statuses.push(
                request(&addr, "POST", "/api/energy/periodic/day", &body, &headers)
                    .await
                    .0,
            );
        }
        let view = request(&addr, "GET", "/api/energy/periodic/day", "", &headers)
            .await
            .2;
        (statuses, view)
    });
    let result = tokio::time::timeout(Duration::from_secs(75), &mut work).await;
    if result.is_err() {
        work.abort();
        let _ = work.await;
    }
    harvest(cancel, tasks).await;
    let (statuses, view) = result.unwrap().unwrap();
    assert!(statuses[..30].iter().all(|status| *status == 422));
    assert_eq!(statuses[30], 429);
    assert_eq!(view["control_revision"], 0);
    assert!(view["state"].is_null());
}

fn assert_adjusted_window(net: &serde_json::Value, cycle: u64) {
    let window = ["current", "previous"]
        .iter()
        .map(|name| &net["periodic"][0][*name])
        .find(|window| window["from"].as_u64() == Some(cycle))
        .unwrap();
    assert_eq!(window["consumed_kwh"], 0.3);
    assert!(window["adjusted"].as_bool().unwrap());
    assert!((window["kwh"].as_f64().unwrap() - 0.2).abs() < 1e-9);
    assert!(window["cost"].is_null());
}
