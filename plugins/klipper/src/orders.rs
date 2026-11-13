//! One bounded FIFO and at most two owned IO futures; no detached command task.
use super::{
    ACTIVE, Api, BoxFuture, Config, Discovery, DriverCtx, IDLE, Instant, Printer, RETRY, Reading,
    declare, discover, model, poll,
};
use moli_runtime::orders::OrderLine;
use std::sync::{Arc, Mutex};
use tokio::time::sleep_until;

const CAPACITY: usize = 4;

enum Read {
    Discovery(Discovery),
    Values(Reading),
}

fn reading(
    api: Api,
    config: Config,
    printer: Option<Printer>,
) -> BoxFuture<'static, anyhow::Result<Read>> {
    Box::pin(async move {
        match printer {
            Some(printer) => poll(&api, printer).await.map(Read::Values),
            None => discover(&api, &config).await.map(Read::Discovery),
        }
    })
}

async fn due(at: Option<std::time::Instant>) {
    match at {
        Some(at) => sleep_until(at.into()).await,
        None => std::future::pending().await,
    }
}

pub(super) async fn run(config: &Config, ctx: &mut DriverCtx) -> anyhow::Result<()> {
    let api = Api {
        host: config.host.clone(),
        port: config.port,
    };
    let thumb = Arc::new(Mutex::new(None));
    let mut printer: Option<Printer> = None;
    let mut online: Option<bool> = None;
    let mut next = Instant::now();
    let mut reads: Option<BoxFuture<'static, anyhow::Result<Read>>> = None;
    let mut sends: Option<BoxFuture<'static, Result<(), String>>> = None;
    let mut line: OrderLine<String> = OrderLine::new(CAPACITY);
    loop {
        let wake = line.due();
        if sends.is_none()
            && let Some((path, permit)) = line.to_send()
        {
            let api = api.clone();
            sends = Some(Box::pin(async move { api.command(&path, &permit).await }));
        }
        tokio::select! {
            command = ctx.next_command() => {
                if let Some(command) = command {
                    let order = printer.as_ref().ok_or_else(|| moli_i18n::tr!("pilotes.moonraker.pas_encore_repondu"))
                        .and_then(|printer| model::order(&printer.shape, &command.key, &command.value));
                    match order { Ok(path) => line.push(command, path), Err(error) => command.reply(Err(error)) }
                } else {
                    // Closing the line revokes unsent work. Dropping the two owned
                    // futures cancels their IO; there are no driver child tasks to join.
                    line.close();
                    return Ok(());
                }
            },
            result = async { sends.as_mut().unwrap().await }, if sends.is_some() => {
                sends = None;
                if let Some(command) = line.sent() {
                    command.reply(result);
                } else if let Err(error) = result {
                    ctx.media_publisher().tell("moonraker", error);
                }
                next = Instant::now();
            },
            result = async { reads.as_mut().unwrap().await }, if reads.is_some() => {
                reads = None;
                match result {
                    Ok(Read::Discovery(found)) => {
                        printer = Some(declare(found, config, ctx, &thumb));
                        ctx.ready();
                        next = Instant::now();
                    }
                    Ok(Read::Values(read)) => {
                        if online != Some(true) {
                            ctx.set_availability(&read.printer.id, true);
                            online = Some(true);
                        }
                        for (key, value) in read.values {
                            ctx.set_state(&read.printer.id, &key, value);
                        }
                        if let Ok(mut path) = thumb.lock() {
                            *path = read.printer.job.as_ref().and_then(|job| job.thumbnail.clone());
                        }
                        next = Instant::now() + if read.active { ACTIVE } else { IDLE };
                        printer = Some(read.printer);
                    }
                    Err(error) => {
                        if let Some(printer) = &printer {
                            if online != Some(false) {
                                ctx.set_availability(&printer.id, false);
                                online = Some(false);
                            }
                            tracing::info!(error = %error.root_cause(), "printer unreachable");
                        } else {
                            ctx.wait_for(moli_i18n::tr!("pilotes.moonraker.injoignable", cause = error.root_cause()));
                        }
                        next = Instant::now() + RETRY;
                    }
                }
            },
            () = sleep_until(next), if reads.is_none() => {
                reads = Some(reading(api.clone(), config.clone(), printer.clone()));
            },
            () = due(wake) => {}
        }
    }
}
