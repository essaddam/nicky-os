//! Bounded SOAP and announcement work beside command reception.
use super::{
    AV, Arc, BoxFuture, Config, DeviceId, DriverCtx, Duration, POLL, QUIET_FOR, RENDERING, Speaker,
    Value, announce, describe, device, poll, set_quiet, speak, speaker_pin, tag,
};
use moli_runtime::{SendPermit, orders::OrderLine};
use std::time::Instant;
#[derive(Clone)]
struct Write {
    key: Arc<str>,
    value: Value,
}
struct Outcome {
    write: Write,
    result: Result<(), String>,
}
fn issue(permit: &SendPermit) -> String {
    if permit.emitted() {
        moli_i18n::tr!("pilotes.ordres.sans_reponse")
    } else {
        moli_i18n::tr!("pilotes.ordres.non_envoye")
    }
}
async fn ending(
    speaker: &Speaker,
    #[cfg(test)] fixture: Option<&Arc<super::announce_tests::Wire>>,
) {
    #[cfg(test)]
    if let Some(wire) = fixture {
        wire.stop.notified().await;
        return;
    }
    #[cfg(test)]
    if let Some(wire) = &speaker.wire {
        wire.stop.notified().await;
        return;
    }
    let _ = speaker;
    std::future::pending::<()>().await;
}
async fn initializing<T>(
    ctx: &mut DriverCtx,
    speaker: &Speaker,
    future: impl std::future::Future<Output = T>,
    #[cfg(test)] fixture: Option<&Arc<super::announce_tests::Wire>>,
) -> Option<T> {
    tokio::pin!(future);
    loop {
        tokio::select! {
            value=&mut future=>return Some(value),
            ()=ending(speaker, #[cfg(test)] fixture)=>return None,
            command=ctx.next_command()=>{let command=command?;command.reply(Err(moli_i18n::tr!("pilotes.ordres.non_envoye")));}
        }
    }
}
async fn send(speaker: &Speaker, write: &Write, permit: &SendPermit) -> Result<(), String> {
    let (target, action, args): (_, _, Vec<(&str, String)>) = match (&*write.key, &write.value) {
        ("playing", Value::Bool(true)) => (
            AV,
            "Play",
            vec![("InstanceID", "0".into()), ("Speed", "1".into())],
        ),
        ("playing", Value::Bool(false)) => (AV, "Pause", vec![("InstanceID", "0".into())]),
        ("mute", Value::Bool(muted)) => (
            RENDERING,
            "SetMute",
            vec![
                ("InstanceID", "0".into()),
                ("Channel", "Master".into()),
                ("DesiredMute", if *muted { "1" } else { "0" }.into()),
            ],
        ),
        ("volume", value) => {
            #[allow(clippy::cast_possible_truncation)]
            let level = value
                .as_f64()
                .ok_or_else(|| issue(permit))?
                .round()
                .clamp(0.0, 100.0) as i64;
            (
                RENDERING,
                "SetVolume",
                vec![
                    ("InstanceID", "0".into()),
                    ("Channel", "Master".into()),
                    ("DesiredVolume", level.to_string()),
                ],
            )
        }
        (key, _) => return Err(moli_i18n::tr!("pilotes.sonos.ne_se_regle_pas", point = key)),
    };
    let args: Vec<_> = args
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();
    #[cfg(test)]
    if let Some(wire) = &speaker.wire {
        wire.before_send().await;
    }
    let answer = moli_net::upnp::soap_once_guarded(
        &speaker.host,
        speaker.port,
        target,
        action,
        &args,
        permit.deadline(),
        || permit.begin_send(),
    )
    .await;
    let (status, body) = answer.map_err(|_| issue(permit))?;
    let xml = String::from_utf8_lossy(&body);
    if !status.is_success() || tag(&xml, "Fault").is_some() {
        return Err(moli_i18n::tr!(
            "pilotes.sonos.refus_enceinte",
            reason = format!(
                "SOAP {} ({})",
                status.as_u16(),
                tag(&xml, "errorCode").unwrap_or("?")
            )
        ));
    }
    Ok(())
}
fn complete(
    line: &mut OrderLine<Write>,
    outcome: Outcome,
    ctx: &DriverCtx,
    id: &DeviceId,
    last_write: &mut Option<Instant>,
) {
    if outcome.result.is_ok() {
        *last_write = Some(Instant::now());
        ctx.set_state(id, &outcome.write.key, outcome.write.value.clone());
    }
    if let Some(command) = line.sent() {
        if command.abandoned()
            && let Err(error) = &outcome.result
        {
            ctx.media_publisher().tell("sonos", error.clone());
        }
        command.reply(outcome.result);
    } else if let Err(error) = outcome.result {
        ctx.media_publisher().tell("sonos", error);
    }
}
async fn until_due(at: Option<Instant>) {
    if let Some(at) = at {
        tokio::time::sleep_until(at.into()).await;
    } else {
        std::future::pending::<()>().await;
    }
}
async fn until_quiet(at: Option<u64>) {
    if let Some(at) = at {
        tokio::time::sleep(Duration::from_millis(
            at.saturating_sub(moli_core::now_ms()),
        ))
        .await;
    } else {
        std::future::pending::<()>().await;
    }
}

struct Announcement {
    text: String,
    epoch: u64,
    started: Instant,
}
struct Announcing {
    future: BoxFuture<'static, Result<(), String>>,
    permit: SendPermit,
    progress: Arc<announce::Progress>,
    reported: bool,
}
struct Announcements {
    line: OrderLine<Announcement>,
    current: Option<Announcing>,
    announcer: Option<Arc<announce::Announcer>>,
}
impl Drop for Announcements {
    fn drop(&mut self) {
        if let Some(announcer) = &self.announcer {
            announcer.stop();
        }
    }
}
impl Announcements {
    fn new(announcer: Option<Arc<announce::Announcer>>) -> Self {
        Self {
            line: OrderLine::new(announce::MAX_WAITING),
            current: None,
            announcer,
        }
    }
    fn len(&self) -> usize {
        let retained = self.current.as_ref().is_some_and(|current| {
            !self.line.sending() || Instant::now() >= current.permit.deadline()
        });
        self.line.len() + usize::from(retained)
    }
    fn push(&mut self, command: moli_runtime::CommandRequest, text: String) {
        if self.len() >= announce::MAX_WAITING {
            command.reply(Err(moli_i18n::tr!(
                "pilotes.sonos.file_pleine",
                count = announce::MAX_WAITING
            )));
            return;
        }
        let Some(announcer) = &self.announcer else {
            command.reply(Err(moli_i18n::tr!(
                "pilotes.sonos.annonces_non_configurees"
            )));
            return;
        };
        #[cfg(test)]
        let before = self.line.len();
        self.line.push(
            command,
            Announcement {
                text,
                epoch: announcer.epoch(),
                started: Instant::now(),
            },
        );
        #[cfg(test)]
        if self.line.len() > before {
            announcer.admitted();
        }
    }
    fn rpc(&mut self, ctx: &DriverCtx) {
        let Some(current) = self.current.as_mut() else {
            return;
        };
        if current.reported
            || !current
                .progress
                .accepted
                .load(std::sync::atomic::Ordering::Acquire)
        {
            return;
        }
        current.reported = true;
        if let Some(command) = self.line.sent() {
            if command.abandoned() {
                ctx.media_publisher()
                    .tell("sonos", moli_i18n::tr!("pilotes.sonos.annonce_acceptee"));
            }
            command.reply(Ok(()));
        } else {
            ctx.media_publisher()
                .tell("sonos", moli_i18n::tr!("pilotes.sonos.annonce_acceptee"));
        }
    }
    fn maintain(&mut self, ctx: &DriverCtx) -> Option<Instant> {
        self.rpc(ctx);
        if let Some(current) = &self.current
            && Instant::now() >= current.permit.deadline()
            && let Some(command) = self.line.sent()
        {
            command.reply(Err(announce::issue(&current.permit)));
        }
        let due = self.line.due();
        if self.current.is_none()
            && let Some((message, permit)) = self.line.to_send()
        {
            let announcer = Arc::clone(self.announcer.as_ref().unwrap());
            let progress = Arc::new(announce::Progress::default());
            let live = announce::Live {
                permit: permit.clone(),
                epoch: message.epoch,
                started: message.started,
                progress: Arc::clone(&progress),
            };
            self.current = Some(Announcing {
                future: Box::pin(async move { announcer.execute(&message.text, &live).await }),
                permit,
                progress,
                reported: false,
            });
        }
        due
    }
    fn complete(&mut self, result: Result<(), String>, ctx: &DriverCtx) {
        self.rpc(ctx);
        let current = self.current.take().unwrap();
        if current.reported {
            if let Err(error) = result {
                ctx.media_publisher().tell("sonos", error);
            }
        } else if let Some(command) = self.line.sent() {
            if command.abandoned()
                && let Err(error) = &result
            {
                ctx.media_publisher().tell("sonos", error.clone());
            }
            command.reply(result);
        } else if let Err(error) = result {
            ctx.media_publisher().tell("sonos", error);
        }
    }
    async fn close(&mut self, ctx: &DriverCtx) {
        if let Some(announcer) = &self.announcer {
            announcer.stop();
        }
        self.line.close();
        if let Some(current) = self.current.as_mut()
            && current.permit.emitted()
        {
            let result = (&mut current.future).await;
            self.complete(result, ctx);
        }
        self.current = None;
    }
}
async fn announcement_changed(progress: Option<Arc<announce::Progress>>) {
    if let Some(progress) = progress {
        progress.changed.notified().await;
    } else {
        std::future::pending::<()>().await;
    }
}

struct Ready {
    id: DeviceId,
    announcer: Option<Arc<announce::Announcer>>,
}
async fn bootstrap(
    config: &Config,
    ctx: &mut DriverCtx,
    speaker: &Speaker,
    #[cfg(test)] fixture: Option<&Arc<super::announce_tests::Wire>>,
) -> anyhow::Result<Option<Ready>> {
    let address = speaker.clone();
    let Some(description) = initializing(
        ctx,
        speaker,
        async move { describe(&address).await },
        #[cfg(test)]
        fixture,
    )
    .await
    else {
        return Ok(None);
    };
    let (udn, room, model) = description?;
    let id = ctx.device_id(&udn);
    let announcer = if let Some(settings) = &config.announce {
        #[cfg(not(test))]
        let pin = speaker_pin(speaker.clone(), ctx);
        #[cfg(test)]
        let pin: BoxFuture<'static, Option<String>> = if let Some(wire) = fixture {
            let wire = Arc::clone(wire);
            Box::pin(async move { wire.pin().await })
        } else {
            speaker_pin(speaker.clone(), ctx)
        };
        let Some(pin) = initializing(
            ctx,
            speaker,
            async move {
                tokio::time::timeout(Duration::from_secs(12), pin)
                    .await
                    .unwrap_or(None)
            },
            #[cfg(test)]
            fixture,
        )
        .await
        else {
            return Ok(None);
        };
        let announcer = announce::Announcer::new(
            &speaker.host,
            &udn,
            settings.clone(),
            pin,
            ctx.media_publisher(),
        );
        #[cfg(test)]
        let announcer = if let Some(wire) = fixture {
            announce::Announcer::with_wire(announcer, Arc::clone(wire))
        } else {
            announcer
        };
        Some(announcer)
    } else {
        None
    };
    ctx.upsert_device(device(ctx, &id, &room, &model, announcer.is_some()));
    ctx.ready();
    Ok(Some(Ready { id, announcer }))
}
type PollResult = (Instant, anyhow::Result<Vec<(&'static str, Value)>>);

pub(super) async fn run(
    config: &Config,
    ctx: &mut DriverCtx,
    speaker: Speaker,
) -> anyhow::Result<()> {
    run_owner(
        config,
        ctx,
        speaker,
        #[cfg(test)]
        None,
    )
    .await
}
#[cfg(test)]
pub(super) async fn run_fixture(
    config: &Config,
    ctx: &mut DriverCtx,
    speaker: Speaker,
    fixture: Arc<super::announce_tests::Wire>,
) -> anyhow::Result<()> {
    run_owner(config, ctx, speaker, Some(fixture)).await
}
fn restore_quiet(ctx: &DriverCtx, id: &DeviceId) -> Option<u64> {
    let quiet_until = match (ctx.current(id, "quiet"), ctx.current(id, "quiet_until")) {
        (Some(Value::Bool(true)), Some(Value::Int(until))) => u64::try_from(until).ok(),
        _ => None,
    }
    .filter(|until| *until > moli_core::now_ms());
    set_quiet(ctx, id, quiet_until);
    quiet_until
}
async fn run_owner(
    config: &Config,
    ctx: &mut DriverCtx,
    speaker: Speaker,
    #[cfg(test)] fixture: Option<Arc<super::announce_tests::Wire>>,
) -> anyhow::Result<()> {
    let Some(Ready { id, announcer }) = bootstrap(
        config,
        ctx,
        &speaker,
        #[cfg(test)]
        fixture.as_ref(),
    )
    .await?
    else {
        return Ok(());
    };
    let mut quiet_until = restore_quiet(ctx, &id);
    let mut tick = tokio::time::interval(POLL);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut line = OrderLine::<Write>::new(4);
    let mut sending: Option<BoxFuture<'static, Outcome>> = None;
    let mut send_deadline = None;
    let mut reading: Option<BoxFuture<'static, PollResult>> = None;
    let mut online = None;
    let mut last_write = None;
    let mut announcements = Announcements::new(announcer.clone());
    loop {
        let due = line.due();
        let announcement_due = announcements.maintain(ctx);
        let progress = announcements
            .current
            .as_ref()
            .map(|current| Arc::clone(&current.progress));
        if sending.is_none()
            && let Some((write, permit)) = line.to_send()
        {
            let speaker = speaker.clone();
            send_deadline = Some(permit.deadline());
            sending = Some(Box::pin(async move {
                let result = tokio::time::timeout_at(
                    permit.deadline().into(),
                    send(&speaker, &write, &permit),
                )
                .await
                .unwrap_or_else(|_| Err(issue(&permit)));
                Outcome { write, result }
            }));
        }
        tokio::select! {
            ()=ending(&speaker, #[cfg(test)] fixture.as_ref())=>break,
            command=ctx.next_command()=>{
                let Some(command)=command else{break;};
                if command.device.id!=id{command.reply(Err(moli_i18n::tr!("pilotes.ordres.non_envoye")));continue;}
                if &*command.key=="announce"{
                    if quiet_until.is_some_and(|until|until>moli_core::now_ms()){
                        command.reply(Ok(()));
                    }else{
                        match speak(announcer.as_ref(),&command.value){
                            Ok(text)=>announcements.push(command,text),
                            Err(error)=>command.reply(Err(error)),
                        }
                    }
                    continue;
                }
                if &*command.key=="quiet"{
                    if command.abandoned(){command.reply(Err(moli_i18n::tr!("pilotes.ordres.non_envoye")));continue;}
                    quiet_until=matches!(command.value,Value::Bool(true)).then(||moli_core::now_ms()+u64::try_from(QUIET_FOR.as_millis()).unwrap_or(u64::MAX));
                    if quiet_until.is_some()&&let Some(announcer)=&announcer{announcer.silence();}
                    set_quiet(ctx,&id,quiet_until);command.reply(Ok(()));continue;
                }
                let retained=usize::from(line.sending()&&send_deadline.is_some_and(|at|Instant::now()>=at));
                if line.len()+retained>=4{command.reply(Err(moli_i18n::tr!("pilotes.ordres.trop")));continue;}
                let write=Write{key:Arc::clone(&command.key),value:command.value.clone()};
                #[cfg(test)] let before=line.len();
                line.push(command,write);
                #[cfg(test)] if line.len()>before&&let Some(wire)=&speaker.wire{wire.admitted.fetch_add(1,std::sync::atomic::Ordering::AcqRel);}
            }
            outcome=async{sending.as_mut().unwrap().await},if sending.is_some()=>{sending=None;send_deadline=None;complete(&mut line,outcome,ctx,&id,&mut last_write);}
            _=tick.tick(),if reading.is_none()=>{
                let speaker=speaker.clone();let started=Instant::now();reading=Some(Box::pin(async move{(started,poll(&speaker).await)}));
            }
            (started,result)=async{reading.as_mut().unwrap().await},if reading.is_some()=>{
                reading=None;if last_write.is_some_and(|at|started<at){continue;}
                match result{
                    Ok(values)=>{if online!=Some(true){online=Some(true);ctx.set_availability(&id,true);}for(key,value)in values{ctx.set_state(&id,key,value);}}
                    Err(error)=>{if online!=Some(false){online=Some(false);ctx.set_availability(&id,false);tracing::debug!(host=%speaker.host,error=%error,"sonos unreachable");}}
                }
            }
            result=async{(&mut announcements.current.as_mut().unwrap().future).await},if announcements.current.is_some()=>{announcements.complete(result,ctx);}
            ()=announcement_changed(progress)=>{},
            ()=until_due(announcement_due)=>{},
            ()=until_due(due)=>{},
            ()=until_quiet(quiet_until)=>{quiet_until=None;set_quiet(ctx,&id,None);},
        }
    }
    line.close();
    drop(reading.take());
    announcements.close(ctx).await;
    if let Some(sending) = sending.take() {
        let outcome = sending.await;
        complete(&mut line, outcome, ctx, &id, &mut last_write);
    }
    Ok(())
}
