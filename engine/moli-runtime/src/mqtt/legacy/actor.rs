use super::{CommandError, Facade, Frame, Issue, ModuleLink, Ordering, Result, Staged, ensure};
use moli_modules::wire::topic;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
use tokio::task::JoinSet;

pub(super) async fn run(mut facade: Facade, mut link: ModuleLink) -> Result<()> {
    for id in facade.sources.keys() {
        link.subscribe(&topic("cmd", id)).await?;
        link.subscribe(&topic("control", id)).await?;
    }
    let mut work = JoinSet::new();
    let mut deferred = VecDeque::new();
    // R12, H17: the deferred repairs' strings and backing, a common charge.
    let mut deferred_charge = facade
        .base
        .sibling(0)
        .map_err(|refusal| super::refused("R12", &refusal))?;
    let mut tick = tokio::time::interval(Duration::from_millis(1));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut heartbeat = tokio::time::interval(Duration::from_secs(10));
    heartbeat.tick().await;
    let mut blocked = None;
    let schedule = facade.sources.keys().cloned().collect::<Vec<_>>();
    let mut cursor = 0;
    let result = async {
        loop {
            service_deferred(&mut facade, &mut deferred)?;
            let _ = deferred_charge.set(repairs_cost(&deferred, deferred.capacity()));
            for (id,source) in &mut facade.sources {
                if source.outgoing.is_empty() && !deferred.iter().any(|(module,_,_,_)|module==id) {source.flush()?;}
            }

            tokio::select! { biased;
                () = facade.stop.cancelled() => break,
                done = work.join_next(), if !work.is_empty() => {
                    let frame = done.ok_or_else(|| anyhow::anyhow!("missing native result"))??;
                    let Frame::Result {module,..} = &frame else { unreachable!() };
                    facade.sources.get(module).ok_or_else(|| anyhow::anyhow!("foreign result"))?.complete(frame);
                }
                packet = link.recv() => {
                    let packet = packet?;
                    let frame = Frame::decode(&packet.body)?;
                    let id = packet.topic.rsplit('/').next().unwrap_or_default();
                    let source = facade.sources.get_mut(id).ok_or_else(|| anyhow::anyhow!("foreign facade packet"))?;
                    match frame {
                        Frame::Command {module,generation,catalogue,id:command_id,point,value,..}
                            if module==id && packet.topic==topic("cmd",id) => {
                            let staged = source.ingress.staged.lock().map_err(|_| anyhow::anyhow!("staging poisoned"))?.remove(&command_id);
                            if let Some(staged) = staged {
                                let mapped = source.ingress.point(&staged.command.device.id,&staged.command.key);
                                ensure!(mapped.as_ref()==Some(&point) && staged.command.value==value, "native command envelope mismatch");
                                let Staged {command,answer,exact,issue} = staged;
                                let kind=source.spec.module.kind.clone();
                                if generation!=source.generation || catalogue!=source.catalogue || command.abandoned() { command.reply_issue(Issue::NotSent); }
                                else if let Err(command) = source.ingress.native.try_send(command) { command.reply_result(Err(CommandError::Busy)); }
                                work.spawn(async move {
                                    let result = answer.await.unwrap_or(Err(CommandError::DriverUnavailable));
                                    let status = issue.get().unwrap_or_else(|| if result.is_ok() && kind=="demo" {Issue::Simulation} else if result.is_ok() && matches!(kind.as_str(),"helpers"|"lights") {Issue::Accepted} else {legacy_issue(&result)});
                                    let _ = exact.send(result);
                                    Frame::Result { v:1,module,generation,id:command_id,status }
                                });
                            }
                        }
                        Frame::Resync {module,generation,id:request,describe,expires_ms,..}
                            if module==id && generation==source.generation && packet.topic==topic("control",id) => {
                            if describe {source.outgoing.retain(|frame|!matches!(frame,Frame::Describe{..}));}
                            defer(&mut deferred, &mut deferred_charge, (module,request,describe,expires_ms));
                        }
                        // The original Hub permit remains live in every native
                        // request, including detached transports. Cancel is a
                        // notification, never a second command capability.
                        Frame::Cancel {..} | Frame::Resync {..} => {}
                        _ => anyhow::bail!("invalid facade command/control frame"),
                    }
                }
                () = facade.wake.notified() => {},
                _ = heartbeat.tick() => { for source in facade.sources.values_mut() {let _omitted_if_refused=source.beat();} },
                _ = tick.tick(), if facade.sources.values().any(|s|!s.outgoing.is_empty()) => {
                    let mut congested = false;
                    for offset in 0..schedule.len() {
                        let slot=(cursor+offset)%schedule.len();
                        let id=&schedule[slot];
                        let source=facade.sources.get_mut(id).ok_or_else(||anyhow::anyhow!("missing facade source"))?;
                        if let Some(frame)=source.outgoing.front() {
                            let family=if matches!(frame,Frame::Result {..}) {"res"} else {"in"};
                            // R11: the delivery's transient copies, paid before encoding; a refusal is a `Refused`.
                            let decision = match source.transit(family) { Ok(_transit) => admit(&link, &source.spec.module.source_ref, family, id, frame)?, Err(_) => moli_modules::link::Publication::Refused };
                            match decision {
                                moli_modules::link::Publication::Admitted=>{source.outgoing.pop_front();cursor=(slot+1)%schedule.len();},
                                moli_modules::link::Publication::Refused if family=="res"=>{source.outgoing.pop_front();cursor=(slot+1)%schedule.len();},
                                moli_modules::link::Publication::Refused=>{congested=true;},
                                moli_modules::link::Publication::Closed=>anyhow::bail!("facade transport closed"),
                            }
                            break;
                        }
                    }
                    if congested {
                        ensure!(blocked.get_or_insert_with(Instant::now).elapsed()<Duration::from_secs(2), "facade broker backpressure deadline");
                    } else { blocked=None; }
                }
            }
        }
        ensure!(!facade.failed.load(Ordering::Acquire), "facade ingress overflow/closed");
        Ok(())
    }.await;
    facade.stop.cancel();
    let collected = collect(&facade, &mut work, &mut link).await;
    result.and(collected)
}

async fn collect(facade: &Facade, work: &mut JoinSet<Frame>, link: &mut ModuleLink) -> Result<()> {
    // Native work is not detached by a timeout, generation change or stop.
    for source in facade.sources.values() {
        if let Ok(mut staged) = source.ingress.staged.lock() {
            staged.clear();
        }
    }
    while let Some(frame) = work.join_next().await {
        let frame = frame?;
        if let Frame::Result { module, .. } = &frame {
            let _ = link.publish(&topic("res", module), &frame.encode()?);
        }
    }
    for (id, source) in &facade.sources {
        let frame = Frame::Lost {
            v: 1,
            module: id.clone(),
            generation: source.generation.clone(),
        };
        let _ = link.publish(&topic("in", id), &frame.encode()?);
    }
    link.flush_disconnect().await
}

fn legacy_issue(result: &Result<(), CommandError>) -> Issue {
    match result {
        // Historical reply promises handoff, never physical confirmation.
        Ok(()) => Issue::Sent,
        Err(CommandError::NeedsApproval { .. }) => Issue::Held,
        Err(
            CommandError::AccessDenied
            | CommandError::UnknownPoint
            | CommandError::ReadOnly
            | CommandError::Invalid(_),
        ) => Issue::Refused,
        Err(_) => Issue::Uncertain,
    }
}

pub(super) type Repairs = VecDeque<(String, String, bool, u64)>;

/// R12: a repair is paid before it is kept (its strings, the backing's
/// growth); a refused request is ignored. A newer request for the same
/// source replaces the queued one.
fn defer(
    deferred: &mut Repairs,
    charge: &mut super::budget::Charge,
    repair: (String, String, bool, u64),
) {
    let strings = repair.0.capacity() + repair.1.capacity();
    if let Some(queued) = deferred.iter_mut().find(|(id, _, _, _)| *id == repair.0) {
        let held = queued.0.capacity() + queued.1.capacity();
        if charge
            .grow(super::cost::bytes(strings.saturating_sub(held)))
            .is_ok()
        {
            *queued = repair;
        }
    } else {
        if deferred.len() >= 64 {
            // R12 (N2d): beyond the existing bound the request is ignored,
            // as the v6.2 says; the bound itself is unchanged.
            return;
        }
        let capacity = if deferred.len() == deferred.capacity() {
            (deferred.capacity() + 1).next_power_of_two().max(4)
        } else {
            deferred.capacity()
        };
        // B1: a growth pays its whole new backing while the old one still
        // exists; the old one is released below, after the reallocation.
        let growth = if capacity > deferred.capacity() {
            super::cost::bytes(capacity * std::mem::size_of::<(String, String, bool, u64)>())
        } else {
            0
        };
        if charge.grow(growth + super::cost::bytes(strings)).is_ok() {
            deferred.reserve_exact(capacity - deferred.len());
            deferred.push_back(repair);
        }
    }
    // Released after the replaced strings' drop.
    let _ = charge.set(repairs_cost(deferred, deferred.capacity()));
}

/// H17: the repairs' strings and a backing of `capacity` entries.
fn repairs_cost(deferred: &Repairs, capacity: usize) -> u64 {
    super::cost::bytes(
        capacity * std::mem::size_of::<(String, String, bool, u64)>()
            + deferred
                .iter()
                .map(|(module, request, _, _)| module.capacity() + request.capacity())
                .sum::<usize>(),
    )
}

fn admit(
    link: &ModuleLink,
    source: &str,
    family: &str,
    module: &str,
    frame: &Frame,
) -> Result<moli_modules::link::Publication> {
    #[cfg(any(test, feature = "facade-contract-test"))]
    let _step = super::super::probe::step(source);
    #[cfg(not(any(test, feature = "facade-contract-test")))]
    let _ = source;
    let decision = link.admit(&topic(family, module), &frame.encode()?);
    #[cfg(any(test, feature = "facade-contract-test"))]
    super::super::probe::submitted(source, frame, decision);
    Ok(decision)
}
pub(super) fn service_deferred(facade: &mut Facade, deferred: &mut Repairs) -> Result<()> {
    if let Some(index) =
        deferred
            .iter()
            .position(|(module, _, _, _): &(String, String, bool, u64)| {
                facade
                    .sources
                    .get(module)
                    .is_some_and(|source| source.outgoing.is_empty())
            })
    {
        let (module, id, describe, expires) = deferred
            .remove(index)
            .ok_or_else(|| anyhow::anyhow!("missing deferred recovery"))?;
        if moli_core::now_ms() < expires {
            facade
                .sources
                .get_mut(&module)
                .ok_or_else(|| anyhow::anyhow!("foreign recovery"))?
                .resync(id, describe)?;
        }
    }
    Ok(())
}
