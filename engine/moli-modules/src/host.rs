//! One owned actor loop per host, shared by its configured fixture instances.
mod egress;
use crate::{
    ModuleContext, ModuleLink,
    wire::{Frame, topic},
};
use anyhow::{Result, ensure};
use egress::emit;
use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug)]
pub struct HostReport {
    pub encoded: std::collections::BTreeMap<String, u64>,
}
pub async fn run(
    link: ModuleLink,
    modules: Vec<ModuleContext>,
    stop: CancellationToken,
) -> Result<()> {
    run_report(link, modules, stop).await.map(|_| ())
}
/// Same owned production loop, with post-collection fixture counters.
pub async fn run_report(
    mut link: ModuleLink,
    mut modules: Vec<ModuleContext>,
    stop: CancellationToken,
) -> Result<HostReport> {
    ensure!(
        !modules.is_empty() && modules.len() <= 32,
        "host module bound"
    );
    let mut inbox = VecDeque::new();
    declare_modules(&mut link, &mut modules, &stop, &mut inbox).await?;
    let mut interval = tokio::time::interval(Duration::from_secs(1));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last_heartbeat = BTreeMap::new();
    let observation_step = 0u64;
    let mut executions = tokio::task::JoinSet::new();
    let mut polls = tokio::task::JoinSet::new();
    let mut polling = std::collections::BTreeSet::new();
    let result=async {
        loop {tokio::select!{biased;
            ()=stop.cancelled()=>break,
            ()=tokio::time::sleep_until(next_heartbeat(&modules, &mut last_heartbeat))=>{
                for (id, frame) in heartbeats(&modules, &mut last_heartbeat) { emit(&mut link, &id, vec![frame], &stop, &mut modules, &mut inbox).await?; }
            }
            _=interval.tick()=>{
                for module in &modules {
                    if polling.insert(module.spec.id.clone()) {
                        let id=module.spec.id.clone();let poll=module.begin_poll(observation_step);
                        polls.spawn(async move { (id,poll.await) });
                    }
                }
            }
            finished=polls.join_next(), if !polls.is_empty()=>{
                let (id,poll)=finished.ok_or_else(||anyhow::anyhow!("missing poll"))??;
                polling.remove(&id);
                let module=modules.iter_mut().find(|m|m.spec.id==id).ok_or_else(||anyhow::anyhow!("foreign poll"))?;
                let frames=module.apply_poll(poll?)?;emit(&mut link,&id,frames,&stop,&mut modules,&mut inbox).await?;
            }
            finished=executions.join_next(), if !executions.is_empty()=>{
                let reply: Frame = finished.ok_or_else(||anyhow::anyhow!("missing execution"))??;
                if let Frame::Result{module,id,..}=&reply {
                    if let Some(context)=modules.iter_mut().find(|m|m.spec.id==*module){context.finish(id);}
                    publish_result(&link,module,&reply)?;
                }
            }
            packet=egress::recv(&mut link,&mut inbox)=>{
                let packet=packet?;let frame=Frame::decode(&packet.body)?;
                let id=packet.topic.rsplit('/').next().unwrap_or_default();
                let module=modules.iter_mut().find(|m|m.spec.id==id).ok_or_else(||anyhow::anyhow!("foreign host topic"))?;
                if let Frame::Resync { module: target, generation, id, describe, expires_ms, .. } = &frame {
                    if packet.topic == topic("control", &module.spec.id) && target == &module.spec.id && generation == &module.generation {
                        let frames = module.resynchronize(id.clone(), *describe, *expires_ms).await?;
                        // Stay in this branch until synced has been emitted: no
                        // observation interval or execution result interleaves.
                        let target = module.spec.id.clone();
                        emit(&mut link, &target, frames, &stop, &mut modules, &mut inbox).await?;
                    }
                    continue;
                }
                // Rejected packets never call the encoder. Their failure is
                // not a successful execution receipt; the core owns its timeout.
                let request=match &frame{Frame::Command{generation,id:request,..} if generation==&module.generation=>Some(request.clone()),_=>None};
                if request.as_deref().is_some_and(|id| module.has_admitted(id)) { continue; }
                let valid_cancel=matches!(&frame,Frame::Cancel{generation,..} if generation==&module.generation);
                let refusal=module.rejection_issue(&frame);
                match module.prepare(frame){
                    Ok(Some(execution))=>{executions.spawn(execution.run());},
                    Ok(None)=>{},
                    Err(error)=>{if let Some(request)=request{let reply=Frame::Result{v:1,module:module.spec.id.clone(),generation:module.generation.clone(),id:request,status:refusal};publish_result(&link,id,&reply)?;}else if valid_cancel{return Err(error);}}
                }
            }
        }}
        Ok::<_,anyhow::Error>(())
    }.await;
    for module in &modules {
        module.cancel_pending();
    }
    while polls.join_next().await.is_some() {}
    while let Some(reply) = executions.join_next().await {
        let reply = reply?;
        if let Frame::Result { module, .. } = &reply {
            let _ = link.publish(&topic("res", module), &reply.encode()?);
        }
    }
    for module in &modules {
        let frame = Frame::Lost {
            v: 1,
            module: module.spec.id.clone(),
            generation: module.generation.clone(),
        };
        let _ = link.publish(&topic("in", &module.spec.id), &frame.encode()?);
    }
    let report = HostReport {
        encoded: modules
            .iter()
            .map(|module| (module.spec.id.clone(), module.encoded))
            .collect(),
    };
    let flushed = link.flush_disconnect().await;
    result.and(flushed).map(|()| report)
}

fn heartbeats(
    modules: &[ModuleContext],
    last_heartbeat: &mut BTreeMap<String, Instant>,
) -> Vec<(String, Frame)> {
    let now = Instant::now();
    modules
        .iter()
        .filter_map(|module| {
            let last = last_heartbeat.entry(module.spec.id.clone()).or_insert(now);
            if last.elapsed() < module.heartbeat_period() {
                return None;
            }
            *last = now;
            Some((module.spec.id.clone(), module.seen()))
        })
        .collect()
}

fn next_heartbeat(
    modules: &[ModuleContext],
    last: &mut BTreeMap<String, Instant>,
) -> tokio::time::Instant {
    let now = Instant::now();
    let next = modules
        .iter()
        .map(|module| {
            *last.entry(module.spec.id.clone()).or_insert(now) + module.heartbeat_period()
        })
        .min()
        .unwrap_or(now);
    tokio::time::Instant::from_std(next)
}

async fn declare_modules(
    link: &mut ModuleLink,
    modules: &mut [ModuleContext],
    stop: &CancellationToken,
    inbox: &mut VecDeque<moli_courtier::Message>,
) -> Result<()> {
    for module in &*modules {
        link.subscribe(&topic("cmd", &module.spec.id)).await?;
        link.subscribe(&topic("control", &module.spec.id)).await?;
    }
    for index in 0..modules.len() {
        let id = modules[index].spec.id.clone();
        let frames = modules[index].declarations()?;
        emit(link, &id, frames, stop, modules, inbox).await?;
    }
    Ok(())
}

fn publish_result(link: &ModuleLink, module: &str, reply: &Frame) -> Result<()> {
    match link.admit(&topic("res", module), &reply.encode()?) {
        crate::link::Publication::Admitted | crate::link::Publication::Refused => Ok(()),
        crate::link::Publication::Closed => anyhow::bail!("MQTT result output closed"),
    }
}

#[cfg(test)]
#[path = "host/result_tests.rs"]
mod result_tests;
