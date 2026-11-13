//! One bounded FIFO for JointSpace and wake work; Android remains separate.
use super::{
    CERT, CommandRequest, Config, DeviceId, DriverCtx, PIN_MISMATCH, POLL, Tv, Value, WAKING,
    WakePermit, android, apply_joint, bounded_wake, device, poll, until,
};
use moli_runtime::{BoxFuture, orders::OrderLine};
use std::sync::Arc;

struct Write {
    key: Arc<str>,
    value: Value,
    wake: Option<u64>,
}
type Seen = (Vec<(&'static str, Value)>, f64);

pub(super) fn joint(command: &CommandRequest, online: Option<bool>) -> bool {
    matches!(&*command.key, "volume" | "mute" | "key" | "ambilight")
        || (&*command.key == "power"
            && !(command.value == Value::Bool(true) && online != Some(true)))
}
fn side(
    config: &Config,
    ctx: &DriverCtx,
    tv: &Tv,
) -> (
    Option<android::Android>,
    tokio::sync::mpsc::Receiver<android::Up>,
) {
    #[cfg(test)]
    if tv.synthetic.is_some() {
        let (_, rx) = tokio::sync::mpsc::channel(1);
        return (None, rx);
    }
    let _ = tv;
    let (side, rx) = android::Android::start(ctx, &config.host);
    (Some(side), rx)
}

#[allow(clippy::too_many_lines)] // preserve legacy result handling beside the isolated work
pub(super) async fn run(
    config: &Config,
    ctx: &mut DriverCtx,
    tv: Tv,
    id: &DeviceId,
    name: &str,
) -> anyhow::Result<()> {
    let (android, ups) = side(config, ctx, &tv);
    serve(config, ctx, tv, id, name, android, ups, true, None).await
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(super) async fn serve(
    config: &Config,
    ctx: &mut DriverCtx,
    tv: Tv,
    id: &DeviceId,
    name: &str,
    mut android: Option<android::Android>,
    mut ups: tokio::sync::mpsc::Receiver<android::Up>,
    observe: bool,
    normal_stop: Option<Arc<tokio::sync::Notify>>,
) -> anyhow::Result<()> {
    let tv = Arc::new(tv);
    let mut max = 60.0;
    ctx.upsert_device(device(ctx, id, name, max));
    ctx.ready();
    let mut tick = tokio::time::interval(POLL);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut online = if observe { None } else { Some(true) };
    #[cfg(test)]
    if let Some(wire) = &tv.synthetic {
        online = Some(!wire.wake_mode);
        if !wire.polling {
            tick.reset();
        }
    }
    let generation = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let mut observing = None;
    let mut line = OrderLine::<Write>::new(4);
    let mut sending: Option<BoxFuture<'static, Result<(), String>>> = None;
    let mut sending_permit = None;
    let mut reading: Option<BoxFuture<'static, anyhow::Result<Seen>>> = None;
    let mut remote_parent = android.as_mut().and_then(android::Android::take_parent);
    let mut cast_parent = android
        .as_mut()
        .and_then(android::Android::take_cast_parent);
    let mut cast_pinning: Option<BoxFuture<'static, (u64, bool)>> = None;
    let mut android_sending: Option<BoxFuture<'static, Result<(), String>>> = None;
    let mut pinning: Option<BoxFuture<'static, (u64, bool)>> = None;
    let result=async{
        loop{
            let wake=line.due();
            let remote_due=android.as_mut().and_then(android::Android::due);
            if let Some(android)=&mut android {
                if android_sending.is_none(){android_sending=android.take_work();}
                if pinning.is_none(){pinning=android.pin_work(ctx);}
                if cast_pinning.is_none(){cast_pinning=android.cast_pin_work(ctx);}
            }
            if sending.is_none()&&let Some((write,permit))=line.to_send(){
                sending_permit=Some(permit.clone());
                let tv=Arc::clone(&tv);
                let config=config.clone();
                let generation=Arc::clone(&generation);
                if write.wake.is_some(){observing=Some(tokio::time::Instant::now()+WAKING);}
                sending=Some(Box::pin(async move{
                    if let Some(expected)=write.wake{
                        bounded_wake(&config,&tv,&WakePermit{permit,generation,expected}).await
                    }else{apply_joint(&tv,&write.key,&write.value,&permit).await}
                }));
            }
            tokio::select!{
                ()=async{if let Some(stop)=&normal_stop{stop.notified().await}else{std::future::pending().await}}=>{break Ok(());}
                command=ctx.next_command()=>{
                    let Some(command)=command else{break Ok(());};
                    if matches!((&*command.key,&command.value),("power",Value::Bool(false))){
                        generation.fetch_add(1,std::sync::atomic::Ordering::AcqRel);
                        observing=None;
                    }
                    let app_wake= &*command.key=="app" && matches!(&command.value,Value::Text(t) if !t.trim().is_empty())
                        && android.as_ref().is_some_and(android::Android::can_launch) && online!=Some(true);
                    let power_wake=matches!((&*command.key,&command.value),("power",Value::Bool(true))) && online!=Some(true);
                    if joint(&command,online)||power_wake||app_wake{
                        let write=Write{key:Arc::clone(&command.key),value:command.value.clone(),
                            wake:(power_wake||app_wake).then(||generation.load(std::sync::atomic::Ordering::Acquire))};
                        line.push(command,write);
                        #[cfg(test)]
                        if let Some(wire)=&tv.synthetic{wire.received.add_permits(1);}
                    }else if let Some(android)=&mut android{
                        if let ("app",Value::Text(target))=(&*command.key,&command.value){
                            let target=target.to_string();android.launch(&target,android::Waiting::order(command));
                        }else if &*command.key=="text" {android.write_order(command);
                        }else if &*command.key=="media_control"{android.control_order(command);
                        }else{let error=moli_i18n::tr!("pilotes.philips.ne_se_regle_pas",point=&*command.key);command.reply(Err(error));}
                    }else{let error=moli_i18n::tr!("pilotes.philips.ne_se_regle_pas",point=&*command.key);command.reply(Err(error));}
                }
                answer=async{sending.as_mut().unwrap().await},if sending.is_some()=>{
                    sending=None;
                    let completed_permit=sending_permit.take();
                    if let Some(command)=line.sent(){
                        if command.abandoned()&&let Err(error)=&answer{ctx.media_publisher().tell("philips",error.clone());}
                        if answer.is_ok() && !command.abandoned() && &*command.key=="app" {
                            if let (Some(android),Value::Text(target),Some(permit))=(&mut android,&command.value,completed_permit){
                                let target=target.to_string();android.launch(&target,android::Waiting::continued(command,permit));
                            }else{command.reply(Err(moli_i18n::tr!("pilotes.philips.reveil_non_confirme")));}
                        }else{command.reply(answer);}
                    }else if let Err(error)=answer{ctx.media_publisher().tell("philips",error);}
                }
                answer=async{android_sending.as_mut().unwrap().await},if android_sending.is_some()=>{
                    android_sending=None;if let Some(android)=&mut android{android.complete(answer,ctx);}
                }
                ()=async{remote_parent.as_mut().unwrap().await},if remote_parent.is_some()=>{remote_parent=None;}
                ()=async{cast_parent.as_mut().unwrap().await},if cast_parent.is_some()=>{cast_parent=None;}
                pinned=async{cast_pinning.as_mut().unwrap().await},if cast_pinning.is_some()=>{
                    cast_pinning=None;if let Some(android)=&mut android{android.cast_pin_finished(pinned);}
                }
                pinned=async{pinning.as_mut().unwrap().await},if pinning.is_some()=>{
                    pinning=None;if let Some(android)=&mut android{android.pin_finished(pinned);}
                }
                Some(up)=ups.recv()=>{if let Some(android)=&mut android{android.on(up,ctx,id);}},
                ()=until(remote_due)=>{if let Some(android)=&mut android{android.settle();}},
                ()=next_tick(&mut tick,&tv),if reading.is_none()&&observe=>{
                    let tv=Arc::clone(&tv);reading=Some(Box::pin(async move{poll(&tv).await}));
                }
                polled=async{reading.as_mut().unwrap().await},if reading.is_some()=>{
                    reading=None;if let Some(android)=&mut android{android.tick(polled.is_ok());}
                    match polled{
                        Ok((values,seen_max))=>{
                            observing=None;
                            if(seen_max-max).abs()>f64::EPSILON{max=seen_max;ctx.upsert_device(device(ctx,id,name,max));}
                            if online!=Some(true){online=Some(true);ctx.set_availability(id,true);}
                            for(key,value)in values{
                                if key=="app"&&android.as_ref().is_some_and(android::Android::knows_the_app){continue;}
                                ctx.set_state(id,key,value);
                            }
                        }
                        Err(error)=>{
                            if format!("{error:#}").contains(PIN_MISMATCH){
                                line.close();drop(sending.take());ctx.wait_for(moli_i18n::tr!("pilotes.philips.certificat_change",instance=ctx.instance(),key=CERT));
                                ctx.cancelled().await;break Ok(());
                            }
                            if online!=Some(false){online=Some(false);ctx.set_availability(id,false);ctx.set_state(id,"power",Value::Bool(false));tracing::warn!(instance=%ctx.instance(),error=%format!("{error:#}"),"tv unreachable");}
                        }
                    }
                    #[cfg(test)]
                    if let Some(wire)=&tv.synthetic { wire.poll_finished.add_permits(1); }
                }
                ()=until(observing)=>{observing=None;tracing::info!(instance=%ctx.instance(),"passive wake observation expired");}
                ()=until(wake.map(Into::into))=>{}
            }
        }
    }.await;
    line.close();
    drop(sending.take());
    drop(reading.take());
    drop(pinning.take());
    drop(cast_pinning.take());
    if let Some(android) = &mut android {
        android.close_admission();
    }
    // Normal closure keeps the Remote session/result polled until acquisition ends.
    while android_sending.is_some() {
        tokio::select! {
            answer=async{android_sending.as_mut().unwrap().await}=>{
                android_sending=None;if let Some(android)=&mut android{android.complete(answer,ctx);}
            }
            ()=async{remote_parent.as_mut().unwrap().await},if remote_parent.is_some()=>{remote_parent=None;}
            ()=async{cast_parent.as_mut().unwrap().await},if cast_parent.is_some()=>{cast_parent=None;}
            Some(_)=ups.recv()=>{}
        }
    }
    if let Some(android) = &mut android {
        android.drop_sender();
    }
    while remote_parent.is_some() || cast_parent.is_some() {
        tokio::select! {
            ()=async{remote_parent.as_mut().unwrap().await},if remote_parent.is_some()=>{remote_parent=None;}
            ()=async{cast_parent.as_mut().unwrap().await},if cast_parent.is_some()=>{cast_parent=None;}
            Some(_)=ups.recv()=>{}
        }
    }
    result
}

async fn next_tick(tick: &mut tokio::time::Interval, tv: &Tv) {
    #[cfg(test)]
    if let Some(wire) = &tv.synthetic
        && wire.wake_mode
    {
        wire.poll_trigger.acquire().await.unwrap().forget();
        return;
    }
    let _ = tv;
    tick.tick().await;
}
