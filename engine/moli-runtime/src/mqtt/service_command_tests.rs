//! The live Hub command capability reaches the actual private HTTP handoff.
use super::*;
use crate::mqtt::{
    http_services::{Allowed, HttpRequest, HttpTransport},
    services::HubServices,
};
use moli_modules::{
    Adapter, BoxFuture, Command, Observation,
    fixtures::synthetic::Synthetic,
    services::{Request, Response, ServiceBoot, ServicePool, Services},
};
use std::sync::atomic::{AtomicBool, AtomicUsize};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::Notify,
};
struct ControlledHttp {
    connected: Arc<Notify>,
    release_connect: Arc<Notify>,
    emitted: Arc<Notify>,
    hold_connect: bool,
}
impl HttpTransport for ControlledHttp {
    fn send(&self, input: HttpRequest, allowed: Allowed) -> BoxFuture<'_, Response> {
        Box::pin(async move {
            let url = moli_net::WebUrl::parse(&input.url).unwrap();
            let mut stream = tokio::net::TcpStream::connect((url.host.as_str(), url.port))
                .await
                .unwrap();
            self.connected.notify_one();
            if self.hold_connect {
                self.release_connect.notified().await;
            }
            if !allowed() {
                return Response::Failed { after_send: false };
            }
            stream.write_all(b"POST /fixture HTTP/1.1\r\nHost: fixture\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await.unwrap();
            self.emitted.notify_one();
            let mut bytes = Vec::new();
            stream.read_to_end(&mut bytes).await.unwrap();
            Response::Http {
                status: 200,
                body: bytes,
            }
        })
    }
}
struct HttpModule {
    url: String,
    change: Arc<AtomicBool>,
    changed: AtomicBool,
    issue: Issue,
}
impl Adapter for HttpModule {
    fn take_description(&mut self) -> Vec<moli_core::Device> {
        vec![Synthetic::new("fixture_one").device("device")]
    }
    fn description_update(&self) -> BoxFuture<'_, Result<Option<Vec<moli_core::Device>>>> {
        Box::pin(async move {
            Ok(if self.change.swap(false, Ordering::AcqRel) {
                self.changed.store(true, Ordering::Release);
                Some(vec![Synthetic::new("fixture_one").device("next")])
            } else {
                None
            })
        })
    }
    fn observe(&self, _: u64) -> BoxFuture<'_, Result<Vec<Observation>>> {
        Box::pin(async move {
            Ok(vec![Observation {
                revision: None,
                point: PointId::from(if self.changed.load(Ordering::Acquire) {
                    "fixture_one:next/on"
                } else {
                    "fixture_one:device/on"
                }),
                value: Value::Bool(false),
            }])
        })
    }
    fn execute<'a>(
        &'a self,
        command: Command,
        services: &'a Services,
    ) -> BoxFuture<'a, Result<Issue>> {
        Box::pin(async move {
            let response = command
                .http(
                    services,
                    Request::Http {
                        url: self.url.clone(),
                        method: "POST".into(),
                        headers: BTreeMap::default(),
                        body: vec![],
                        timeout_ms: 1000,
                        expires_ms: command.expires_ms,
                        command: None,
                    },
                )
                .await?;
            Ok(match response {
                Response::Http { .. } => self.issue,
                Response::Failed { after_send: true } => Issue::Uncertain,
                _ => Issue::NotSent,
            })
        })
    }
}
struct Running {
    hub: Hub,
    gateway: Gateway,
    stop: CancellationToken,
    host: JoinHandle<Result<()>>,
    actor: JoinHandle<Result<()>>,
    worker: JoinHandle<Result<()>>,
    services: Option<JoinHandle<Result<()>>>,
    bus: moli_courtier::MqttBus,
    connected: Arc<Notify>,
    release_connect: Arc<Notify>,
    emitted: Arc<Notify>,
    release_response: Arc<Notify>,
    requests: Arc<AtomicUsize>,
    server: JoinHandle<()>,
    change: Arc<AtomicBool>,
}
struct DeviceServer {
    url: String,
    release_response: Arc<Notify>,
    requests: Arc<AtomicUsize>,
    server: JoinHandle<()>,
}
async fn device_server() -> DeviceServer {
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let port = listener.local_addr().unwrap().port();
    let release_response = Arc::new(Notify::new());
    let requests = Arc::new(AtomicUsize::new(0));
    let response = release_response.clone();
    let count = requests.clone();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut bytes = vec![0; 4096];
        let got = stream.read(&mut bytes).await.unwrap();
        if got > 0 {
            count.fetch_add(1, Ordering::AcqRel);
            response.notified().await;
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                .await
                .unwrap();
        }
    });
    DeviceServer {
        url: format!("http://127.0.0.1:{port}/fixture"),
        release_response,
        requests,
        server,
    }
}
struct PrivateCapability {
    services: Services,
    listener: Option<JoinHandle<Result<()>>>,
}
async fn private_capability(
    remote: bool,
    pool: ServicePool,
    stop: &CancellationToken,
) -> PrivateCapability {
    let mut services = None;
    let capability = if remote {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let boot = ServiceBoot {
            port: listener.local_addr().unwrap().port(),
            tokens: BTreeMap::from([("fixture_one".into(), nonce().unwrap())]),
        };
        services = Some(tokio::spawn(moli_modules::services::serve(
            listener,
            boot.clone(),
            pool,
            stop.clone(),
        )));
        Services::remote("fixture_one", &boot).unwrap()
    } else {
        Services::local("fixture_one", pool)
    };
    PrivateCapability {
        services: capability,
        listener: services,
    }
}
impl Running {
    async fn new(remote: bool, hold_connect: bool, issue: Issue, deadline: Duration) -> Self {
        let DeviceServer {
            url,
            release_response,
            requests,
            server,
        } = device_server().await;
        let connected = Arc::new(Notify::new());
        let release_connect = Arc::new(Notify::new());
        let emitted = Arc::new(Notify::new());
        let hub = Hub::new(HubOptions {
            command_timeout: deadline,
            ..Default::default()
        })
        .unwrap();
        let stop = CancellationToken::new();
        let transport = Arc::new(ControlledHttp {
            connected: connected.clone(),
            release_connect: release_connect.clone(),
            emitted: emitted.clone(),
            hold_connect,
        });
        let (pool, worker) =
            ServicePool::new(Arc::new(HubServices::with_http(hub.clone(), transport)));
        let worker = tokio::spawn(worker.run(stop.clone()));
        let PrivateCapability {
            services: capability,
            listener: services,
        } = private_capability(remote, pool, &stop).await;
        let bus = moli_courtier::MqttBus::start().unwrap();
        let spec = Module {
            id: "fixture_one".into(),
            kind: "external".into(),
            enabled: true,
            source_ref: "fixture".into(),
        };
        let change = Arc::new(AtomicBool::new(false));
        let module = ModuleContext::with_adapter(
            spec.clone(),
            nonce().unwrap(),
            Box::new(HttpModule {
                url,
                change: change.clone(),
                changed: AtomicBool::new(false),
                issue,
            }),
            capability,
        )
        .unwrap();
        let (gateway, actor) = HubMqtt::start(
            hub.clone(),
            ModuleLink::Local(bus.link(moli_courtier::Role::Hub).unwrap()),
            vec![spec],
            stop.clone(),
        )
        .await
        .unwrap();
        let host = tokio::spawn(moli_modules::host::run(
            ModuleLink::Local(
                bus.link(moli_courtier::Role::Module {
                    ids: vec!["fixture_one".into()],
                })
                .unwrap(),
            ),
            vec![module],
            stop.clone(),
        ));
        tokio::time::timeout(Duration::from_secs(2), async {
            while hub.state(&PointId::from("fixture_one:device/on")).is_none() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        Self {
            hub,
            gateway,
            stop,
            host,
            actor,
            worker,
            services,
            bus,
            connected,
            release_connect,
            emitted,
            release_response,
            requests,
            server,
            change,
        }
    }
    fn request(&self, id: &str, live: Arc<AtomicBool>) -> ObserverSession {
        let session = self
            .gateway
            .open(ObserverContext {
                origin: Origin::Ui,
                actor: "synthetic".into(),
                permit: CommandPermit::new(move |_| live.load(Ordering::Acquire)),
            })
            .unwrap();
        let request = Frame::Request {
            v: 1,
            epoch: session.epoch.clone(),
            id: id.into(),
            point: PointId::from("fixture_one:device/on"),
            value: Value::Bool(true),
            generation: self.gateway.owners()[0].generation.clone().unwrap(),
            catalogue: 1,
        };
        session
            .publish(&session.request_topic(), &request.encode().unwrap(), false)
            .unwrap();
        session
    }
    async fn close(self) {
        self.stop.cancel();
        self.host.await.unwrap().unwrap();
        self.actor.await.unwrap().unwrap();
        if let Some(services) = self.services {
            services.await.unwrap().unwrap();
        }
        self.worker.await.unwrap().unwrap();
        self.server.await.unwrap();
        self.bus.stop().unwrap();
    }
}
#[tokio::test]
async fn revocation_during_http_connection_prevents_the_business_request_in_both_service_topologies()
 {
    for remote in [false, true] {
        let running = Running::new(remote, true, Issue::Confirmed, Duration::from_secs(2)).await;
        let live = Arc::new(AtomicBool::new(true));
        let mut session = running.request("revoked", live.clone());
        tokio::time::timeout(Duration::from_secs(1), running.connected.notified())
            .await
            .unwrap();
        live.store(false, Ordering::Release);
        running.release_connect.notify_one();
        let result = reply(&mut session, "revoked").await;
        assert_eq!(result["status"], "non_envoye");
        assert_eq!(result["sent"], false);
        assert_eq!(running.requests.load(Ordering::Acquire), 0);
        running.close().await;
    }
}
#[tokio::test]
async fn late_acquired_http_result_keeps_its_credit_and_trace_through_replacement_and_shutdown() {
    for remote in [false, true] {
        for status in [Issue::Confirmed, Issue::Failed] {
            let running = Running::new(remote, false, status, Duration::from_millis(100)).await;
            let original = running.gateway.owners()[0].generation.clone().unwrap();
            let mut session = running.request("late", Arc::new(AtomicBool::new(true)));
            tokio::time::timeout(Duration::from_secs(1), running.emitted.notified())
                .await
                .unwrap();
            let result = reply(&mut session, "late").await;
            assert_eq!(result["status"], "incertain");
            assert!(result["sent"].is_null());
            assert_eq!(running.hub.module_in_flight(), 1);
            running.change.store(true, Ordering::Release);
            tokio::time::timeout(Duration::from_secs(2), async {
                while running.gateway.owners()[0].generation.as_deref() == Some(original.as_str()) {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            running.stop.cancel();
            tokio::task::yield_now().await;
            assert!(!running.host.is_finished());
            assert!(!running.actor.is_finished());
            running.release_response.notify_one();
            tokio::time::timeout(Duration::from_secs(2), async {
                while running.hub.module_completions().is_empty() {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            let acquired = running.hub.module_completions();
            assert_eq!(acquired.len(), 1);
            assert_eq!(acquired[0].status, status);
            assert!(acquired[0].late);
            assert_eq!(acquired[0].generation, original);
            assert_eq!(running.hub.module_in_flight(), 0);
            assert_eq!(
                running
                    .hub
                    .state(&PointId::from("fixture_one:device/on"))
                    .unwrap()
                    .value,
                Value::Bool(false)
            );
            assert!(running.hub.journal(20).iter().filter(|row|matches!(&row.action,moli_core::Action::Command{point,..}if point.as_str()=="fixture_one:device/on")).count()>=2);
            running.close().await;
        }
    }
}

#[tokio::test]
async fn retired_module_transport_does_not_release_an_http_operation_still_owned_by_the_core() {
    for remote in [false, true] {
        let running =
            Running::new(remote, false, Issue::Confirmed, Duration::from_millis(100)).await;
        let mut session = running.request("retired", Arc::new(AtomicBool::new(true)));
        tokio::time::timeout(Duration::from_secs(1), running.emitted.notified())
            .await
            .unwrap();
        assert_eq!(reply(&mut session, "retired").await["status"], "incertain");
        let generation = running.gateway.owners()[0].generation.clone().unwrap();
        running.host.abort();
        let host = running.host.await.unwrap_err();
        assert!(host.is_cancelled());
        let source = running
            .bus
            .link(moli_courtier::Role::Module {
                ids: vec!["fixture_one".into()],
            })
            .unwrap();
        source
            .publisher()
            .publish(
                &topic("in", "fixture_one"),
                &Frame::Lost {
                    v: 1,
                    module: "fixture_one".into(),
                    generation,
                }
                .encode()
                .unwrap(),
                false,
            )
            .unwrap();
        tokio::time::timeout(Duration::from_secs(1), async {
            while running.hub.module_completions().is_empty() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert_eq!(running.hub.module_in_flight(), 1);
        running.stop.cancel();
        tokio::task::yield_now().await;
        assert!(!running.actor.is_finished());
        assert!(!running.worker.is_finished());
        running.release_response.notify_one();
        running.actor.await.unwrap().unwrap();
        if let Some(services) = running.services {
            services.await.unwrap().unwrap();
        }
        running.worker.await.unwrap().unwrap();
        running.server.await.unwrap();
        assert_eq!(running.hub.module_in_flight(), 0);
        assert_eq!(running.hub.module_completions()[0].status, Issue::Uncertain);
        drop(source);
        running.bus.stop().unwrap();
    }
}
