//! One owned actor loop per host, shared by its configured fixture instances.
use crate::{
    ModuleContext, ModuleLink,
    wire::{Frame, topic},
};
use anyhow::{Result, ensure};
use std::time::Duration;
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
    for module in &mut modules {
        link.subscribe(&topic("cmd", &module.spec.id)).await?;
        link.subscribe(&topic("control", &module.spec.id)).await?;
    }
    for module in &modules {
        for frame in module.declarations()? {
            link.publish(&topic("in", &module.spec.id), &frame.encode()?)?;
        }
    }
    let mut interval = tokio::time::interval(Duration::from_secs(1));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let observation_step = 0u64;
    let result=async {
        loop {tokio::select!{biased;
            ()=stop.cancelled()=>break,
            _=interval.tick()=>{
                for module in &mut modules {for frame in module.observations(observation_step)?{link.publish(&topic("in",&module.spec.id),&frame.encode()?)?;}}
            }
            packet=link.recv()=>{
                let packet=packet?;let frame=Frame::decode(&packet.body)?;
                let id=packet.topic.rsplit('/').next().unwrap_or_default();
                let module=modules.iter_mut().find(|m|m.spec.id==id).ok_or_else(||anyhow::anyhow!("foreign host topic"))?;
                // Rejected packets never call the encoder. Their failure is
                // not a successful execution receipt; the core owns its timeout.
                let request=match &frame{Frame::Command{generation,id:request,..} if generation==&module.generation=>Some(request.clone()),_=>None};
                let valid_cancel=matches!(&frame,Frame::Cancel{generation,..} if generation==&module.generation);
                match module.accept(frame){
                    Ok(Some(reply))=>link.publish(&topic("res",id),&reply.encode()?)?,
                    Ok(None)=>{},
                    Err(error)=>{if let Some(request)=request{let reply=Frame::Result{v:1,module:module.spec.id.clone(),generation:module.generation.clone(),id:request,status:crate::wire::Issue::Refused};link.publish(&topic("res",id),&reply.encode()?)?;}else if valid_cancel{return Err(error);}}
                }
            }
        }}
        Ok::<_,anyhow::Error>(())
    }.await;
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
