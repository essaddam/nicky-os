//! One owned SSE reader, one reload and one bounded FIFO of physical orders.
use super::{
    Arc, BoxFuture, Bridge, DriverCtx, Index, Json, STREAM_IDLE, SseParser, apply_events,
    publish_resources, put, resources,
};
use anyhow::Context as _;
use http_body_util::BodyExt as _;
use moli_core::{DeviceId, Value};
use moli_runtime::orders::OrderLine;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::time::sleep_until;

const CAPACITY: usize = 4;

/// A path may only leave while the index it was encoded from is still valid.
pub(super) struct TopologyPermit {
    current: Arc<AtomicU64>,
    generation: u64,
}

impl TopologyPermit {
    pub(super) fn valid(&self) -> bool {
        self.current.load(Ordering::Acquire) == self.generation
    }
}

struct Write {
    device: DeviceId,
    key: Arc<str>,
    value: Value,
}

struct Events {
    stream: moli_net::Incoming,
    parser: SseParser,
}

enum Batch {
    Data(Events, Vec<String>),
    Reload,
}

/// Connection setup and frame waits are owned beside command reception.
fn events(
    bridge: Arc<Bridge>,
    previous: Option<Events>,
) -> BoxFuture<'static, anyhow::Result<Batch>> {
    Box::pin(async move {
        let mut events = match previous {
            Some(events) => events,
            None => Events {
                stream: bridge.events().await?,
                parser: SseParser::default(),
            },
        };
        loop {
            let Ok(frame) = tokio::time::timeout(STREAM_IDLE, events.stream.frame()).await else {
                tracing::debug!("hue event stream idle, reopening");
                return Ok(Batch::Reload);
            };
            let frame = frame.context("hue event stream closed")??;
            let Some(data) = frame.data_ref() else {
                continue;
            };
            let payloads = match events.parser.feed(data) {
                Ok(payloads) => payloads,
                Err(error) => {
                    tracing::warn!(%error, "hue event stream dropped, reopening");
                    return Ok(Batch::Reload);
                }
            };
            // Return to reception even for keepalives/partial SSE messages.
            return Ok(Batch::Data(events, payloads));
        }
    })
}

async fn due(at: Option<std::time::Instant>) {
    match at {
        Some(at) => sleep_until(at.into()).await,
        None => std::future::pending().await,
    }
}

pub(super) async fn run(
    bridge: Arc<Bridge>,
    ctx: &mut DriverCtx,
    mut index: Index,
) -> anyhow::Result<()> {
    ctx.ready();
    let mut line = OrderLine::<Write>::new(CAPACITY);
    let mut event_read = Some(events(Arc::clone(&bridge), None));
    let mut reload: Option<BoxFuture<'static, anyhow::Result<Json>>> = None;
    let mut reload_requested = false;
    let mut sending: Option<BoxFuture<'static, Result<(), String>>> = None;
    let topology = Arc::new(AtomicU64::new(0));
    // Every future below is owned by run. Shutdown drops its IO and every
    // queued order; no driver task or order survives a supervisor restart.
    let result = async {
        loop {
            let wake = line.due();
            if reload_requested && reload.is_none() {
                reload_requested = false;
                let bridge = Arc::clone(&bridge);
                reload = Some(Box::pin(async move { resources(&bridge).await }));
            }
            if event_read.is_none() && reload.is_none() && !reload_requested {
                event_read = Some(events(Arc::clone(&bridge), None));
            }
            // A topology refresh may remove/replace a queued target. Keep
            // the FIFO pending (with live deadlines), then encode against
            // the latest index at dispatch instead of keeping a stale path.
            if sending.is_none()
                && let Some((write, permit)) =
                    line.to_send_when(|_| reload.is_none() && !reload_requested)
            {
                let encoded = index.encode(&write.device, &write.key, &write.value);
                let mapping = TopologyPermit {
                    current: Arc::clone(&topology),
                    generation: topology.load(Ordering::Acquire),
                };
                let bridge = Arc::clone(&bridge);
                sending = Some(Box::pin(async move {
                    if !permit.wanted() {
                        return Err(moli_i18n::tr!("pilotes.ordres.non_envoye"));
                    }
                    let Some((path, body)) = encoded else {
                        return Err(moli_i18n::tr!("pilotes.hue.point_non_ecrivable"));
                    };
                    put(&bridge, &path, &body, &permit, &mapping).await
                }));
            }
            tokio::select! {
                command = ctx.next_command() => {
                    let Some(command) = command else { break Ok(()); };
                    if index.encode(&command.device.id, &command.key, &command.value).is_none() {
                        command.reply(Err(moli_i18n::tr!("pilotes.hue.point_non_ecrivable")));
                    } else {
                        let write = Write {
                            device: command.device.id.clone(), key: Arc::clone(&command.key),
                            value: command.value.clone(),
                        };
                        line.push(command, write);
                    }
                }
                answer = async { sending.as_mut().unwrap().await }, if sending.is_some() => {
                    sending = None;
                    if let Some(command) = line.sent() {
                        if command.abandoned() && let Err(error) = &answer {
                            ctx.media_publisher().tell("hue", error.clone());
                        }
                        command.reply(answer);
                    } else if let Err(error) = answer {
                        ctx.media_publisher().tell("hue", error);
                    }
                }
                batch = async { event_read.as_mut().unwrap().await }, if event_read.is_some() => {
                    event_read = None;
                    match batch? {
                        Batch::Data(events_state, payloads) => {
                            let mut changed = false;
                            for payload in payloads {
                                changed |= apply_events(ctx, &index, &payload);
                            }
                            if changed {
                                // Invalidate already-admitted, unsent futures
                                // immediately, including those waiting on IO.
                                topology.fetch_add(1, Ordering::AcqRel);
                                reload_requested = true;
                            }
                            #[cfg(test)]
                            if changed { super::bridge::tests::topology_applied(&bridge); }
                            event_read = Some(events(Arc::clone(&bridge), Some(events_state)));
                        }
                        Batch::Reload => {
                            topology.fetch_add(1, Ordering::AcqRel);
                            reload_requested = true;
                        }
                    }
                }
                loaded = async { reload.as_mut().unwrap().await }, if reload.is_some() => {
                    reload = None;
                    index = publish_resources(&loaded?, ctx)?;
                }
                () = due(wake) => {}
            }
        }
    }
    .await;
    line.close();
    result
}
