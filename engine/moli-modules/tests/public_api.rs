//! External consumers use only the exported kit API, with no runtime dependency.
use anyhow::Result;
use moli_core::{Device, PointId, Value};
use moli_modules::{
    Adapter, BoxFuture, Command, ModuleContext, Observation, Registry,
    fixtures::synthetic::Synthetic,
    plan::Module,
    services::{self, Provider, Request, Response, ServiceBoot, Services},
    wire::{self, Frame, Issue},
};
use std::{collections::BTreeMap, sync::Arc};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
struct ProviderStub;
impl Provider for ProviderStub {
    fn call<'a>(&'a self, module: &'a str, request: Request) -> BoxFuture<'a, Result<Response>> {
        Box::pin(async move {
            assert_eq!(module, "sample");
            Ok(match request {
                Request::Secret { name } => Response::Secret {
                    value: Some(format!("{module}/{name}")),
                },
                _ => Response::Ack,
            })
        })
    }
}
fn spec(kind: &str) -> Module {
    Module {
        id: "sample".into(),
        kind: kind.into(),
        enabled: true,
        source_ref: "fixture".into(),
    }
}
struct Executor {
    issue: Issue,
    emit: bool,
    fail: bool,
    description: Vec<Device>,
    started: Arc<Notify>,
    release: Option<Arc<Notify>>,
}
impl Adapter for Executor {
    fn take_description(&mut self) -> Vec<Device> {
        std::mem::take(&mut self.description)
    }
    fn observe(&self, _: u64) -> BoxFuture<'_, Result<Vec<Observation>>> {
        Box::pin(async { Ok(vec![]) })
    }
    fn execute<'a>(&'a self, command: Command, _: &'a Services) -> BoxFuture<'a, Result<Issue>> {
        Box::pin(async move {
            if self.emit && !command.begin_send() {
                return Ok(Issue::NotSent);
            }
            self.started.notify_one();
            if let Some(release) = &self.release {
                release.notified().await;
            }
            if self.fail {
                anyhow::bail!("synthetic transport loss");
            }
            Ok(self.issue)
        })
    }
}
fn executor(
    issue: Issue,
    emit: bool,
    fail: bool,
    release: Option<Arc<Notify>>,
) -> (ModuleContext, Arc<Notify>) {
    let started = Arc::new(Notify::new());
    let description = vec![Synthetic::new("sample").device("device")];
    let adapter = Executor {
        issue,
        emit,
        fail,
        description,
        started: started.clone(),
        release,
    };
    let context = ModuleContext::with_adapter(
        spec("external"),
        wire::nonce().unwrap(),
        Box::new(adapter),
        Services::unavailable("sample"),
    )
    .unwrap();
    (context, started)
}
fn command(context: &ModuleContext, id: &str) -> Frame {
    Frame::Command {
        v: 1,
        module: "sample".into(),
        generation: context.generation.clone(),
        catalogue: 1,
        id: id.into(),
        point: PointId::from("sample:device/on"),
        value: Value::Bool(true),
        expires_ms: moli_core::now_ms() + 2000,
    }
}
#[tokio::test]
async fn public_registry_and_generic_issues_preserve_the_send_boundary() {
    for (issue, emit, fail, expected) in [
        (Issue::Refused, false, false, Issue::Refused),
        (Issue::NotSent, false, false, Issue::NotSent),
        (Issue::Sent, true, false, Issue::Sent),
        (Issue::Confirmed, true, false, Issue::Confirmed),
        (Issue::Sent, false, true, Issue::NotSent),
        (Issue::Sent, true, true, Issue::Uncertain),
        (Issue::NotSent, true, false, Issue::Uncertain),
    ] {
        let (mut context, _) = executor(issue, emit, fail, None);
        let frame = command(&context, "order");
        let reply = context.accept(frame.clone()).await.unwrap().unwrap();
        assert!(matches!(reply,Frame::Result{status,..} if status == expected));
        assert!(context.accept(frame).await.is_err());
        assert_eq!(context.description().unwrap().devices.len(), 1);
    }
    let unknown = br#"{"v":1,"kind":"result","module":"sample","generation":"one","id":"order","status":"future_result"}"#;
    assert!(matches!(
        Frame::decode(unknown).unwrap(),
        Frame::Result {
            status: Issue::Uncertain,
            ..
        }
    ));
    assert_eq!(Issue::Uncertain.sent(), None);
    let mut registry = Registry::default();
    registry
        .register("another_vendor", |_, _| {
            Ok(Box::new(Synthetic::new("sample")))
        })
        .unwrap();
    assert!(
        registry
            .create(
                spec("another_vendor"),
                wire::nonce().unwrap(),
                Services::unavailable("sample")
            )
            .is_ok()
    );
    assert!(
        registry
            .create(
                spec("unknown"),
                wire::nonce().unwrap(),
                Services::unavailable("sample")
            )
            .is_err()
    );
}
#[tokio::test]
async fn cancellation_blocks_unsent_orders_but_keeps_acquired_results_after_emission() {
    let (mut context, _) = executor(Issue::Confirmed, true, false, None);
    let execution = context
        .prepare(command(&context, "before"))
        .unwrap()
        .unwrap();
    let cancel = |context: &ModuleContext, id: &str| Frame::Cancel {
        v: 1,
        module: "sample".into(),
        generation: context.generation.clone(),
        id: id.into(),
        expires_ms: moli_core::now_ms() + 2000,
    };
    context.prepare(cancel(&context, "before")).unwrap();
    assert!(matches!(
        execution.run().await,
        Frame::Result {
            status: Issue::NotSent,
            ..
        }
    ));
    let release = Arc::new(Notify::new());
    let (mut context, started) = executor(Issue::Confirmed, true, false, Some(release.clone()));
    let execution = context
        .prepare(command(&context, "after"))
        .unwrap()
        .unwrap();
    let task = tokio::spawn(execution.run());
    started.notified().await;
    context.prepare(cancel(&context, "after")).unwrap();
    release.notify_one();
    assert!(matches!(
        task.await.unwrap(),
        Frame::Result {
            status: Issue::Confirmed,
            ..
        }
    ));
}
#[tokio::test]
async fn private_services_keep_the_same_scoped_contract_over_local_and_authenticated_socket() {
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let boot = ServiceBoot {
        port: listener.local_addr().unwrap().port(),
        tokens: BTreeMap::from([("sample".into(), wire::nonce().unwrap())]),
    };
    let stop = CancellationToken::new();
    let (pool, worker) = services::ServicePool::new(Arc::new(ProviderStub));
    let worker = tokio::spawn(worker.run(stop.clone()));
    let task = tokio::spawn(services::serve(
        listener,
        boot.clone(),
        pool.clone(),
        stop.clone(),
    ));
    for services in [
        Services::local("sample", pool),
        Services::remote("sample", &boot).unwrap(),
    ] {
        let result = services
            .call(Request::Secret {
                name: "token".into(),
            })
            .await
            .unwrap();
        assert!(matches!(result,Response::Secret{value:Some(value)} if value=="sample/token"));
        assert!(
            services
                .call(Request::Secret {
                    name: "../foreign".into()
                })
                .await
                .is_err()
        );
        assert!(matches!(
            services.call(Request::Ready).await.unwrap(),
            Response::Ack
        ));
    }
    let mut wrong = boot.clone();
    wrong.tokens.insert("sample".into(), "wrong".into());
    assert!(
        Services::remote("sample", &wrong)
            .unwrap()
            .call(Request::Ready)
            .await
            .is_err()
    );
    assert!(Services::remote("foreign", &boot).is_err());
    assert!(!format!("{boot:?}").contains(boot.tokens["sample"].as_str()));
    stop.cancel();
    task.await.unwrap().unwrap();
    worker.await.unwrap().unwrap();
}
#[tokio::test]
async fn descriptions_use_bounded_base64_and_occurrences_are_not_sampled_values() {
    let mut context = ModuleContext::new(spec("synthetic"), wire::nonce().unwrap()).unwrap();
    let declarations = context.declarations().unwrap();
    for frame in declarations {
        let bytes = frame.encode().unwrap();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert!(json["b64"].is_string());
        assert!(json.get("bytes").is_none());
        Frame::decode(&bytes).unwrap();
    }
    let frames = context.observations(0).await.unwrap();
    assert!(
        frames.iter().any(
            |frame| matches!(frame,Frame::Occur{point,..} if point.as_str().ends_with("/press"))
        )
    );
    for key in ["color.x", "a-B_0", "a"] {
        assert!(wire::point_key(key));
    }
    for key in [".a", "a.", "a..b", "a/b", "é", ""] {
        assert!(!wire::point_key(key));
    }
}

struct SlowPoll {
    observed_command: Arc<std::sync::Mutex<Option<Command>>>,
    started: Arc<Notify>,
    release: Arc<Notify>,
}
impl Adapter for SlowPoll {
    fn take_description(&mut self) -> Vec<Device> {
        vec![Synthetic::new("sample").device("device")]
    }
    fn observe(&self, _: u64) -> BoxFuture<'_, Result<Vec<Observation>>> {
        Box::pin(async {
            tokio::time::sleep(std::time::Duration::from_millis(700)).await;
            Ok(vec![])
        })
    }
    fn execute<'a>(&'a self, command: Command, _: &'a Services) -> BoxFuture<'a, Result<Issue>> {
        Box::pin(async move {
            *self.observed_command.lock().unwrap() = Some(command.clone());
            self.started.notify_one();
            self.release.notified().await;
            Ok(if command.begin_send() {
                Issue::Sent
            } else {
                Issue::NotSent
            })
        })
    }
}
#[tokio::test]
async fn slow_poll_does_not_block_cancellation_and_duplicate_commands_do_not_replace_a_result() {
    let bus = moli_courtier::MqttBus::start().unwrap();
    let mut hub = bus.link(moli_courtier::Role::Hub).unwrap();
    hub.subscribe_ready("moli/v1/in/+").await.unwrap();
    hub.subscribe_ready("moli/v1/res/+").await.unwrap();
    let started = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let observed_command = Arc::new(std::sync::Mutex::new(None));
    let adapter = SlowPoll {
        observed_command: observed_command.clone(),
        started: started.clone(),
        release: release.clone(),
    };
    let context = ModuleContext::with_adapter(
        spec("external"),
        wire::nonce().unwrap(),
        Box::new(adapter),
        Services::unavailable("sample"),
    )
    .unwrap();
    let order = command(&context, "concurrent");
    let generation = context.generation.clone();
    let link = moli_modules::ModuleLink::Local(
        bus.link(moli_courtier::Role::Module {
            ids: vec!["sample".into()],
        })
        .unwrap(),
    );
    let stop = CancellationToken::new();
    let task = tokio::spawn(moli_modules::host::run(link, vec![context], stop.clone()));
    tokio::time::timeout(std::time::Duration::from_secs(2), hub.recv())
        .await
        .unwrap()
        .unwrap();
    hub.publisher()
        .publish("moli/v1/cmd/sample", &order.encode().unwrap(), false)
        .unwrap();
    tokio::time::timeout(std::time::Duration::from_millis(400), started.notified())
        .await
        .unwrap();
    hub.publisher()
        .publish("moli/v1/cmd/sample", &order.encode().unwrap(), false)
        .unwrap();
    hub.publisher()
        .publish(
            "moli/v1/control/sample",
            &Frame::Cancel {
                v: 1,
                module: "sample".into(),
                generation,
                id: "concurrent".into(),
                expires_ms: moli_core::now_ms() + 1000,
            }
            .encode()
            .unwrap(),
            false,
        )
        .unwrap();
    tokio::time::timeout(std::time::Duration::from_millis(400), async {
        loop {
            if observed_command
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|c| !c.wanted())
            {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    release.notify_one();
    let result = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        loop {
            let packet = hub.recv().await.unwrap();
            if packet.topic == "moli/v1/res/sample" {
                break Frame::decode(&packet.body).unwrap();
            }
        }
    })
    .await
    .unwrap();
    assert!(matches!(
        result,
        Frame::Result {
            status: Issue::NotSent,
            ..
        }
    ));
    stop.cancel();
    task.await.unwrap().unwrap();
    drop(hub);
    bus.stop().unwrap();
}

#[tokio::test]
async fn emitted_work_is_owned_until_actual_collection_even_after_the_response_deadline() {
    let release = Arc::new(Notify::new());
    let (mut context, started) = executor(Issue::Confirmed, true, false, Some(release.clone()));
    let mut order = command(&context, "late");
    if let Frame::Command { expires_ms, .. } = &mut order {
        *expires_ms = moli_core::now_ms() + 100;
    }
    let task = tokio::spawn(context.prepare(order).unwrap().unwrap().run());
    started.notified().await;
    let _renewal = context
        .replace_description(vec![Synthetic::new("sample").device("new")])
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(120)).await;
    assert!(!task.is_finished());
    release.notify_one();
    assert!(matches!(
        task.await.unwrap(),
        Frame::Result {
            status: Issue::Confirmed,
            ..
        }
    ));
}

struct ResyncPoll {
    calls: std::sync::atomic::AtomicUsize,
    started: Arc<Notify>,
    release: Arc<Notify>,
}
impl Adapter for ResyncPoll {
    fn take_description(&mut self) -> Vec<Device> {
        vec![Synthetic::new("sample").device("device")]
    }
    fn observe(&self, _: u64) -> BoxFuture<'_, Result<Vec<Observation>>> {
        Box::pin(async move {
            let call = self.calls.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
            if call == 1 {
                self.started.notify_one();
                self.release.notified().await;
            }
            let mut observations = vec![Observation {
                revision: None,
                point: PointId::from("sample:device/on"),
                value: Value::Bool(false),
            }];
            if call == 1 {
                observations.push(Observation {
                    revision: None,
                    point: PointId::from("sample:device/press"),
                    value: Value::Null,
                });
            }
            Ok(observations)
        })
    }
    fn execute<'a>(&'a self, _: Command, _: &'a Services) -> BoxFuture<'a, Result<Issue>> {
        Box::pin(async { Ok(Issue::NotSent) })
    }
}
#[tokio::test]
async fn resync_does_not_consume_or_discard_fresh_occurrences_from_a_concurrent_poll() {
    let bus = moli_courtier::MqttBus::start().unwrap();
    let mut hub = bus.link(moli_courtier::Role::Hub).unwrap();
    hub.subscribe_ready("moli/v1/in/+").await.unwrap();
    let started = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let adapter = ResyncPoll {
        calls: std::sync::atomic::AtomicUsize::new(0),
        started: started.clone(),
        release: release.clone(),
    };
    let context = ModuleContext::with_adapter(
        spec("external"),
        wire::nonce().unwrap(),
        Box::new(adapter),
        Services::unavailable("sample"),
    )
    .unwrap();
    let generation = context.generation.clone();
    let link = moli_modules::ModuleLink::Local(
        bus.link(moli_courtier::Role::Module {
            ids: vec!["sample".into()],
        })
        .unwrap(),
    );
    let stop = CancellationToken::new();
    let task = tokio::spawn(moli_modules::host::run(link, vec![context], stop.clone()));
    tokio::time::timeout(std::time::Duration::from_secs(2), started.notified())
        .await
        .unwrap();
    let resync = Frame::Resync {
        v: 1,
        module: "sample".into(),
        generation,
        id: "repair".into(),
        describe: false,
        expires_ms: moli_core::now_ms() + 2000,
    };
    hub.publisher()
        .publish("moli/v1/control/sample", &resync.encode().unwrap(), false)
        .unwrap();
    let synced = tokio::time::timeout(std::time::Duration::from_millis(400), async {
        loop {
            let packet = hub.recv().await.unwrap();
            let frame = Frame::decode(&packet.body).unwrap();
            if matches!(frame, Frame::Synced { .. }) {
                break frame;
            }
        }
    })
    .await
    .unwrap();
    let Frame::Synced { last, .. } = synced else {
        unreachable!()
    };
    assert_eq!(last, 2);
    release.notify_one();
    let occurrence = tokio::time::timeout(std::time::Duration::from_millis(400), async {
        loop {
            let packet = hub.recv().await.unwrap();
            let frame = Frame::decode(&packet.body).unwrap();
            if matches!(frame, Frame::Occur { .. }) {
                break frame;
            }
        }
    })
    .await
    .unwrap();
    assert!(matches!(occurrence,Frame::Occur{sequence,..} if sequence>last));
    stop.cancel();
    task.await.unwrap().unwrap();
    drop(hub);
    bus.stop().unwrap();
}

#[tokio::test]
async fn resync_preserves_cached_contact_and_source_without_consuming_occurrences() {
    // Use the second public fixture as a source with a value and an occurrence.
    let mut context = ModuleContext::new(spec("synthetic"), wire::nonce().unwrap()).unwrap();
    let initial = context.observations(0).await.unwrap();
    let last = initial
        .iter()
        .filter_map(|frame| match frame {
            Frame::Observe { sequence, .. } | Frame::Occur { sequence, .. } => Some(*sequence),
            _ => None,
        })
        .max()
        .unwrap();
    let proofs = initial
        .iter()
        .filter_map(|frame| match frame {
            Frame::Observe {
                point,
                contact,
                source_ms,
                ..
            } => Some((point.clone(), (*contact, *source_ms))),
            _ => None,
        })
        .collect::<BTreeMap<_, _>>();
    let frames = context
        .resynchronize("same_cache".into(), false, moli_core::now_ms() + 2000)
        .await
        .unwrap();
    for frame in &frames {
        if let Frame::Observe {
            point,
            contact,
            source_ms,
            ..
        } = frame
        {
            assert_eq!(proofs.get(point), Some(&(*contact, *source_ms)));
        }
    }
    assert_eq!(frames.len(), proofs.len() + 1);
    assert!(
        matches!(frames.last(),Some(Frame::Synced{first,last:sequence,..}) if *first==last+1 && *sequence==last+u64::try_from(proofs.len()).unwrap())
    );
}

struct ExtendedDeadline;
impl Adapter for ExtendedDeadline {
    fn take_description(&mut self) -> Vec<Device> {
        vec![Synthetic::new("sample").device("device")]
    }
    fn observe(&self, _: u64) -> BoxFuture<'_, Result<Vec<Observation>>> {
        Box::pin(async { Ok(vec![]) })
    }
    fn execute<'a>(
        &'a self,
        mut command: Command,
        _: &'a Services,
    ) -> BoxFuture<'a, Result<Issue>> {
        Box::pin(async move {
            command.deadline += std::time::Duration::from_secs(2);
            command.expires_ms += 2000;
            tokio::time::sleep(std::time::Duration::from_millis(80)).await;
            Ok(if command.begin_send() {
                Issue::Sent
            } else {
                Issue::NotSent
            })
        })
    }
}
#[tokio::test]
async fn public_diagnostic_deadline_fields_cannot_renew_the_original_send_boundary() {
    let mut context = ModuleContext::with_adapter(
        spec("external"),
        wire::nonce().unwrap(),
        Box::new(ExtendedDeadline),
        Services::unavailable("sample"),
    )
    .unwrap();
    let mut frame = command(&context, "absolute");
    if let Frame::Command { expires_ms, .. } = &mut frame {
        *expires_ms = moli_core::now_ms() + 40;
    }
    assert!(matches!(
        context.accept(frame).await.unwrap().unwrap(),
        Frame::Result {
            status: Issue::NotSent,
            ..
        }
    ));
}
