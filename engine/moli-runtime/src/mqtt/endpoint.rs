use super::{
    Arc, AtomicBool, BTreeMap, CancellationToken, Frame, Issue, LinkPublisher, Mutex, Ordering,
    Pending, Result, Route, oneshot, publish, topic,
};
use crate::{CommandError, CommandRequest, driver::Claim};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
pub(super) struct Endpoint {
    pub module: String,
    pub generation: Arc<Mutex<Option<String>>>,
    pub active: Arc<AtomicBool>,
    pub rx: mpsc::Receiver<CommandRequest>,
    pub publisher: LinkPublisher,
    pub pending: Arc<Mutex<BTreeMap<String, Pending>>>,
    pub routes: Arc<Mutex<BTreeMap<String, Route>>>,
    pub stop: CancellationToken,
}
pub(super) async fn run(endpoint: Endpoint) {
    let Endpoint {
        module,
        generation,
        active,
        mut rx,
        publisher,
        pending,
        routes,
        stop,
    } = endpoint;
    loop {
        let command = tokio::select! {biased;() = stop.cancelled()=>{rx.close();while let Ok(command)=rx.try_recv(){command.reply_result(Err(CommandError::DriverUnavailable));}break;}, command=rx.recv()=>match command{Some(command)=>command,None=>break}};
        if !active.load(Ordering::Acquire)
            || command.abandoned()
            || !Claim::settle(&command.claim, Claim::TAKEN)
        {
            command.reply_result(Err(CommandError::DriverUnavailable));
            continue;
        }
        let current = generation.lock().ok().and_then(|g| g.clone());
        let Some(current) = current else {
            command.reply_result(Err(CommandError::DriverUnavailable));
            continue;
        };
        let Ok(id) = moli_modules::wire::nonce() else {
            command.reply_result(Err(CommandError::DriverUnavailable));
            continue;
        };
        let permit = command.send_permit(command.deadline);
        let left = command.deadline.saturating_duration_since(Instant::now());
        let expires_ms =
            moli_core::now_ms().saturating_add(u64::try_from(left.as_millis()).unwrap_or(0));
        let frame = Frame::Command {
            v: 1,
            module: module.clone(),
            generation: current.clone(),
            catalogue: 1,
            id: id.clone(),
            point: command.point.clone(),
            value: command.value.clone(),
            expires_ms,
        };
        let (tx, mut result) = oneshot::channel();
        let registered = match pending.lock() {
            Ok(mut map) if map.len() < 64 => {
                map.insert(
                    id.clone(),
                    Pending {
                        module: module.clone(),
                        generation: current.clone(),
                        reply: tx,
                    },
                );
                true
            }
            _ => false,
        };
        if !registered || frame.encode().is_err() || !permit.wanted() {
            if let Ok(mut map) = pending.lock() {
                map.remove(&id);
            }
            command.reply_result(Err(CommandError::DriverUnavailable));
            continue;
        }
        let bytes = frame.encode().unwrap_or_default();
        if !permit.begin_send() || publisher.publish(&topic("cmd", &module), &bytes).is_err() {
            if let Ok(mut map) = pending.lock() {
                map.remove(&id);
            }
            command.reply_result(Err(CommandError::DriverUnavailable));
            continue;
        }
        let mut cancel_sent = false;
        let mut pulse = tokio::time::interval(Duration::from_millis(10));
        let outcome = loop {
            tokio::select! {
                outcome=&mut result=>break outcome.unwrap_or(Issue::Uncertain),
                ()=tokio::time::sleep_until(tokio::time::Instant::from_std(command.deadline))=>break Issue::Uncertain,
                _=pulse.tick()=>{
                    let changed=generation.lock().ok().and_then(|g|g.clone()).as_deref()!=Some(current.as_str());
                    if !cancel_sent&&(!permit.wanted()||stop.is_cancelled()||!active.load(Ordering::Acquire)||changed){
                        let cancel=Frame::Cancel{v:1,module:module.clone(),generation:current.clone(),id:id.clone(),expires_ms};let _=cancel.encode().and_then(|b|publisher.publish(&topic("control",&module),&b));cancel_sent=true;
                    }
                }
            }
        };
        if let Ok(mut map) = pending.lock() {
            map.remove(&id);
        }
        if let Some(correlation) = &command.metadata.correlation {
            let _ = complete_route(&routes, &publisher, correlation, outcome);
        }
        reply(command, outcome);
    }
}

fn reply(command: CommandRequest, outcome: Issue) {
    let message = match outcome {
        Issue::Simulation => moli_i18n::tr!("modules.simulation_error"),
        Issue::Refused => moli_i18n::tr!("modules.refused_error"),
        Issue::Uncertain => moli_i18n::tr!("modules.uncertain_error"),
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
    let reason = match outcome {
        Issue::Simulation => "simulation",
        Issue::Refused => "refused",
        Issue::Uncertain => "uncertain",
    };
    publish(
        publisher,
        "res",
        &route.session,
        &serde_json::json!({"v":1,"request_id":route.id,"epoch":route.epoch,"status":"non_envoye","reason":reason,"sent":false,"state_confirmed":false}),
    )?;
    Ok(true)
}
