//! One bounded command FIFO, one send and one read, all owned by the run future.
use super::{
    Arc, BoxFuture, Config, DeviceId, DriverCtx, Ordering, POLL, POLL_BUSY, Printer, Printing,
    QUEUE, Response, Seen, Sent, Sink, Spool, Value, apply_status, device, job_words, mpsc, worker,
};
use moli_runtime::orders::OrderLine;
use tokio::time::{Instant, sleep_until};

const CAPACITY: usize = 4;

#[derive(Clone, Copy)]
enum Order {
    Identify,
    Cancel,
}

/// Also runs when the supervisor drops `run` directly on shutdown.
struct Running(Arc<Spool>);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.online.store(false, Ordering::Relaxed);
        self.0.epoch.fetch_add(1, Ordering::Relaxed);
    }
}

struct Reading {
    status: anyhow::Result<Response>,
    job: Option<(i32, String, anyhow::Result<Response>)>,
}

fn reading(printer: Arc<Printer>, current: Option<(i32, String)>) -> BoxFuture<'static, Reading> {
    Box::pin(async move {
        let status = printer.status().await;
        let job = match current {
            Some((id, name)) => Some((id, name, printer.job(id).await)),
            None => None,
        };
        Reading { status, job }
    })
}

async fn due(at: Option<std::time::Instant>) {
    match at {
        Some(at) => sleep_until(at.into()).await,
        None => std::future::pending().await,
    }
}

fn sent(ctx: &DriverCtx, id: &DeviceId, printing: &mut Printing, news: Sent) {
    let line = match news {
        Sent::Sending(name, behind) => {
            let line = if behind > 0 {
                moli_i18n::tr!("pilotes.ipp.envoi_encore", name = name, behind = behind)
            } else {
                moli_i18n::tr!("pilotes.ipp.envoi", name = name)
            };
            printing.sending = Some(name);
            line
        }
        Sent::Taken(name, job) => {
            printing.sending = None;
            printing.current = Some((job, name.clone()));
            moli_i18n::tr!(
                "pilotes.ipp.job_ligne",
                name = name,
                state = job_words(3, &[])
            )
        }
        Sent::Failed(name, error) => {
            printing.sending = None;
            moli_i18n::tr!("pilotes.ipp.job_echec", name = name, error = error)
        }
        Sent::CancelFailed(name, job, error) => {
            printing.sending = None;
            printing.current = Some((job, name.clone()));
            ctx.media_publisher().tell("ipp", error.clone());
            moli_i18n::tr!("pilotes.ipp.job_echec", name = name, error = error)
        }
        Sent::Dropped(name) => {
            printing.sending = None;
            moli_i18n::tr!(
                "pilotes.ipp.job_ligne",
                name = name,
                state = job_words(7, &[])
            )
        }
    };
    ctx.set_state(id, "job", Value::Text(line.into()));
}

fn apply_read(
    read: Reading,
    ctx: &DriverCtx,
    id: &DeviceId,
    seen: &mut Seen,
    spool: &Spool,
    printing: &mut Printing,
) {
    apply_status(read.status, ctx, id, seen, spool);
    if let Some((job, name, answer)) = read.job {
        // A read started before a cancellation/new document cannot replace it.
        if printing.current.as_ref().map(|(id, _)| *id) != Some(job) {
            return;
        }
        match answer {
            Ok(answer) => {
                let state = answer.int("job-state").unwrap_or(5);
                if printing.sending.is_none() {
                    let words = job_words(state, &answer.texts("job-state-reasons"));
                    ctx.set_state(
                        id,
                        "job",
                        Value::Text(
                            moli_i18n::tr!("pilotes.ipp.job_ligne", name = name, state = words)
                                .into(),
                        ),
                    );
                }
                if state >= 7 {
                    printing.current = None;
                }
            }
            Err(_) if seen.online == Some(true) => printing.current = None,
            Err(_) => {}
        }
    }
}

pub(super) async fn run(config: &Config, ctx: &mut DriverCtx) -> anyhow::Result<()> {
    run_inner(
        config,
        ctx,
        #[cfg(test)]
        None,
    )
    .await
}

#[allow(clippy::too_many_lines)]
pub(super) async fn run_inner(
    config: &Config,
    ctx: &mut DriverCtx,
    #[cfg(test)] pause: Option<Arc<super::order_tests::NewsPause>>,
) -> anyhow::Result<()> {
    let printer = Arc::new(Printer::new(config));
    let id = ctx.device_id(&config.host);
    ctx.upsert_device(device(ctx, &id, None, &[]));
    let spool = Arc::new(Spool::default());
    let _running = Running(Arc::clone(&spool));
    let (queue, queued) = mpsc::channel(QUEUE);
    let (news_tx, mut news) = mpsc::channel(16);
    // This future is polled beside commands, never spawned/detached. Dropping
    // run cancels its IO and drains its owned document queue immediately.
    let work = worker(
        Arc::clone(&printer),
        Arc::clone(&spool),
        queued,
        news_tx,
        #[cfg(test)]
        pause.clone(),
    );
    tokio::pin!(work);
    ctx.provide_printing(
        &id,
        Arc::new(Sink {
            queue,
            spool: Arc::clone(&spool),
        }),
    );
    ctx.ready();
    let mut seen = Seen::default();
    let mut printing = Printing::default();
    let mut next = Instant::now();
    let mut reads: Option<BoxFuture<'static, Reading>> = None;
    let mut sends: Option<BoxFuture<'static, Result<(), String>>> = None;
    let mut line = OrderLine::new(CAPACITY);
    let mut cancel_job = None;
    let mut cancelling = false;
    loop {
        let wake = line.due();
        if sends.is_none()
            && let Some((order, permit)) = line.to_send()
        {
            cancelling = matches!(order, Order::Cancel);
            cancel_job = None;
            // Worker and run are polled by this same future. Apply every
            // completed acceptance before deciding cancellation, then bump
            // the epoch without yielding. Worker reserves its news slot
            // before IO, so no parsed Taken can be stranded behind an await.
            if cancelling {
                while let Ok(update) = news.try_recv() {
                    sent(ctx, &id, &mut printing, update);
                }
            }
            let printer = Arc::clone(&printer);
            let spool = Arc::clone(&spool);
            let busy = printing.busy(&spool);
            let current = printing.current.as_ref().map(|(id, _)| *id);
            let cancellation = if !cancelling || !permit.wanted() {
                Err(moli_i18n::tr!("pilotes.ordres.non_envoye"))
            } else if !busy {
                Err(moli_i18n::tr!("pilotes.ipp.rien_en_cours"))
            } else if current.is_none() && !permit.begin_send() {
                Err(moli_i18n::tr!("pilotes.ordres.non_envoye"))
            } else {
                spool.epoch.fetch_add(1, Ordering::Relaxed);
                Ok(current)
            };
            if cancelling {
                cancel_job = current;
            }
            sends = Some(Box::pin(async move {
                match order {
                    Order::Identify => {
                        if !permit.wanted() {
                            return Err(moli_i18n::tr!("pilotes.ordres.non_envoye"));
                        }
                        printer.order(None, &permit).await
                    }
                    Order::Cancel => match cancellation? {
                        Some(job) => printer.order(Some(job), &permit).await,
                        None => Ok(()),
                    },
                }
            }));
        }
        tokio::select! {
            command = ctx.next_command() => {
                let Some(command) = command else { line.close(); return Ok(()) };
                match (&*command.key, &command.value) {
                    ("identify", Value::Bool(true)) => line.push(command, Order::Identify),
                    ("cancel", Value::Bool(true)) => line.push(command, Order::Cancel),
                    ("identify" | "cancel", Value::Bool(false)) => command.reply(Ok(())),
                    (key, _) => {
                        let error = moli_i18n::tr!("pilotes.ipp.lecture_seule", point = key);
                        command.reply(Err(error));
                    }
                }
            }
            result = async { sends.as_mut().unwrap().await }, if sends.is_some() => {
                sends = None;
                if cancelling && result.is_ok() {
                    if printing.current.as_ref().map(|(id, _)| *id) == cancel_job {
                        printing.current = None;
                    }
                    ctx.set_state(&id, "job", Value::Text(moli_i18n::tr!("pilotes.ipp.impression_annulee").into()));
                }
                if let Some(command) = line.sent() {
                    if command.abandoned() && let Err(error) = &result {
                        ctx.media_publisher().tell("ipp", error.clone());
                    }
                    command.reply(result);
                } else if let Err(error) = result {
                    ctx.media_publisher().tell("ipp", error);
                }
                if reads.is_none() { next = Instant::now(); }
            }
            read = async { reads.as_mut().unwrap().await }, if reads.is_some() => {
                reads = None;
                apply_read(read, ctx, &id, &mut seen, &spool, &mut printing);
                next = Instant::now() + if printing.busy(&spool) { POLL_BUSY } else { POLL };
            }
            Some(update) = news.recv(), if {
                #[cfg(test)]
                { pause.as_ref().is_none_or(|p| p.released.load(Ordering::SeqCst)) }
                #[cfg(not(test))]
                { true }
            } => {
                sent(ctx, &id, &mut printing, update);
                if reads.is_none() { next = Instant::now() + POLL_BUSY; }
            }
            () = sleep_until(next), if reads.is_none() => {
                reads = Some(reading(Arc::clone(&printer), printing.current.clone()));
            }
            () = due(wake) => {}
            () = &mut work => { line.close(); return Ok(()); }
        }
    }
}
