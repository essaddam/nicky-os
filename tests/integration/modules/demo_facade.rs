//! P1/P2 evidence and separate completion result for the unchanged Demo drivers.
#[path = "facade/evidence.rs"]
mod evidence;
#[path = "facade/fixtures.rs"]
mod fixtures;
#[path = "facade/reader.rs"]
mod reader;
#[path = "facade/transport.rs"]
mod transport;
use anyhow::Result;
use evidence::{Evidence, IntegrityFailure};
use moli_core::{Origin, PointId};
use moli_courtier::MqttBus;
use moli_modules::{
    Mode,
    wire::{MAX_POINTS, nonce},
};
use moli_runtime::{
    CommandPermit, Driver, Hub, HubOptions,
    mqtt::{
        HubMqtt, ObserverContext, ObserverSession,
        legacy::{Facade, Spec},
        probe::{Capture, Event},
    },
    spawn_driver,
};
use std::{sync::Arc, time::Duration};
use tokio_util::sync::CancellationToken;

struct Demo {
    spec: Spec,
    driver: Arc<dyn Driver>,
}

#[test]
fn v7_facade_native_sample_integrity_in_six_topology_worker_cases() {
    let mut reports = Vec::new();
    let mut failures = Vec::new();
    for workers in [1, 2] {
        for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(workers)
                .enable_all()
                .build()
                .unwrap();
            match runtime.block_on(exercise(mode, workers)) {
                Ok(report) => {
                    if report["scenario_valid"] != true {
                        failures.push(format!("{mode:?}/{workers}: {}", report["helper_errors"]));
                    }
                    reports.push(report);
                }
                Err(error) => {
                    failures.push(format!("{mode:?}/{workers}: {error:#}"));
                    reports.push(serde_json::json!({"mode":format!("{mode:?}"),"workers":workers,"scenario_error":format!("{error:#}"),"complete_k":false}));
                }
            }
        }
    }
    let dir = std::env::temp_dir().join(format!("moli-facade-contract-{}", nonce().unwrap()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("matrix.json");
    std::fs::write(&path, serde_json::to_vec_pretty(&reports).unwrap()).unwrap();
    eprintln!("FACADE_CONTRACT_MATRIX {}", path.display());
    assert!(failures.is_empty(), "facade integrity failed: {failures:?}");
}

async fn exercise(mode: Mode, workers: usize) -> Result<serde_json::Value> {
    let (drivers, expected) = fixtures::load()?;
    let sources = drivers
        .iter()
        .map(|d| d.spec.module.source_ref.clone())
        .collect::<Vec<_>>();
    let (mut capture, receiver) = Capture::start(&sources, MAX_POINTS)?;
    let hub = Hub::new(HubOptions::default())?;
    let stop = CancellationToken::new();
    let bus = MqttBus::start()?;
    let specs = drivers.iter().map(|d| d.spec.clone()).collect::<Vec<_>>();
    let facade = Facade::prepare(&hub, &specs, stop.clone())?;
    let (input, native, broker) = transport::links(
        &bus,
        specs.iter().map(|s| s.module.id.clone()).collect(),
        mode,
    )
    .await?;
    let (gateway, actor) = HubMqtt::start(
        hub.clone(),
        input,
        specs.into_iter().map(|s| s.module).collect(),
        stop.clone(),
    )
    .await?;
    let observer = gateway.open(ObserverContext {
        origin: Origin::Ui,
        actor: "Synthetic facade contract".into(),
        permit: CommandPermit::new(|_: &PointId| true),
    })?;
    let observation_start = tokio::time::Instant::now();
    let facade = tokio::spawn(facade.run(native));
    let tasks = drivers
        .into_iter()
        .map(|d| {
            spawn_driver(
                &hub,
                d.spec.module.id.as_str().into(),
                d.driver,
                stop.clone(),
            )
        })
        .collect::<Vec<_>>();
    let (evidence, mut errors, photo) = observe(
        observer,
        receiver,
        &mut capture,
        Evidence::new(expected),
        observation_start,
    )
    .await;
    let capture_losses = capture.losses();
    if capture_losses != 0 {
        errors.push(format!("capture overflow: {capture_losses}"));
    }
    // All photos above precede Stop. Evaluate/save only after all owned work is joined.
    stop.cancel();
    for task in tasks {
        if let Err(error) = task.await {
            errors.push(format!("native driver JoinError: {error}"));
        }
    }
    match facade.await {
        Ok(Ok(())) => {}
        result => errors.push(format!("facade collection: {result:?}")),
    }
    match actor.await {
        Ok(Ok(())) => {}
        result => errors.push(format!("Hub collection: {result:?}")),
    }
    if let Err(error) = broker.collect() {
        errors.push(format!("broker collection: {error:#}"));
    }
    if let Err(error) = bus.stop() {
        errors.push(format!("router collection: {error:#}"));
    }
    case_report(evidence, &mut errors, mode, workers, capture_losses, &photo)
}

fn case_report(
    evidence: Evidence,
    errors: &mut Vec<String>,
    mode: Mode,
    workers: usize,
    capture_losses: usize,
    photo: &reader::Photo,
) -> Result<serde_json::Value> {
    let mut report = match evidence.finish() {
        Ok(report) => report,
        Err(error) => {
            errors.push(format!("integrity: {error:#}"));
            error.downcast_ref::<IntegrityFailure>().map_or_else(
                || serde_json::json!({"integrity":"failed","complete_k":false}),
                |failure| failure.report.clone(),
            )
        }
    };
    report["mode"] = serde_json::json!(format!("{mode:?}"));
    report["workers"] = serde_json::json!(workers);
    report["placement"] = serde_json::json!({"native_drivers":"core runtime, unchanged Demo implementations","broker":if mode==Mode::Merged {"router thread, local links"}else{"router thread and separate TCP broker runtime"},"observer":"test thread using public Gateway receiver; WS socket not part of this matrix","ported_hosts":"not part of this native-route matrix; assembled-process tests cover them"});
    report["capture_losses"] = serde_json::json!(capture_losses);
    report["capture_close_wait_us"] = serde_json::json!(photo.freeze_wait.as_micros());
    report["receipt_window_s"] = serde_json::json!(10);
    report["receipt_elapsed_us"] = serde_json::json!(photo.receipt_elapsed.as_micros());
    report["reader_boundary"] = photo.report();
    report["helper_errors"] = serde_json::json!(errors);
    report["completion_scope"] = serde_json::json!(
        "incomplete keys remain non-acquired for #148; integrity success does not claim full-house completion"
    );
    report["scenario_valid"] = serde_json::json!(errors.is_empty());
    report["house_nominal_start_acquired"] = serde_json::json!(false);
    report["coverage_semantics"] = serde_json::json!(
        "complete_k means each key received at least once; not latest synchronized present or zero-loss completion"
    );
    let dir = std::env::temp_dir().join(format!("moli-facade-case-{}", nonce()?));
    std::fs::create_dir(&dir)?;
    let path = dir.join("case.json");
    std::fs::write(&path, serde_json::to_vec_pretty(&report)?)?;
    eprintln!(
        "FACADE_CONTRACT_CASE {mode:?}/{workers} {} complete={}",
        path.display(),
        report["complete_k"]
    );
    Ok(report)
}

async fn observe(
    mut observer: ObserverSession,
    mut receiver: tokio::sync::mpsc::Receiver<Event>,
    capture: &mut Capture,
    mut evidence: Evidence,
    started: tokio::time::Instant,
) -> (Evidence, Vec<String>, reader::Photo) {
    let deadline = started + Duration::from_secs(10);
    let mut errors = Vec::new();
    let mut photo = reader::Photo::default();
    while evidence.initial_keys_received() < 489 {
        // A ready channel must not turn an expired absolute window into another turn.
        if !reader::in_window(deadline, tokio::time::Instant::now()) {
            break;
        }
        let result: Result<()> = tokio::select! {
            // Keep the public reader ahead of diagnostic processing. Raw traces
            // remain bounded and can be correlated after their received packets.
            biased;
            packet=observer.recv()=>{
                let received_at = tokio::time::Instant::now();
                match packet {
                    Ok(packet) if reader::in_window(deadline, received_at) => evidence.receive(&packet),
                    Ok(packet) => {
                        if let Err(error) = photo.exclude(packet, "deadline_crossed_in_recv", received_at.duration_since(started)) {
                            errors.push(format!("reader outside-coverage diagnostic: {error:#}"));
                        }
                        break;
                    }
                    Err(error) => Err(error),
                }
            },
            ()=tokio::time::sleep_until(deadline)=>break,
            event=receiver.recv()=>match event {
                Some(event)=>evidence.record(event),
                None=>Err(anyhow::anyhow!("capture closed before photo")),
            },
        };
        if let Err(error) = result {
            errors.push(format!("capture/recv: {error:#}"));
            break;
        }
    }
    // Closing diagnostics never extends coverage, even if K completed before deadline.
    photo.receipt_elapsed = started.elapsed();
    let closing = std::time::Instant::now();
    while !capture.try_freeze() {
        tokio::task::yield_now().await;
    }
    photo.freeze_wait = closing.elapsed();
    while let Some(event) = receiver.recv().await {
        if let Err(error) = evidence.record(event) {
            errors.push(format!("capture drain: {error:#}"));
            break;
        }
    }
    // Last pre-Stop reader check: one non-blocking poll, never a flow drain.
    // A ready error wins regardless of whether the absolute deadline won select!.
    match reader::ready_once(observer.recv()).await {
        Ok(reader::Availability::Pending) => photo.reader_status = "pending_alive",
        Ok(reader::Availability::Ready(packet)) => {
            photo.reader_status = "ready_packet_excluded";
            if let Err(error) = photo.exclude(packet, "pre_stop_single_poll", started.elapsed()) {
                errors.push(format!("reader outside-coverage diagnostic: {error:#}"));
            }
        }
        Err(error) => {
            photo.reader_status = "ready_error";
            errors.push(format!("reader before Stop: {error:#}"));
        }
    }
    (evidence, errors, photo)
}
