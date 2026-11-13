//! Owned native writer: one local business credit, including a retained result.
//! The upstream Hub queue is separate. There is no command RPC acknowledgement.
use std::sync::Arc;
use std::time::Instant;

use moli_runtime::orders::{MIN_LEFT, REPLY_MARGIN};
use moli_runtime::{CommandRequest, DriverCtx, SendPermit};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;

use crate::{api, frame};

/// Existing native inbox budget, also bounding queued technical output. The
/// writer has at most one additional active frame; business occupies one credit.
const MESSAGES: usize = 64;
struct Message {
    kind: u16,
    payload: Vec<u8>,
    business: Option<Business>,
}
struct Business {
    permit: SendPermit,
    progress: Arc<frame::Progress>,
    done: oneshot::Sender<Result<(), String>>,
}
/// Technical messages enqueue without waiting for the socket. Saturation closes
/// the session instead of accumulating blocked producers or losing a frame.
pub(crate) struct Outbox(mpsc::Sender<Message>);
impl Outbox {
    pub(crate) fn send<'a>(
        &'a mut self,
        kind: u16,
        payload: &'a [u8],
    ) -> impl std::future::Future<Output = anyhow::Result<()>> + 'a {
        // Preserve async call semantics: no enqueue/allocation until first poll.
        // Re-polling a completed future must never enqueue the message twice.
        let mut pending = Some((kind, payload));
        std::future::poll_fn(move |_| {
            let (kind, payload) = pending
                .take()
                .expect("native send future already completed");
            std::task::Poll::Ready(self.enqueue(kind, payload))
        })
    }

    fn enqueue(&mut self, kind: u16, payload: &[u8]) -> anyhow::Result<()> {
        if payload.len() > frame::MAX_DATA - 20 {
            anyhow::bail!("message too long");
        }
        self.0
            .try_send(Message {
                kind,
                payload: payload.to_vec(),
                business: None,
            })
            .map_err(|_| anyhow::anyhow!("native output unavailable or full"))
    }
}

pub(crate) struct Writer {
    task: JoinSet<Result<(), String>>,
}
impl Writer {
    pub(crate) fn start(mut wire: crate::WireOutbox) -> (Outbox, Self) {
        let (send, mut receive) = mpsc::channel::<Message>(MESSAGES);
        let mut task = JoinSet::new();
        task.spawn(async move {
            while let Some(message) = receive.recv().await {
                let result = if let Some(business) = message.business {
                    let permit = &business.permit;
                    let allowed = || {
                        if Instant::now() >= permit.deadline() {
                            return false;
                        }
                        if business.progress.bytes() > 0 {
                            return true;
                        }
                        Instant::now() + MIN_LEFT < permit.deadline()
                            && permit.begin_send()
                            && Instant::now() + MIN_LEFT < permit.deadline()
                    };
                    let result = tokio::time::timeout_at(
                        permit.deadline().into(),
                        wire.send_if(message.kind, &message.payload, allowed, &business.progress),
                    )
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r.map_err(|e| format!("{e:#}")));
                    let _ = business.done.send(result.clone());
                    result
                } else {
                    // Reuse the existing transport/initialisation bound, never a
                    // new business TTL. A cancelled sealed frame retires wire.
                    tokio::time::timeout(
                        frame::HANDSHAKE_LIMIT,
                        wire.send(message.kind, &message.payload),
                    )
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r.map_err(|e| format!("{e:#}")))
                };
                result?;
            }
            Ok(())
        });
        (Outbox(send), Self { task })
    }
    pub(crate) async fn ended(&mut self) -> anyhow::Result<()> {
        match self.task.join_next().await {
            Some(Ok(Ok(()))) => anyhow::bail!("native writer closed"),
            Some(Ok(Err(error))) => anyhow::bail!(error),
            Some(Err(error)) => anyhow::bail!("native writer failed: {error}"),
            None => std::future::pending().await,
        }
    }
    pub(crate) async fn close(&mut self) -> anyhow::Result<()> {
        self.task.abort_all();
        while let Some(joined) = self.task.join_next().await {
            match joined {
                Ok(_) => {
                    #[cfg(test)]
                    eprintln!("ESPHOME-CHILD writer Complete");
                }
                Err(e) if e.is_cancelled() => {
                    #[cfg(test)]
                    eprintln!("ESPHOME-CHILD writer CancelledExpected");
                }
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }
}

struct Active {
    command: Option<Box<CommandRequest>>,
    by: Instant,
    progress: Arc<frame::Progress>,
    done: oneshot::Receiver<Result<(), String>>,
}
/// At most one native command admitted. No additional private waiting queue or
/// speculative confirmation watcher: media states have no request correlation.
#[derive(Default)]
pub(crate) struct Orders {
    active: Option<Active>,
}
impl Orders {
    pub(crate) fn admit(
        &mut self,
        ctx: &DriverCtx,
        tx: &mut Outbox,
        command: CommandRequest,
        prepare: impl FnOnce(&CommandRequest) -> Result<Vec<u8>, String>,
    ) {
        self.tick(ctx);
        if self.active.is_some() {
            command.reply(Err(moli_i18n::tr!("pilotes.ordres.trop")));
            return;
        }
        let by = command
            .deadline
            .checked_sub(REPLY_MARGIN)
            .unwrap_or(command.deadline);
        let permit = command.send_permit(by);
        if Instant::now() + MIN_LEFT >= by || !permit.wanted() {
            command.reply(Err(moli_i18n::tr!("pilotes.ordres.non_envoye")));
            return;
        }
        let payload = match prepare(&command) {
            Ok(p) => p,
            Err(error) => {
                command.reply(Err(error));
                return;
            }
        };
        if payload.len() > frame::MAX_DATA - 20 {
            command.reply(Err(moli_i18n::tr!("pilotes.ordres.non_envoye")));
            return;
        }
        let progress = Arc::new(frame::Progress::default());
        let (done, result) = oneshot::channel();
        let message = Message {
            kind: api::MEDIA_PLAYER_COMMAND,
            payload,
            business: Some(Business {
                permit,
                progress: Arc::clone(&progress),
                done,
            }),
        };
        if tx.0.try_send(message).is_err() {
            command.reply(Err(moli_i18n::tr!("pilotes.ordres.non_envoye")));
            return;
        }
        self.active = Some(Active {
            command: Some(Box::new(command)),
            by,
            progress,
            done: result,
        });
    }
    /// Retire the epoch at R without consuming the request from a nonterminal
    /// progress snapshot. The common writer abort/join will stabilise it.
    pub(crate) fn must_retire(&self) -> bool {
        self.active.as_ref().is_some_and(|active| {
            active.command.is_some() && Instant::now() >= active.by && !active.timely_full()
        })
    }
    pub(crate) fn response_deadline(&self) -> Option<Instant> {
        self.active
            .as_ref()
            .and_then(|active| active.command.as_ref().map(|command| command.deadline))
    }

    #[cfg(test)]
    pub(crate) fn test_ownership(&self) -> (bool, bool) {
        (
            self.active.is_some(),
            self.active
                .as_ref()
                .is_some_and(|active| active.command.is_some()),
        )
    }

    pub(crate) fn next_check(&self) -> Option<tokio::time::Instant> {
        // Poll progress only while a credit exists. No idle 50Hz wakeup.
        self.active.as_ref().map(|active| {
            let soon = Instant::now() + std::time::Duration::from_millis(20);
            if active.command.is_some() {
                soon.min(active.by).into()
            } else {
                soon.into()
            }
        })
    }
    pub(crate) fn tick(&mut self, ctx: &DriverCtx) {
        let Some(active) = &mut self.active else {
            return;
        };
        let done = match active.done.try_recv() {
            Ok(result) => Some(result),
            Err(oneshot::error::TryRecvError::Closed) => Some(Err("writer closed".into())),
            Err(oneshot::error::TryRecvError::Empty) => None,
        };
        // Actual completion timestamp was recorded in poll_write, not after an
        // async event/flush. Retain the credit until the writer is harvested.
        // A deadline is not a terminal witness: inner poll_write may already
        // have handed bytes over while this task still sees an old counter.
        if active.timely_full() || done.is_some() {
            let result = active.result();
            if let Some(command) = active.command.take() {
                Self::reply(ctx, *command, result);
            } else if done.as_ref().is_some_and(Result::is_err) {
                ctx.media_publisher()
                    .tell("esphome", moli_i18n::tr!("pilotes.ordres.liaison_perdue"));
            }
        }
        if done.is_some() {
            self.active = None;
        }
    }
    fn reply(ctx: &DriverCtx, command: CommandRequest, result: Result<(), String>) {
        if command.abandoned()
            && let Err(error) = &result
        {
            ctx.media_publisher().tell("esphome", error.clone());
        }
        // A complete write remains acquired/journalled even if the caller left.
        command.reply(result);
    }
    /// Call only after the owned writer was collected, including abort/error.
    pub(crate) fn close_after_writer_collected(&mut self, ctx: &DriverCtx) {
        if let Some(mut active) = self.active.take() {
            let result = active.result();
            if let Some(command) = active.command.take() {
                Self::reply(ctx, *command, result);
            }
        }
    }
}
impl Active {
    fn timely_full(&self) -> bool {
        self.progress.completed().is_some_and(|at| at <= self.by)
    }
    /// Caller has a terminal job witness or a timely Full. Never use an
    /// uncollected zero snapshot just because the response time was reached.
    fn result(&self) -> Result<(), String> {
        if self.timely_full() {
            Ok(())
        } else if self.progress.bytes() == 0 {
            Err(moli_i18n::tr!("pilotes.ordres.non_envoye"))
        } else {
            Err(moli_i18n::tr!("pilotes.ordres.sans_reponse"))
        }
    }
}
