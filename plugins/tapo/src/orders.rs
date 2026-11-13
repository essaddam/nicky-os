//! A single KLAP owner runs beside the bounded command line.
use super::{
    BoxFuture, Bulb, DeviceId, DriverCtx, Json, LOOK_AFTER, Looked, POLL, PoisonError, Tapo, Value,
    device_id, encode, json, values,
};
use moli_runtime::orders::OrderLine;
use std::sync::Arc;
use tokio::time::sleep_until;

const CAPACITY: usize = 4;

pub(super) struct Connected {
    pub bulb: Bulb,
    pub id: DeviceId,
    pub native: String,
    pub configured: String,
    pub follow: bool,
    pub mac: Option<String>,
    #[cfg(test)]
    pub wire: Option<Arc<super::order_tests::Wire>>,
}

struct Write {
    key: Arc<str>,
    value: Value,
    request: Json,
}
enum Outcome {
    Read(anyhow::Result<Json>),
    Sent(Write, Result<(), String>),
    Located(Looked),
}

async fn due(at: Option<std::time::Instant>) {
    match at {
        Some(at) => sleep_until(at.into()).await,
        None => std::future::pending().await,
    }
}

#[allow(clippy::too_many_lines)] // one arm for each owned protocol result
pub(super) async fn run(
    tapo: &Tapo,
    ctx: &mut DriverCtx,
    connected: Connected,
) -> anyhow::Result<()> {
    let Connected {
        bulb,
        id,
        native,
        configured,
        follow,
        mac,
        #[cfg(test)]
        wire,
    } = connected;
    let mut bulb = Some(bulb);
    let mut work: Option<BoxFuture<'_, (Bulb, Outcome)>> = None;
    let mut line = OrderLine::<Write>::new(CAPACITY);
    tapo.pace
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .reset();
    let mut tick = tokio::time::interval(POLL);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut online = None;
    let mut failures = 0u32;
    #[cfg(test)]
    if let Some(wire) = &wire {
        if !wire.polling {
            tick.reset();
        }
        if wire.relocation {
            failures = LOOK_AFTER - 1;
        }
    }
    let result = async {
        loop {
            let wake = line.due();
            if work.is_none() && let Some((write, permit)) = line.to_send() {
                let mut owned = bulb.take().expect("idle protocol owner");
                work = Some(Box::pin(async move {
                    let answer = owned.order(&write.request, &permit).await.map(|_| ());
                    (owned, Outcome::Sent(write, answer))
                }));
            }
            tokio::select! {
                command = ctx.next_command() => {
                    let Some(command) = command else { break Ok(()); };
                    #[cfg(test)]
                    if let Some(wire) = &wire { wire.received.add_permits(1); }
                    match encode(&command.key, &command.value) {
                        Ok(request) => {
                            let write = Write { key: Arc::clone(&command.key), value: command.value.clone(), request };
                            line.push(command, write);
                        }
                        Err(error) => command.reply(Err(format!("{error:#}"))),
                    }
                }
                finished = async { work.as_mut().unwrap().await }, if work.is_some() => {
                    work = None;
                    let (owned, outcome) = finished;
                    bulb = Some(owned);
                    match outcome {
                        Outcome::Sent(write, answer) => {
                            if answer.is_ok() { ctx.set_state(&id, &write.key, write.value); }
                            if let Some(command) = line.sent() {
                                if command.abandoned() && let Err(error) = &answer {
                                    ctx.media_publisher().tell("tapo", error.clone());
                                }
                                command.reply(answer);
                            } else if let Err(error) = answer {
                                ctx.media_publisher().tell("tapo", error);
                            }
                        }
                        Outcome::Read(Ok(info)) => {
                            if device_id(&info).is_some_and(|found| found != native) {
                                break Err(anyhow::anyhow!(moli_i18n::tr!("pilotes.tapo.une_autre")));
                            }
                            if failures > 0 {
                                failures = 0;
                                tapo.pace.lock().unwrap_or_else(PoisonError::into_inner).reset();
                            }
                            if online != Some(true) { online = Some(true); ctx.set_availability(&id, true); }
                            for (key, value) in values(&info) { ctx.set_state(&id, key, value); }
                        }
                        Outcome::Read(Err(error)) => {
                            failures = failures.saturating_add(1);
                            if online != Some(false) {
                                online = Some(false); ctx.set_availability(&id, false);
                                tracing::warn!(instance=%ctx.instance(),error=%format!("{error:#}"),"tapo unreachable");
                            }
                            if follow && failures >= LOOK_AFTER {
                                let owned = bulb.take().expect("idle protocol owner");
                                let expected = native.clone(); let mac = mac.clone();
                                work = Some(Box::pin(async move {
                                    let looked = tapo.locate(&owned, (Some(expected.as_str()), mac.as_deref())).await;
                                    (owned, Outcome::Located(looked))
                                }));
                            }
                        }
                        Outcome::Located(Looked::Found(ip)) => {
                            if let Some(mac) = &mac {
                                // Only persistence/journal after the network
                                // candidate has authenticated and matched id.
                                Tapo::adopt_location(ctx, bulb.as_mut().unwrap(), &configured, &native, mac, ip).await;
                            }
                        }
                        Outcome::Located(_) => {}
                    }
                }
                _ = tick.tick(), if work.is_none() => {
                    let mut owned = bulb.take().expect("idle protocol owner");
                    work = Some(Box::pin(async move {
                        let answer = owned.call(&json!({"method":"get_device_info"})).await;
                        (owned, Outcome::Read(answer))
                    }));
                }
                () = due(wake) => {}
            }
        }
    }.await;
    line.close();
    result
}
