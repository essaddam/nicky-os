//! Exact fixture oracle, subscribed before the unmodified demo drivers start.
use moli_core::{InstanceId, Origin, PointId, Value};
use moli_courtier::{Credentials, MqttBus, Peer, Role};
use moli_modules::{Mode, ModuleLink, health::Cadence, wire::nonce};
use moli_runtime::{
    CommandPermit, Driver, Hub, HubOptions,
    mqtt::{
        HubMqtt, ObserverContext, ObserverSession,
        legacy::{Facade, Spec},
    },
    spawn_driver,
};
use std::{collections::BTreeMap, sync::Arc, time::Duration};
use tokio_util::sync::CancellationToken;

struct Demo {
    spec: Spec,
    driver: Arc<dyn Driver>,
}

fn fixtures() -> (Vec<Demo>, BTreeMap<String, serde_json::Value>) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/villa");
    let config: toml::Value =
        toml::from_str(&std::fs::read_to_string(root.join("moli.toml")).unwrap()).unwrap();
    let mut drivers = Vec::new();
    let mut expected = BTreeMap::new();
    for entry in config["driver"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["kind"].as_str() == Some("demo"))
    {
        let id = entry["id"].as_str().unwrap();
        let mut options: moli_demo::Config = entry["options"].clone().try_into().unwrap();
        options.fixture = root.join(&options.fixture);
        let data: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&options.fixture).unwrap()).unwrap();
        for row in data["devices"].as_array().unwrap() {
            let device: moli_core::Device = serde_json::from_value(row.clone()).unwrap();
            let native = device.id.as_str().split_once(':').unwrap().1;
            for (key, json) in row["state"].as_object().unwrap() {
                let Some(spec) = device.point(key) else {
                    continue;
                };
                let value = Value::from_json(json.get("value").unwrap_or(json));
                if value == Value::Null
                    || !spec.access.read
                    || spec.kind.is_occurrence()
                    || moli_core::privacy::code_property(key)
                {
                    continue;
                }
                let canonical = moli_core::validate(&spec.kind, &value).unwrap();
                assert!(
                    expected
                        .insert(
                            format!("{id}:{native}/{key}"),
                            serde_json::to_value(canonical).unwrap()
                        )
                        .is_none()
                );
            }
        }
        drivers.push(Demo {
            spec: Spec {
                module: moli_modules::Module {
                    id: id.into(),
                    kind: "demo".into(),
                    source_ref: id.into(),
                    enabled: true,
                },
                cadence: Cadence::default(),
                devices: BTreeMap::new(),
            },
            driver: Arc::new(moli_demo::Demo::new(options).unwrap()),
        });
    }
    (drivers, expected)
}

type Server = Option<tokio::task::JoinHandle<anyhow::Result<()>>>;
async fn links(
    bus: &MqttBus,
    ids: Vec<String>,
    mode: Mode,
    stop: &CancellationToken,
) -> (ModuleLink, ModuleLink, Server) {
    let role = Role::Module { ids };
    if mode == Mode::Merged {
        return (
            ModuleLink::Local(bus.link(Role::Hub).unwrap()),
            ModuleLink::Local(bus.link(role).unwrap()),
            None,
        );
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let hub = Credentials {
        client_id: "demo_hub".into(),
        token: nonce().unwrap(),
    };
    let native = Credentials {
        client_id: "demo_facade".into(),
        token: nonce().unwrap(),
    };
    let peers = vec![
        Peer {
            credentials: hub.clone(),
            role: Role::Hub,
            generation: nonce().unwrap(),
        },
        Peer {
            credentials: native.clone(),
            role: role.clone(),
            generation: nonce().unwrap(),
        },
    ];
    let server = tokio::spawn(moli_courtier::serve_tcp(
        listener,
        bus.clone(),
        peers,
        stop.clone(),
    ));
    let hub = ModuleLink::remote(port, &hub, Role::Hub).await.unwrap();
    let native = ModuleLink::remote(port, &native, role).await.unwrap();
    (hub, native, Some(server))
}

async fn collect(
    mut observer: ObserverSession,
    expected: BTreeMap<String, serde_json::Value>,
) -> anyhow::Result<BTreeMap<String, serde_json::Value>> {
    let due = tokio::time::Instant::now() + Duration::from_secs(10);
    let mut actual = BTreeMap::new();
    while actual.len() < expected.len() {
        let packet = tokio::time::timeout_at(due, observer.recv())
            .await
            .map_err(|_| {
                anyhow::anyhow!(
                    "missing fixture keys: {:?}",
                    expected
                        .keys()
                        .filter(|key| !actual.contains_key(*key))
                        .collect::<Vec<_>>()
                )
            })??;
        if !packet.topic.starts_with("moli/v1/val/") {
            continue;
        }
        let frame: serde_json::Value = serde_json::from_slice(&packet.body)?;
        let point = frame["point"].as_str().unwrap();
        if expected.contains_key(point) && !actual.contains_key(point) {
            anyhow::ensure!(
                frame["value"] == expected[point],
                "initial fixture value differs for {point}: {} != {}",
                frame["value"],
                expected[point]
            );
            anyhow::ensure!(
                frame["stamp"]["quality"] == "simulated" || frame["stamp"]["quality"] == "cached",
                "demo provenance differs"
            );
            actual.insert(point.to_owned(), frame["value"].clone());
        }
    }
    Ok(actual)
}

#[tokio::test]
async fn v7_every_demo_fixture_value_crosses_in_hub_val_on_one_worker() {
    exercise().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn v7_every_demo_fixture_value_crosses_in_hub_val_on_two_workers() {
    exercise().await;
}

async fn exercise() {
    for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
        eprintln!("WIRE_MODE {mode:?}");
        let (drivers, expected) = fixtures();
        assert!(drivers.len() >= 20 && expected.len() > 400);
        let hub = Hub::new(HubOptions::default()).unwrap();
        let stop = CancellationToken::new();
        let broker_stop = CancellationToken::new();
        let bus = MqttBus::start().unwrap();
        let specs = drivers.iter().map(|d| d.spec.clone()).collect::<Vec<_>>();
        let facade = Facade::prepare(&hub, &specs, stop.clone()).unwrap();
        let (input, native, server) = links(
            &bus,
            specs.iter().map(|s| s.module.id.clone()).collect(),
            mode,
            &broker_stop,
        )
        .await;
        let (gateway, transport) = HubMqtt::start(
            hub.clone(),
            input,
            specs.into_iter().map(|s| s.module).collect(),
            stop.clone(),
        )
        .await
        .unwrap();
        let observer = gateway
            .open(ObserverContext {
                origin: Origin::Ui,
                actor: "Synthetic demo oracle".into(),
                permit: CommandPermit::new(|_: &PointId| true),
            })
            .unwrap();
        let reader = tokio::spawn(collect(observer, expected.clone()));
        tokio::task::yield_now().await;
        let facade = tokio::spawn(facade.run(native));
        let tasks = drivers
            .into_iter()
            .map(|d| {
                spawn_driver(
                    &hub,
                    InstanceId::from(d.spec.module.id.as_str()),
                    d.driver,
                    stop.clone(),
                )
            })
            .collect::<Vec<_>>();
        let result = reader.await.unwrap();
        if result.is_err() {
            eprintln!("WIRE_OWNERS {:?}", gateway.owners());
        }
        stop.cancel();
        for task in tasks {
            task.await.unwrap();
        }
        facade.await.unwrap().unwrap();
        transport.await.unwrap().unwrap();
        broker_stop.cancel();
        if let Some(server) = server {
            server.await.unwrap().unwrap();
        }
        bus.stop().unwrap();
        assert_eq!(
            result.unwrap(),
            expected,
            "exact fixture oracle for {mode:?}"
        );
    }
}
