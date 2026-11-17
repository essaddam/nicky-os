//! Public-API storage qualification. No allocator instrumentation is linked here.
use moli_courtier::{Credentials, MqttBus, Peer, Role};
use moli_modules::{ModuleContext, ModuleLink, plan::Module, wire};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

async fn transfer(sender: &mut ModuleLink, receiver: &mut ModuleLink, topic: &str, body: &[u8]) {
    sender.publish(topic, body).unwrap();
    let packet = tokio::time::timeout(Duration::from_secs(2), async {
        tokio::select! {
            packet = receiver.recv() => packet.unwrap(),
            packet = sender.recv() => panic!("unexpected reverse traffic: {packet:?}"),
        }
    })
    .await
    .unwrap();
    assert_eq!(packet.topic, topic);
    assert_eq!(packet.body, body);
}

#[derive(Debug)]
struct StorageNetwork {
    bus: MqttBus,
    source: ModuleLink,
    hub: ModuleLink,
    stop: CancellationToken,
    server: Option<tokio::task::JoinHandle<anyhow::Result<()>>>,
}
async fn open_links(tcp: bool, ids: &[String]) -> StorageNetwork {
    let bus = MqttBus::start().unwrap();
    let source_role = Role::Module { ids: ids.to_vec() };
    let stop = CancellationToken::new();
    let mut server = None;
    let (source, hub) = if tcp {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let source_credentials = Credentials {
            client_id: "storage_source".into(),
            token: wire::nonce().unwrap(),
        };
        let hub_credentials = Credentials {
            client_id: "storage_hub".into(),
            token: wire::nonce().unwrap(),
        };
        let peers = vec![
            Peer {
                credentials: source_credentials.clone(),
                role: source_role.clone(),
                generation: "storage".into(),
            },
            Peer {
                credentials: hub_credentials.clone(),
                role: Role::Hub,
                generation: "storage".into(),
            },
        ];
        server = Some(tokio::spawn(moli_courtier::serve_tcp(
            listener,
            bus.clone(),
            peers,
            stop.clone(),
        )));
        (
            ModuleLink::remote(port, &source_credentials, source_role)
                .await
                .unwrap(),
            ModuleLink::remote(port, &hub_credentials, Role::Hub)
                .await
                .unwrap(),
        )
    } else {
        (
            ModuleLink::Local(bus.link(source_role).unwrap()),
            ModuleLink::Local(bus.link(Role::Hub).unwrap()),
        )
    };
    StorageNetwork {
        bus,
        source,
        hub,
        stop,
        server,
    }
}

async fn exercise_links(tcp: bool) {
    let ids = vec!["synthetic".to_owned(), "ariston".to_owned()];
    let StorageNetwork {
        bus,
        mut source,
        mut hub,
        stop,
        server,
    } = open_links(tcp, &ids).await;
    hub.subscribe("moli/v1/in/+").await.unwrap();
    let observer_role = Role::Observer {
        session: "$observer_storage".into(),
        modules: ids.clone(),
    };
    let mut observer = ModuleLink::Local(bus.link(observer_role.clone()).unwrap());
    for id in &ids {
        observer.subscribe(&wire::topic("meta", id)).await.unwrap();
        observer.subscribe(&wire::topic("val", id)).await.unwrap();
    }
    for id in &ids {
        let mut context = ModuleContext::new(
            Module {
                id: id.clone(),
                kind: id.clone(),
                enabled: true,
                source_ref: "fixture".into(),
            },
            "storage".into(),
        )
        .unwrap();
        let mut bytes_sent = 0;
        for frame in context.declarations().unwrap() {
            let body = frame.encode().unwrap();
            bytes_sent += body.len();
            transfer(&mut source, &mut hub, &wire::topic("in", id), &body).await;
            transfer(&mut hub, &mut observer, &wire::topic("meta", id), &body).await;
        }
        for step in 0..1024 {
            let mut frames = context.observations(step).await.unwrap();
            frames.push(context.seen());
            for frame in frames {
                let body = frame.encode().unwrap();
                bytes_sent += body.len();
                transfer(&mut source, &mut hub, &wire::topic("in", id), &body).await;
                transfer(&mut hub, &mut observer, &wire::topic("val", id), &body).await;
            }
        }
        assert!(
            bytes_sent > 4 * 16_384,
            "must cross several segment rotations"
        );
        println!("LINKS_176 tcp={tcp} fixture={id} bytes={bytes_sent}");
    }
    // A late subscriber starts at the current non-retained tail, not at old records.
    let mut late = ModuleLink::Local(bus.link(observer_role).unwrap());
    late.subscribe("moli/v1/val/synthetic").await.unwrap();
    let marker = b"late-marker";
    transfer(&mut hub, &mut observer, "moli/v1/val/synthetic", marker).await;
    let packet = tokio::time::timeout(Duration::from_secs(2), late.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(packet.body, marker);
    source.flush_disconnect().await.unwrap();
    hub.flush_disconnect().await.unwrap();
    drop((source, hub, observer, late));
    stop.cancel();
    if let Some(server) = server {
        server.await.unwrap().unwrap();
    }
    assert!(bus.healthy());
    bus.stop().unwrap();
}
#[tokio::test]
async fn local_and_tcp_storage_preserve_non_native_frames_rotations_and_late_tail() {
    exercise_links(false).await;
    exercise_links(true).await;
}

fn cpu_ticks() -> u64 {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
    let fields: Vec<_> = stat
        .rsplit_once(')')
        .unwrap()
        .1
        .split_whitespace()
        .collect();
    fields[11].parse::<u64>().unwrap() + fields[12].parse::<u64>().unwrap()
}
async fn receive_identified_batch(
    reader: &mut moli_courtier::Link,
    expected: &mut [u8],
    batch: u64,
    width: u64,
) -> anyhow::Result<()> {
    for slot in 0..width {
        let id = batch * width + slot;
        expected[..8].copy_from_slice(&id.to_be_bytes());
        let received = tokio::time::timeout(Duration::from_secs(2), reader.recv()).await??;
        anyhow::ensure!(
            received.body == expected,
            "batch identity/content mismatch at {id}"
        );
    }
    Ok(())
}
#[tokio::test]
async fn batch_receiver_rejects_a_duplicate_compensating_for_a_missing_publication() {
    let bus = MqttBus::start().unwrap();
    let source = bus.link(Role::Hub).unwrap();
    let mut reader = bus
        .link(Role::Observer {
            session: "$observer_identity".into(),
            modules: vec!["fixture".into()],
        })
        .unwrap();
    reader.subscribe_ready("moli/v1/val/fixture").await.unwrap();
    let mut body = [0_u8; 32];
    // Sixteen admitted packets: slot eight duplicates seven, so eight is absent.
    for slot in 0_u64..16 {
        let id = if slot == 8 { 7 } else { slot };
        body[..8].copy_from_slice(&id.to_be_bytes());
        source
            .publisher()
            .publish("moli/v1/val/fixture", &body, false)
            .unwrap();
    }
    let error = receive_identified_batch(&mut reader, &mut body, 0, 16)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "batch identity/content mismatch at 8");
    drop((source, reader));
    bus.stop().unwrap();
}

fn percentile(samples: &[u128], numerator: usize) -> u128 {
    samples[(samples.len() * numerator / 100).min(samples.len() - 1)]
}
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
#[ignore = "explicit isolated before/after performance campaign"]
async fn uninstrumented_storage_latency_cpu_campaign() {
    for (scenario, payload_size, fanout, burst) in [
        ("first", 32, 1, 1),
        ("burst", 32, 1, 16),
        ("rotation", 2048, 1, 1),
        ("fanout", 256, 16, 1),
    ] {
        let mut samples = Vec::new();
        let cpu_start = cpu_ticks();
        let wall = Instant::now();
        let mut messages = 0_u64;
        let rounds = if scenario == "first" { 512 } else { 64 };
        for _round in 0..rounds {
            let bus = MqttBus::start().unwrap();
            let publisher = bus.link(Role::Hub).unwrap();
            let mut readers = Vec::new();
            for index in 0..fanout {
                let mut reader = bus
                    .link(Role::Observer {
                        session: format!("$observer_perf{index}"),
                        modules: vec!["fixture".into()],
                    })
                    .unwrap();
                reader.subscribe_ready("moli/v1/val/fixture").await.unwrap();
                readers.push(reader);
            }
            let mut body = vec![0_u8; payload_size];
            let batches = if scenario == "first" { 1 } else { 256 };
            for sequence in 0_u64..batches {
                let start = Instant::now();
                for slot in 0..burst {
                    let id = sequence * burst + slot;
                    body[..8].copy_from_slice(&id.to_be_bytes());
                    publisher
                        .publisher()
                        .publish("moli/v1/val/fixture", &body, false)
                        .unwrap();
                }
                for reader in &mut readers {
                    receive_identified_batch(reader, &mut body, sequence, burst)
                        .await
                        .unwrap();
                    messages += burst;
                }
                samples.push(start.elapsed().as_nanos());
            }
            drop((publisher, readers));
            bus.stop().unwrap();
        }
        let cpu = cpu_ticks() - cpu_start;
        let elapsed = wall.elapsed().as_nanos();
        samples.sort_unstable();
        println!(
            "PERF_176 {{\"scenario\":\"{scenario}\",\"messages\":{messages},\"samples\":{},\"wall_ns\":{elapsed},\"cpu_ticks\":{cpu},\"p50_ns\":{},\"p95_ns\":{},\"p99_ns\":{},\"max_ns\":{}}}",
            samples.len(),
            percentile(&samples, 50),
            percentile(&samples, 95),
            percentile(&samples, 99),
            samples.last().unwrap()
        );
    }
}

fn pressure_writers(
    source: &moli_courtier::Link,
) -> Vec<std::thread::JoinHandle<(Vec<u64>, usize)>> {
    use moli_courtier::Publication;
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(4));
    let mut writers = Vec::new();
    for writer in 0_u64..4 {
        let publisher = source.publisher();
        let barrier = barrier.clone();
        writers.push(std::thread::spawn(move || {
            barrier.wait();
            let mut admitted = Vec::new();
            let mut refused = 0;
            let mut body = [0_u8; 256];
            for sequence in 0_u64..4096 {
                let id = writer * 4096 + sequence;
                body[..8].copy_from_slice(&id.to_be_bytes());
                match publisher.admit("moli/v1/val/fixture", &body, false) {
                    Publication::Admitted => admitted.push(id),
                    Publication::Refused => refused += 1,
                    Publication::Closed => panic!("pressure must not close the source"),
                }
            }
            (admitted, refused)
        }));
    }
    writers
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
#[ignore = "explicit isolated before/after pressure campaign"]
async fn uninstrumented_contended_admission_records_refusals_and_delivery_gaps() {
    use moli_courtier::Publication;
    for round in 0..8 {
        let bus = MqttBus::start().unwrap();
        let source = bus.link(Role::Hub).unwrap();
        let mut reader = bus
            .link(Role::Observer {
                session: "$observer_pressure".into(),
                modules: vec!["fixture".into()],
            })
            .unwrap();
        reader.subscribe_ready("moli/v1/val/fixture").await.unwrap();
        let cpu = cpu_ticks();
        let wall = Instant::now();
        let writers = pressure_writers(&source);
        let publisher = source.publisher();
        let completion = tokio::task::spawn_blocking(move || {
            let mut admitted = std::collections::BTreeSet::new();
            let mut refused = 0;
            for writer in writers {
                let (ids, count) = writer.join().unwrap();
                admitted.extend(ids);
                refused += count;
            }
            let due = Instant::now() + Duration::from_secs(2);
            loop {
                match publisher.admit("moli/v1/val/fixture", &u64::MAX.to_be_bytes(), false) {
                    Publication::Admitted => break,
                    Publication::Refused => {
                        assert!(Instant::now() < due);
                        std::thread::yield_now();
                    }
                    Publication::Closed => panic!("source closed before final marker"),
                }
            }
            (admitted, refused)
        });
        let mut received = std::collections::BTreeSet::new();
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let packet = reader.recv().await.unwrap();
                let id = u64::from_be_bytes(packet.body[..8].try_into().unwrap());
                if id == u64::MAX {
                    break;
                }
                assert!(received.insert(id), "no duplicate delivery");
            }
        })
        .await
        .unwrap();
        let (admitted, refused) = completion.await.unwrap();
        assert!(received.is_subset(&admitted));
        assert_eq!(admitted.len() + refused, 4 * 4096);
        let missing = admitted.difference(&received).count();
        println!(
            "PRESSURE_176 {{\"round\":{round},\"admitted\":{},\"refused\":{refused},\"received\":{},\"missing_admitted\":{missing},\"cpu_ticks\":{},\"wall_ns\":{}}}",
            admitted.len(),
            received.len(),
            cpu_ticks() - cpu,
            wall.elapsed().as_nanos()
        );
        drop((source, reader));
        assert!(bus.healthy());
        bus.stop().unwrap();
    }
}
