//! Exercise the committed JS observer against actual broker packets, unchanged.
use super::*;
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn observer(actor: &Actor) -> crate::mqtt::ObserverSession {
    actor
        .gateway
        .open(crate::mqtt::ObserverContext {
            origin: Origin::Ui,
            actor: "synthetic".into(),
            permit: crate::CommandPermit::new(|_| true),
        })
        .unwrap()
}
fn packet_json(packet: moli_courtier::Message) -> serde_json::Value {
    serde_json::json!({"topic":packet.topic,"payload":String::from_utf8(packet.body).unwrap()})
}
async fn collect(
    session: &mut crate::mqtt::ObserverSession,
    count: usize,
) -> Vec<serde_json::Value> {
    tokio::time::timeout(Duration::from_secs(2), async {
        let mut trace = Vec::new();
        for _ in 0..count {
            let packet = session.recv().await.unwrap();
            if session.deliver(&packet).unwrap() {
                trace.push(packet_json(packet));
            }
        }
        trace
    })
    .await
    .unwrap()
}
fn current_client(
    trace: &[serde_json::Value],
    id: &str,
    epoch: &str,
    expected: &serde_json::Value,
    reply: bool,
    should_close: bool,
) {
    let script = r"
import fs from 'node:fs';
import assert from 'node:assert/strict';
import {pathToFileURL} from 'node:url';
const {createObserver}=await import(pathToFileURL(process.argv[1]).href);
const data=JSON.parse(fs.readFileSync(0,'utf8'));
let state,ended=false;
const client={on(){},subscribe(topics,options,done){done();},publish(){},end(){ended=true;}};
const seenEvents=[];
const observer=createObserver({connect:()=>client,onChange:next=>{state=next;},onEvent:event=>seenEvents.push(event)});
await observer.start({enabled:true,modules:['one']},'ws://fixture.invalid');
observer.accept('moli/v1/session',Buffer.from(JSON.stringify({v:1,session:data.id,epoch:data.epoch,req:`moli/v1/req/${data.id}`})));
for (const [index,packet] of data.trace.entries()) {
 observer.accept(packet.topic,Buffer.from(packet.payload));
 if(!data.should_close)assert.equal(ended,false,`committed client closed at packet ${index}: ${packet.topic}`);
}
if(data.should_close){assert.equal(ended,true,'early occurrence remains an observable rupture');process.exit(0);}
assert.ok(state.modules[0].description,'description must be complete');
assert.equal(seenEvents.length,0,'bootstrap occurrences must not be replayed');
assert.deepEqual(Object.fromEntries(state.values.map(value=>[value.point,value.value])),data.expected);
if(data.reply)assert.ok(state.results.some(result=>result.request_id==='interleaved'&&result.status==='snapshot'));
observer.close();
";
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../clients/web/src/lib/mqtt-observer.js");
    let mut child = Command::new("node")
        .args(["--input-type=module", "-e", script])
        .arg(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(serde_json::to_vec(&serde_json::json!({"trace":trace,"id":id,"epoch":epoch,"expected":expected,"reply":reply,"should_close":should_close})).unwrap().as_slice()).unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

async fn seed(kind: &str) -> (Fixture, ModuleContext, serde_json::Value, usize) {
    let mut f = Fixture::with_kind(kind).await;
    let mut module = ModuleContext::new(f.spec.clone(), nonce().unwrap()).unwrap();
    let description = serde_json::to_vec(&module.description().unwrap()).unwrap();
    let chunks = if description.len() <= moli_modules::wire::CHUNK {
        let midpoint = description.len() / 2;
        vec![
            description[..midpoint].to_vec(),
            description[midpoint..].to_vec(),
        ]
    } else {
        description
            .chunks(moli_modules::wire::CHUNK)
            .map(<[u8]>::to_vec)
            .collect()
    };
    let metadata = chunks.len();
    for (index, bytes) in chunks.into_iter().enumerate() {
        f.apply(Frame::Describe {
            v: 1,
            module: "one".into(),
            generation: module.generation.clone(),
            catalogue: 1,
            index: u16::try_from(index).unwrap(),
            total: u16::try_from(metadata).unwrap(),
            bytes,
        });
    }
    let frames = module.observations(0).await.unwrap();
    let expected = serde_json::Value::Object(
        frames
            .iter()
            .filter_map(|frame| {
                if let Frame::Observe { point, value, .. } = frame {
                    Some((point.to_string(), serde_json::to_value(value).unwrap()))
                } else {
                    None
                }
            })
            .collect(),
    );
    for frame in frames {
        f.actor.packet(moli_courtier::Message {
            topic: topic("in", "one"),
            body: frame.encode().unwrap(),
        });
    }
    (f, module, expected, metadata)
}
async fn start_prefix(
    f: &mut Fixture,
    module: &mut ModuleContext,
    wire: &mut Link,
    existing: &mut crate::mqtt::ObserverSession,
    expected: &mut serde_json::Value,
) -> (
    Vec<serde_json::Value>,
    crate::mqtt::ObserverSession,
    Vec<serde_json::Value>,
) {
    f.actor.step_metadata().unwrap();
    let prefix = tokio::time::timeout(Duration::from_secs(2), wire.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(
        Frame::decode(&prefix.body).unwrap(),
        Frame::Describe { index: 0, .. }
    ));
    f.actor.gateway.forward(prefix);
    let mut existing_trace = collect(existing, 1).await;
    let mut late = observer(&f.actor);
    let prefix_frames = module.observations(1).await.unwrap();
    if module.spec.kind == "synthetic" {
        assert!(
            prefix_frames
                .iter()
                .any(|frame| matches!(frame, Frame::Occur { .. }))
        );
    }
    for frame in &prefix_frames {
        if let Frame::Observe { point, value, .. } = frame {
            expected[point.as_str()] = serde_json::to_value(value).unwrap();
        }
    }
    for frame in prefix_frames {
        f.actor.packet(moli_courtier::Message {
            topic: topic("in", "one"),
            body: frame.encode().unwrap(),
        });
    }
    f.actor.system("beat").unwrap();
    let witness = tokio::time::timeout(Duration::from_secs(2), wire.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        witness.topic,
        topic("sys", "$hub"),
        "no val/evt overtakes the incomplete prefix"
    );
    f.actor.gateway.forward(witness);
    existing_trace.extend(collect(existing, 1).await);
    let late_trace = collect(&mut late, 1).await;
    (existing_trace, late, late_trace)
}

#[tokio::test]
async fn a_snapshot_interleaved_with_a_partial_description_keeps_existing_and_late_clients_open() {
    for (kind, requester) in [
        ("synthetic", "existing"),
        ("synthetic", "late"),
        ("ariston", "existing"),
        ("ariston", "late"),
    ] {
        let (mut f, mut module, mut expected, metadata) = seed(kind).await;
        let mut wire = f.bus.link(Role::Hub).unwrap();
        for family in ["meta", "val", "evt", "res"] {
            wire.subscribe_ready(&format!("moli/v1/{family}/+"))
                .await
                .unwrap();
        }
        wire.subscribe_ready(&topic("sys", "$hub")).await.unwrap();
        let mut existing = observer(&f.actor);
        let (mut existing_trace, mut late, mut late_trace) =
            start_prefix(&mut f, &mut module, &mut wire, &mut existing, &mut expected).await;
        let values = expected.as_object().unwrap().len();
        let requested = if requester == "existing" {
            &existing
        } else {
            &late
        };
        let request = Frame::Snapshot {
            v: 1,
            epoch: requested.epoch.clone(),
            id: "interleaved".into(),
        };
        f.actor.packet(moli_courtier::Message {
            topic: topic("req", &requested.id),
            body: request.encode().unwrap(),
        });
        for _ in 0..=metadata + values {
            let packet = tokio::time::timeout(Duration::from_secs(2), wire.recv())
                .await
                .unwrap()
                .unwrap();
            f.actor.gateway.forward(packet);
        }
        existing_trace.extend(
            collect(
                &mut existing,
                metadata + values + usize::from(requester == "existing"),
            )
            .await,
        );
        late_trace.extend(
            collect(
                &mut late,
                metadata + values + usize::from(requester == "late"),
            )
            .await,
        );
        trace_positions(kind, requester, &existing_trace, &late_trace);
        assert!(f.actor.owners["one"].metadata_ready.load(Ordering::Acquire));
        f.actor.step_metadata().unwrap();
        assert!(f.actor.next_metadata().is_none());
        let existing_id = existing.id.clone();
        let existing_epoch = existing.epoch.clone();
        let late_id = late.id.clone();
        let late_epoch = late.epoch.clone();
        let source_ok = f.actor.owners["one"].active.load(Ordering::Acquire)
            && f.actor.owners["one"].resync_attempts == 0;
        drop(existing);
        drop(late);
        drop(wire);
        drop(f.actor);
        drop(f.system);
        drop(f.receiver);
        f.bus.stop().unwrap();
        assert!(source_ok);
        current_client(
            &existing_trace,
            &existing_id,
            &existing_epoch,
            &expected,
            requester == "existing",
            false,
        );
        current_client(
            &late_trace,
            &late_id,
            &late_epoch,
            &expected,
            requester == "late",
            false,
        );
    }
}

#[tokio::test]
async fn values_and_occurrences_during_metadata_prefix_keep_state_and_ranks_without_export() {
    let mut f = Fixture::new().await;
    let mut module = ModuleContext::new(f.spec.clone(), nonce().unwrap()).unwrap();
    for frame in module.declarations().unwrap() {
        f.apply(frame);
    }
    let mut wire = f.bus.link(Role::Hub).unwrap();
    wire.subscribe_ready(&topic("sys", "$hub")).await.unwrap();
    for family in ["val", "evt"] {
        wire.subscribe_ready(&format!("moli/v1/{family}/+"))
            .await
            .unwrap();
    }
    let frames = module.observations(0).await.unwrap();
    assert!(
        frames
            .iter()
            .any(|frame| matches!(frame, Frame::Occur { .. }))
    );
    let count = frames.len();
    let mut expected = Vec::new();
    for frame in frames {
        if let Frame::Observe { point, value, .. } = &frame {
            expected.push((point.clone(), value.clone()));
        }
        f.actor.packet(moli_courtier::Message {
            topic: topic("in", "one"),
            body: frame.encode().unwrap(),
        });
    }
    let rank = f.actor.owners["one"].last_rank.load(Ordering::Acquire);
    assert!(rank >= u64::try_from(count).unwrap());
    for (point, value) in expected {
        assert_eq!(f.actor.hub.module_present(&point).unwrap().0, value);
    }
    assert_eq!(f.actor.owners["one"].resync_attempts, 0);
    f.actor.system("beat").unwrap();
    let first = tokio::time::timeout(Duration::from_secs(2), wire.recv())
        .await
        .unwrap()
        .unwrap();
    let witness_topic = first.topic;
    drop(wire);
    drop(f.actor);
    drop(f.system);
    drop(f.receiver);
    f.bus.stop().unwrap();
    assert_eq!(
        witness_topic,
        topic("sys", "$hub"),
        "no val/evt before the whole schema was admitted"
    );
}

fn trace_positions(
    kind: &str,
    requester: &str,
    existing: &[serde_json::Value],
    late: &[serde_json::Value],
) {
    let positions = |trace: &[serde_json::Value]| {
        trace.iter().map(|packet| {
        let body:serde_json::Value=serde_json::from_str(packet["payload"].as_str().unwrap()).unwrap();
        serde_json::json!({"topic":packet["topic"],"index":body["index"],"rank":body["rank"],"status":body["status"]})
    }).collect::<Vec<_>>()
    };
    eprintln!(
        "P2_TRACE {}",
        serde_json::json!({"kind":kind,"requester":requester,"existing":positions(existing),"late":positions(late)})
    );
}

#[tokio::test]
async fn a_live_occurrence_before_a_late_sessions_schema_remains_an_observable_rupture() {
    let (mut f, mut module, _, _) = seed("synthetic").await;
    while f.actor.next_metadata().is_some() {
        f.actor.step_metadata().unwrap();
    }
    let mut wire = f.bus.link(Role::Hub).unwrap();
    wire.subscribe_ready("moli/v1/evt/+").await.unwrap();
    let mut late = observer(&f.actor);
    for frame in module.observations(1).await.unwrap() {
        f.actor.packet(moli_courtier::Message {
            topic: topic("in", "one"),
            body: frame.encode().unwrap(),
        });
    }
    let packet = tokio::time::timeout(Duration::from_secs(2), wire.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(packet.topic, topic("evt", "one"));
    f.actor.gateway.forward(packet);
    let trace = collect(&mut late, 1).await;
    assert_eq!(
        trace.len(),
        1,
        "delivery helper must not swallow a live occurrence"
    );
    let id = late.id.clone();
    let epoch = late.epoch.clone();
    drop(late);
    drop(wire);
    drop(f.actor);
    drop(f.system);
    drop(f.receiver);
    f.bus.stop().unwrap();
    current_client(&trace, &id, &epoch, &serde_json::json!({}), false, true);
}
