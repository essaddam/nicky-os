use super::{
    Arc, AtomicBool, BTreeMap, CancellationToken, Frame, Issue, LinkPublisher, Mutex, Ordering,
    Pending, Result, Route, oneshot, publish, topic,
};
use crate::{CommandError, CommandRequest, driver::Claim};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
pub(super) struct Endpoint {
    pub hub: crate::Hub,
    pub module: String,
    pub generation: Arc<Mutex<Option<String>>>,
    pub active: Arc<AtomicBool>,
    pub admission: Arc<std::sync::atomic::AtomicU64>,
    pub catalogue: Arc<std::sync::atomic::AtomicU32>,
    pub rx: mpsc::Receiver<CommandRequest>,
    pub publisher: LinkPublisher,
    pub pending: Arc<Mutex<BTreeMap<String, Pending>>>,
    pub routes: Arc<Mutex<BTreeMap<String, Route>>>,
    pub stop: CancellationToken,
}
pub(super) async fn run(mut endpoint: Endpoint) {
    loop {
        let command = tokio::select! {biased;
            () = endpoint.stop.cancelled() => { endpoint.rx.close(); while let Ok(command) = endpoint.rx.try_recv() { command.reply_result(Err(CommandError::DriverUnavailable)); } break; },
            command = endpoint.rx.recv() => match command { Some(command) => command, None => break }
        };
        if !endpoint.active.load(Ordering::Acquire)
            || command.abandoned()
            || !Claim::settle(&command.claim, Claim::TAKEN)
        {
            command.reply_result(Err(CommandError::DriverUnavailable));
            continue;
        }
        process(&endpoint, command).await;
    }
}
async fn process(endpoint: &Endpoint, command: CommandRequest) {
    let current = endpoint.generation.lock().ok().and_then(|g| g.clone());
    let Some(current) = current else {
        command.reply_result(Err(CommandError::DriverUnavailable));
        return;
    };
    let Ok(id) = moli_modules::wire::nonce() else {
        command.reply_result(Err(CommandError::DriverUnavailable));
        return;
    };
    let permit = command.send_permit(command.deadline);
    let left = command.deadline.saturating_duration_since(Instant::now());
    let expires_ms =
        moli_core::now_ms().saturating_add(u64::try_from(left.as_millis()).unwrap_or(0));
    let frame = Frame::Command {
        v: 1,
        module: endpoint.module.clone(),
        generation: current.clone(),
        catalogue: endpoint.catalogue.load(Ordering::Acquire),
        id: id.clone(),
        point: command.point.clone(),
        value: command.value.clone(),
        expires_ms,
    };
    let (tx, mut result) = oneshot::channel();
    let registered = match endpoint.pending.lock() {
        Ok(mut map) if map.len() < 64 => {
            map.insert(
                id.clone(),
                Pending {
                    module: endpoint.module.clone(),
                    generation: current.clone(),
                    reply: tx,
                    point: command.point.clone(),
                    value: command.value.clone(),
                    metadata: command.metadata.clone(),
                    deadline: command.deadline,
                    started: Instant::now(),
                },
            );
            true
        }
        _ => false,
    };
    let encoded = frame.encode();
    if !registered
        || encoded.is_err()
        || !endpoint.hub.module_send_register(
            &id,
            &endpoint.module,
            command.send_permit(command.deadline),
            endpoint.stop.clone(),
        )
        || !permit.begin_send()
    {
        if let Ok(mut map) = endpoint.pending.lock() {
            map.remove(&id);
        }
        endpoint.hub.module_send_forget(&id);
        command.reply_result(Err(CommandError::DriverUnavailable));
        return;
    }
    // Mark before handoff so the Hub timeout cannot produce false non-sent.
    if let Some(correlation) = &command.metadata.correlation
        && let Ok(mut routes) = endpoint.routes.lock()
        && let Some(route) = routes.get_mut(correlation)
    {
        route.emitted = true;
    }
    let outcome = if endpoint
        .publisher
        .publish(
            &topic("cmd", &endpoint.module),
            &encoded.unwrap_or_default(),
        )
        .is_err()
    {
        if let Ok(mut map) = endpoint.pending.lock() {
            map.remove(&id);
        }
        endpoint.hub.module_send_forget(&id);
        Issue::NotSent
    } else {
        wait_result(endpoint, &command, &current, &id, expires_ms, &mut result).await
    };
    if let Some(correlation) = &command.metadata.correlation {
        let _ = complete_route(&endpoint.routes, &endpoint.publisher, correlation, outcome);
    }
    reply(command, outcome);
}
async fn wait_result(
    endpoint: &Endpoint,
    command: &CommandRequest,
    current: &str,
    id: &str,
    expires_ms: u64,
    result: &mut oneshot::Receiver<Issue>,
) -> Issue {
    let permit = command.send_permit(command.deadline);
    let admitted = endpoint.admission.load(Ordering::Acquire);
    let mut cancel_sent = false;
    let mut pulse = tokio::time::interval(Duration::from_millis(10));
    loop {
        tokio::select! {biased;
            outcome = &mut *result => return if Instant::now()>=command.deadline {Issue::Uncertain}else{outcome.unwrap_or(Issue::Uncertain)},
            () = tokio::time::sleep_until(tokio::time::Instant::from_std(command.deadline)) => return Issue::Uncertain,
            _ = pulse.tick() => {
                let changed = endpoint.generation.lock().ok().and_then(|g|g.clone()).as_deref() != Some(current);
                if !cancel_sent && (!permit.wanted() || endpoint.admission.load(Ordering::Acquire) != admitted || endpoint.stop.is_cancelled() || !endpoint.active.load(Ordering::Acquire) || changed) {
                    let cancel = Frame::Cancel { v:1, module:endpoint.module.clone(), generation:current.to_owned(), id:id.to_owned(), expires_ms };
                    let _ = cancel.encode().and_then(|b| endpoint.publisher.publish(&topic("control", &endpoint.module), &b)); cancel_sent = true;
                }
            }
        }
    }
}

fn reply(command: CommandRequest, outcome: Issue) {
    if matches!(
        outcome,
        Issue::Confirmed | Issue::Executed | Issue::Accepted | Issue::Sent
    ) {
        command.reply_result(Ok(()));
        return;
    }
    let message = match outcome {
        Issue::Simulation => moli_i18n::tr!("modules.simulation_error"),
        Issue::Refused => moli_i18n::tr!("modules.refused_error"),
        Issue::NotSent => moli_i18n::tr!("modules.not_sent_error"),
        Issue::Failed => moli_i18n::tr!("modules.failed_error"),
        Issue::Held => moli_i18n::tr!("modules.held_error"),
        _ => moli_i18n::tr!("modules.uncertain_error"),
    };
    command.reply_result(Err(CommandError::Driver(message)));
}

/// Completes exactly the server-reserved route; reused by the epoch-race oracle.
pub(super) fn complete_route(
    routes: &Mutex<BTreeMap<String, Route>>,
    publisher: &LinkPublisher,
    correlation: &str,
    outcome: Issue,
) -> Result<bool> {
    let route = routes
        .lock()
        .map_err(|_| anyhow::anyhow!("route registry poisoned"))?
        .remove(correlation);
    let Some(route) = route else { return Ok(false) };
    let reason = if outcome == Issue::Simulation {
        "simulation"
    } else {
        outcome.status()
    };
    publish(
        publisher,
        "res",
        &route.session,
        &serde_json::json!({"v":1,"request_id":route.id,"epoch":route.epoch,"status":outcome.status(),"reason":reason,"sent":outcome.sent(),"state_confirmed":outcome == Issue::Confirmed}),
    )?;
    Ok(true)
}
