//! Contiguous source batches, with immediate revocation on both transports.
use crate::{
    ModuleContext, ModuleLink,
    wire::{Frame, topic},
};
use anyhow::{Result, ensure};
use moli_courtier::Message;
use std::{collections::VecDeque, time::Duration};
use tokio_util::sync::CancellationToken;

pub(super) async fn recv(link: &mut ModuleLink, inbox: &mut VecDeque<Message>) -> Result<Message> {
    if let Some(packet) = inbox.pop_front() {
        return Ok(packet);
    }
    link.recv().await
}

fn buffer(
    packet: Message,
    modules: &mut [ModuleContext],
    inbox: &mut VecDeque<Message>,
) -> Result<()> {
    if let Some(target) = packet.topic.strip_prefix("moli/v1/control/") {
        let frame = Frame::decode(&packet.body)?;
        if let Frame::Cancel {
            module, generation, ..
        } = &frame
        {
            ensure!(module == target, "foreign cancellation topic");
            if let Some(context) = modules
                .iter_mut()
                .find(|context| context.spec.id == *module && context.generation == *generation)
            {
                // Revokes active sends AND commands received during this batch
                // which the actor has not prepared yet. No await before fencing.
                context.prepare(frame)?;
            }
        }
    }
    ensure!(inbox.len() < 64, "source batch ingress bound");
    inbox.push_back(packet);
    Ok(())
}

async fn drain_ready(
    link: &mut ModuleLink,
    modules: &mut [ModuleContext],
    inbox: &mut VecDeque<Message>,
) -> Result<()> {
    if let ModuleLink::Tcp { pending, .. } = link {
        while let Some(packet) = pending.pop_front() {
            buffer(packet, modules, inbox)?;
        }
        return Ok(());
    }
    loop {
        tokio::select! { biased;
            packet = link.recv() => buffer(packet?, modules, inbox)?,
            () = std::future::ready(()) => return Ok(()),
        }
    }
}

/// Only source/state frames use this bounded wait; commands are never retried.
pub(super) async fn emit(
    link: &mut ModuleLink,
    module: &str,
    frames: Vec<Frame>,
    stop: &CancellationToken,
    modules: &mut [ModuleContext],
    inbox: &mut VecDeque<Message>,
) -> Result<()> {
    for frame in frames {
        let bytes = frame.encode()?;
        let due = tokio::time::Instant::now() + Duration::from_secs(2);
        loop {
            drain_ready(link, modules, inbox).await?;
            match link.publish(&topic("in", module), &bytes) {
                Ok(()) => break,
                Err(error) if tokio::time::Instant::now() >= due => return Err(error),
                Err(_) => tokio::select! { biased;
                    () = stop.cancelled() => anyhow::bail!("source stopped"),
                    packet = link.recv() => buffer(packet?,modules,inbox)?,
                    () = tokio::time::sleep(Duration::from_millis(1)) => {},
                },
            }
        }
        if let ModuleLink::Tcp { events, .. } = link {
            tokio::select! {
                () = stop.cancelled() => anyhow::bail!("source stopped"),
                result = tokio::time::timeout_at(due, async {
                    loop {
                        match events.poll().await? {
                            rumqttc::Event::Outgoing(rumqttc::Outgoing::Publish(_)) => return Ok::<_,anyhow::Error>(()),
                            rumqttc::Event::Incoming(rumqttc::Packet::Publish(packet)) => {
                                ensure!(!packet.retain && !packet.dup && packet.payload.len() <= 4096, "invalid source batch packet");
                                buffer(Message {topic:packet.topic,body:packet.payload.to_vec()}, modules, inbox)?;
                            }
                            _ => {},
                        }
                    }
                }) => result??,
            }
        }
        // Local enqueue can remain ready for a whole batch. Give the Hub and
        // its revocation producer a chance to run before polling controls again.
        tokio::task::yield_now().await;
    }
    // Include a ready cancellation queued behind the last outgoing packet.
    drain_ready(link, modules, inbox).await
}

#[cfg(test)]
#[path = "egress_tests.rs"]
mod tests;
