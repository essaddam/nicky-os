//! The real serve/core boot path under the separate master.
pub mod support;
use anyhow::Context as _;
use std::time::Duration;
const REFUSAL_MARGIN_MS: u64 = 250;
#[tokio::test]
async fn v7_t01_t09_real_core_serves_two_fixture_instances_and_disables_all_modules() {
    let running = support::Assembly::start(moli_modules::plan::Mode::Merged).await;
    let devices = running.devices().await;
    running.stop();
    assert_eq!(devices.as_array().unwrap().len(), 2);
    assert!(
        devices
            .as_array()
            .unwrap()
            .iter()
            .all(|device| device["online"] == true)
    );
    let disabled = support::Assembly::disabled().await;
    let status = disabled.get("/api/modules-fixture").await;
    let children = disabled.children.clone();
    disabled.stop();
    assert_eq!(status["enabled"], true);
    assert_eq!(
        status["ownership"].as_array().unwrap().len(),
        1,
        "the household still uses the facade"
    );
    assert_eq!(children.len(), 1);
    assert_eq!(children[0]["role"], "core");
    let layout:moli_modules::Layout=toml::from_str("mode='merged'\n[[modules]]\nid='disabled'\nkind='ariston'\nsource_ref='disabled_source'\nenabled=false\n").unwrap();
    assert!(layout.plan().unwrap().is_empty());
}
#[tokio::test]
async fn v7_t01_t03_positive_authenticated_mqtt_ws_reaches_the_real_host_and_result() {
    let running = support::Assembly::start(moli_modules::plan::Mode::Merged).await;
    let outcome = async {
        let mut observer = running.observer().await?;
        let device = observer.descriptions["fixture_one"]["devices"][0]["id"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("fixture device"))?
            .to_owned();
        let point = format!("{device}/on");
        let before = observer.values[&point]["value"]
            .as_bool()
            .ok_or_else(|| anyhow::anyhow!("fixture boolean"))?;
        let start = observer.seen.len();
        let result = observer
            .command("positive_ws", &point, serde_json::json!(!before))
            .await?;
        let _ = observer.snapshot("after_command").await?;
        let echo = observer.seen[start..]
            .iter()
            .any(|value| value["point"] == point && value["value"] == !before);
        let after = observer.values[&point]["value"].clone();
        observer.close().await?;
        Ok::<_, anyhow::Error>((result, echo, before, after))
    }
    .await;
    running.stop();
    let (result, echo, before, after) = outcome.unwrap();
    assert_eq!(result["status"], "non_envoye");
    assert_eq!(result["reason"], "simulation");
    assert_eq!(result["sent"], false);
    assert_eq!(result["state_confirmed"], false);
    assert!(result.get("native").is_none());
    assert!(!echo);
    assert_eq!(after, before);
}
#[tokio::test]
async fn v7_t15_real_session_revocation_crosses_transit_before_the_real_host_encoder() {
    use moli_courtier::{Credentials, MqttBus, Peer, Role};
    use moli_modules::{ModuleContext, ModuleLink, plan::Module, wire::nonce};
    use tokio_util::sync::CancellationToken;
    let root = CancellationToken::new();
    let host_stop = root.child_token();
    let core_stop = root.child_token();
    let broker_stop = root.child_token();
    let api_stop = root.child_token();
    let hub = moli_runtime::Hub::new(moli_runtime::HubOptions::default()).unwrap();
    let bus = MqttBus::start().unwrap();
    let spec = Module {
        id: "fixture_one".into(),
        kind: "ariston".into(),
        enabled: true,
        source_ref: "transit_source".into(),
    };
    let (gateway, core) = moli_runtime::mqtt::HubMqtt::start(
        hub.clone(),
        ModuleLink::Local(bus.link(Role::Hub).unwrap()),
        vec![spec.clone()],
        core_stop.clone(),
    )
    .await
    .unwrap();
    let credentials = Credentials {
        client_id: "transit_host".into(),
        token: nonce().unwrap(),
    };
    let role = Role::Module {
        ids: vec!["fixture_one".into()],
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let broker_port = listener.local_addr().unwrap().port();
    let owned_bus = bus.clone();
    let broker_cancel = broker_stop.clone();
    let peer = Peer {
        credentials: credentials.clone(),
        role: role.clone(),
        generation: "connection".into(),
    };
    let broker = tokio::spawn(async move {
        moli_courtier::serve_tcp(listener, owned_bus, vec![peer], broker_cancel).await
    });
    let relay = support::transit::Relay::start(broker_port).await.unwrap();
    let gates = relay.gates.clone();
    let link = ModuleLink::remote(relay.port, &credentials, role)
        .await
        .unwrap();
    let module = ModuleContext::new(spec, nonce().unwrap()).unwrap();
    let actor_stop = host_stop.clone();
    let host = tokio::spawn(async move {
        moli_modules::host::run_report(link, vec![module], actor_stop).await
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let shutdown = api_stop.clone();
    let options = moli_api::Options {
        mqtt: Some(gateway),
        ui_pin: Some(moli_api::UiPin::new("482915")),
        ..Default::default()
    };
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            moli_api::router(hub, shutdown.clone(), &options)
                .into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .with_graceful_shutdown(shutdown.cancelled_owned())
        .await
    });
    let scenario = revoke_in_transit(port, &gates).await;
    // On any scenario failure close admission/host before opening the gate.
    // No assertion can leave a held command or an owned actor behind.
    host_stop.cancel();
    core_stop.cancel();
    api_stop.cancel();
    gates.released.notify_one();
    let host = host.await;
    let server = server.await;
    let core = core.await;
    let relay = relay.stop().await;
    broker_stop.cancel();
    let broker = broker.await;
    let stopped = bus.stop();
    let (remaining_at_refusal_ms, reply, closed) = scenario.unwrap();
    assert!(remaining_at_refusal_ms >= REFUSAL_MARGIN_MS && closed);
    let report = host.unwrap().unwrap();
    assert_eq!(report.encoded["fixture_one"], 0);
    // V7 §5.6: caller abandonment before emission is NotSent. The old
    // three-issue host returned Refused for every admission rejection.
    assert_eq!(reply.unwrap()["status"], "not_sent");
    assert!(
        matches!(server, Ok(Ok(())))
            && matches!(core, Ok(Ok(())))
            && relay.is_ok()
            && matches!(broker, Ok(Ok(())))
            && stopped.is_ok()
    );
}

async fn revoke_in_transit(
    port: u16,
    gates: &support::transit::Gates,
) -> anyhow::Result<(u64, Option<serde_json::Value>, bool)> {
    let (code, headers, _) =
        support::http::request(port, "", "POST", "/api/session", r#"{"pin":"482915"}"#).await?;
    anyhow::ensure!(code == 200, "PIN login");
    let cookie = headers
        .lines()
        .find_map(|line| {
            line.strip_prefix("set-cookie: ")
                .or_else(|| line.strip_prefix("Set-Cookie: "))
        })
        .ok_or_else(|| anyhow::anyhow!("cookie"))?
        .split(';')
        .next()
        .unwrap_or_default()
        .to_owned();
    let mut observer = support::ws::Observer::open(port, &cookie, &["fixture_one"])
        .await
        .context("revocation observer bootstrap")?;
    let device = observer.descriptions["fixture_one"]["devices"][0]["id"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("device"))?
        .to_owned();
    let point = format!("{device}/on");
    let before = observer.values[&point]["value"]
        .as_bool()
        .ok_or_else(|| anyhow::anyhow!("boolean"))?;
    observer
        .request_only("transit", &point, serde_json::json!(!before))
        .await?;
    tokio::time::timeout(Duration::from_secs(2), gates.entered.notified())
        .await
        .context("held command reached transit")?;
    let (code, _, _) = support::http::request(port, &cookie, "DELETE", "/api/session", "").await?;
    anyhow::ensure!(code < 300, "session revoke");
    tokio::time::timeout(Duration::from_secs(2), gates.cancelled.notified())
        .await
        .context("cancellation reached transit")?;
    let expires = gates
        .expires
        .lock()
        .unwrap()
        .ok_or_else(|| anyhow::anyhow!("original command expiry absent"))?;
    anyhow::ensure!(
        expires.saturating_sub(moli_core::now_ms()) >= REFUSAL_MARGIN_MS,
        "incomplete revocation witness: insufficient original deadline before release"
    );
    gates.released.notify_one();
    tokio::time::timeout(Duration::from_secs(2), gates.replied.notified())
        .await
        .context("real host refusal reached transit")?;
    // Measure again after the real host result, before waiting for socket
    // close. A late refusal could be expiry, even with cancel before cmd.
    let remaining_at_refusal_ms = expires.saturating_sub(moli_core::now_ms());
    anyhow::ensure!(
        remaining_at_refusal_ms >= REFUSAL_MARGIN_MS,
        "incomplete revocation witness: original deadline margin lost at refusal"
    );
    let reply = gates.reply.lock().unwrap().clone();
    let closed = observer.wait_closed().await;
    Ok::<_, anyhow::Error>((remaining_at_refusal_ms, reply, closed))
}
