use super::*;
use crate::{
    Adapter, BoxFuture, Command, Observation,
    fixtures::synthetic::Synthetic,
    plan::Module,
    services::Services,
    wire::{Issue, nonce},
};
use moli_core::{Device, PointId, Value};
use moli_courtier::{Credentials, Link, MqttBus, Peer, Role};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

struct Probe {
    module: String,
    sent: Arc<AtomicUsize>,
}
impl Adapter for Probe {
    fn take_description(&mut self) -> Vec<Device> {
        vec![Synthetic::new(&self.module).device("device")]
    }
    fn observe(&self, _: u64) -> BoxFuture<'_, Result<Vec<Observation>>> {
        Box::pin(async { Ok(vec![]) })
    }
    fn execute<'a>(&'a self, command: Command, _: &'a Services) -> BoxFuture<'a, Result<Issue>> {
        Box::pin(async move {
            if command.begin_send() {
                self.sent.fetch_add(1, Ordering::AcqRel);
                Ok(Issue::Sent)
            } else {
                Ok(Issue::NotSent)
            }
        })
    }
}
fn context(module: &str, sent: Arc<AtomicUsize>) -> ModuleContext {
    ModuleContext::with_adapter(
        Module {
            id: module.into(),
            kind: "probe".into(),
            enabled: true,
            source_ref: module.into(),
        },
        nonce().unwrap(),
        Box::new(Probe {
            module: module.into(),
            sent,
        }),
        Services::unavailable(module),
    )
    .unwrap()
}
struct Network {
    bus: MqttBus,
    source: ModuleLink,
    reader: Option<Link>,
    stop: CancellationToken,
    server: Option<tokio::task::JoinHandle<Result<()>>>,
}
impl Network {
    async fn new(tcp: bool) -> Self {
        let bus = MqttBus::start().unwrap();
        let stop = CancellationToken::new();
        let mut reader = bus.link(Role::Hub).unwrap();
        reader.subscribe_ready("moli/v1/in/+").await.unwrap();
        let role = Role::Module {
            ids: vec!["one".into(), "two".into()],
        };
        let mut server = None;
        let mut source = if tcp {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let credentials = Credentials {
                client_id: "host".into(),
                token: nonce().unwrap(),
            };
            let peers = vec![Peer {
                credentials: credentials.clone(),
                role: role.clone(),
                generation: "host".into(),
            }];
            server = Some(tokio::spawn(moli_courtier::serve_tcp(
                listener,
                bus.clone(),
                peers,
                stop.clone(),
            )));
            ModuleLink::remote(port, &credentials, role).await.unwrap()
        } else {
            ModuleLink::Local(bus.link(role).unwrap())
        };
        source.subscribe(&topic("cmd", "two")).await.unwrap();
        source.subscribe(&topic("control", "two")).await.unwrap();
        Self {
            bus,
            source,
            reader: Some(reader),
            stop,
            server,
        }
    }
    async fn close(mut self) {
        let _ = self.source.flush_disconnect().await;
        self.stop.cancel();
        if let Some(server) = self.server {
            server.await.unwrap().unwrap();
        }
        drop(self.reader);
        drop(self.source);
        self.bus.stop().unwrap();
    }
}

#[tokio::test]
async fn cancel_during_a_state_batch_fences_active_and_queued_orders_on_both_transports() {
    for tcp in [false, true] {
        for already_prepared in [false, true] {
            exercise(tcp, already_prepared).await;
        }
    }
}
fn order(context: &ModuleContext, id: &str) -> Frame {
    Frame::Command {
        v: 1,
        module: context.spec.id.clone(),
        generation: context.generation.clone(),
        catalogue: 1,
        id: id.into(),
        point: PointId::from("two:device/on"),
        value: Value::Bool(true),
        expires_ms: moli_core::now_ms() + 5000,
    }
}
async fn exercise(tcp: bool, already_prepared: bool) {
    let mut network = Network::new(tcp).await;
    let sent = Arc::new(AtomicUsize::new(0));
    let mut modules = vec![context("one", sent.clone()), context("two", sent.clone())];
    let command = order(&modules[1], "order");
    let Frame::Command { expires_ms, .. } = &command else {
        unreachable!()
    };
    let expires_ms = *expires_ms;
    let execution = if already_prepared {
        modules[1].prepare(command.clone()).unwrap()
    } else {
        None
    };
    let cancel = Frame::Cancel {
        v: 1,
        module: "two".into(),
        generation: modules[1].generation.clone(),
        id: "order".into(),
        expires_ms,
    };
    let mut reader = network.reader.take().unwrap();
    let buffered_command = command.clone();
    let canceller = tokio::spawn(async move {
        // Arrival of the first source packet proves that the batch is in flight.
        reader.recv().await.unwrap();
        if !already_prepared {
            reader
                .publisher()
                .publish(
                    &topic("cmd", "two"),
                    &buffered_command.encode().unwrap(),
                    false,
                )
                .unwrap();
        }
        reader
            .publisher()
            .publish(&topic("control", "two"), &cancel.encode().unwrap(), false)
            .unwrap();
        reader
    });
    let frames = (0..crate::wire::MAX_POINTS)
        .map(|_| Frame::Seen {
            v: 1,
            module: "one".into(),
            generation: modules[0].generation.clone(),
            sequence: 0,
            points: Vec::new(),
        })
        .collect();
    let mut inbox = VecDeque::new();
    emit(
        &mut network.source,
        "one",
        frames,
        &network.stop,
        &mut modules,
        &mut inbox,
    )
    .await
    .unwrap();
    network.reader = Some(canceller.await.unwrap());
    assert!(
        inbox
            .iter()
            .any(|packet| packet.topic == topic("control", "two")),
        "the cancellation must have been received inside the batch (tcp={tcp}, prepared={already_prepared})"
    );
    assert!(
        moli_core::now_ms() < expires_ms,
        "fixture deadline must remain live to prove cancellation"
    );
    // Do not dispatch the buffered packets: the fence must already be effective.
    if let Some(execution) = execution {
        execution.run().await;
    } else {
        assert!(modules[1].prepare(command).is_err());
    }
    assert_eq!(
        sent.load(Ordering::Acquire),
        0,
        "neither active nor queued work may begin a physical send"
    );
    modules[1].finish("order");
    let fresh = order(&modules[1], "fresh");
    modules[1].prepare(fresh).unwrap().unwrap().run().await;
    assert_eq!(
        sent.load(Ordering::Acquire),
        1,
        "a fresh order must remain executable"
    );
    network.close().await;
}
