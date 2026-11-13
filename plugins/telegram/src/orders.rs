//! One owned recipient traversal. Admission stays live while HTTP waits.
use super::{Api, CallError, Config, TIMEOUT, call, device, message, token_ok};
use moli_core::Value;
use moli_runtime::{
    BoxFuture, CommandRequest, DriverCtx, MediaPublisher, SendPermit, orders::OrderLine,
};
use serde_json::json;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

const CAPACITY: usize = 4;

struct Order {
    text: String,
    deadline: Instant,
}

struct Progress {
    accepted: usize,
    total: usize,
    handed: bool,
    pending: bool,
    error: Option<CallError>,
}
impl Progress {
    fn issue(&self) -> Result<(), String> {
        if self.accepted == self.total {
            return Ok(());
        }
        let cause = if self.pending {
            CallError::Unknown
        } else {
            self.error.unwrap_or(CallError::BeforeSend)
        };
        if self.accepted == 0 && !self.handed {
            return Err(cause.description());
        }
        Err(moli_i18n::tr!(
            "pilotes.telegram.partiel",
            accepted = self.accepted,
            total = self.total,
            detail = cause.description()
        ))
    }
}

struct Active {
    future: BoxFuture<'static, Result<(), String>>,
    progress: Arc<Mutex<Progress>>,
    permit: SendPermit,
}

enum Bootstrap {
    Ready { token: String, bot: String },
    Waiting(String),
}

async fn bootstrap(config: &Config, api: &Api) -> anyhow::Result<Bootstrap> {
    let token = api.token(config).await;
    if !token_ok(&token) {
        return Ok(Bootstrap::Waiting(moli_i18n::tr!(
            "pilotes.telegram.pas_de_jeton"
        )));
    }
    let me = match call(api, &token, "getMe", &json!({}), TIMEOUT, || true).await {
        Ok(me) => me,
        Err(
            e @ CallError::Refused {
                status: 401 | 404, ..
            },
        ) => {
            return Ok(Bootstrap::Waiting(moli_i18n::tr!(
                "pilotes.telegram.jeton_refuse",
                error = e.description()
            )));
        }
        Err(error) => return Err(anyhow::anyhow!(error.description())),
    };
    Ok(Bootstrap::Ready {
        token,
        bot: me["username"].as_str().unwrap_or("bot").to_owned(),
    })
}

async fn next(ctx: &mut DriverCtx, api: &Api) -> Option<CommandRequest> {
    #[cfg(not(test))]
    {
        let _ = api;
        ctx.next_command().await
    }
    #[cfg(test)]
    {
        tokio::select! {
            biased;
            () = api.wire.as_ref().expect("synthetic owner required").stop.notified() => None,
            command = ctx.next_command() => command,
        }
    }
}

fn received(api: &Api, command: &CommandRequest) {
    #[cfg(test)]
    api.wire
        .as_ref()
        .expect("synthetic owner required")
        .admit(command);
    #[cfg(not(test))]
    {
        let _ = (api, command);
    }
}

async fn initialize(
    config: &Config,
    ctx: &mut DriverCtx,
    api: &Api,
) -> anyhow::Result<Option<String>> {
    let boot = bootstrap(config, api);
    tokio::pin!(boot);
    let result = loop {
        tokio::select! {
            biased;
            command = next(ctx, api) => {
                let Some(command) = command else { return Ok(None) };
                received(api, &command);
                command.reply(Err(moli_i18n::tr!("pilotes.telegram.initialisation")));
            }
            result = &mut boot => break result?,
        }
    };
    match result {
        Bootstrap::Ready { token, bot } => {
            let model = device(ctx, &bot);
            let id = model.id.clone();
            ctx.upsert_device(model);
            ctx.set_availability(&id, true);
            ctx.ready();
            #[cfg(test)]
            api.wire
                .as_ref()
                .expect("synthetic owner required")
                .ready
                .store(true, Ordering::Release);
            tracing::info!(instance = %ctx.instance(), bot, chats = config.chats.len(), "telegram ready");
            Ok(Some(token))
        }
        Bootstrap::Waiting(reason) => {
            ctx.wait_for(reason);
            while let Some(command) = next(ctx, api).await {
                received(api, &command);
                command.reply(Err(moli_i18n::tr!("pilotes.telegram.initialisation")));
            }
            Ok(None)
        }
    }
}

async fn traverse(
    api: Api,
    token: String,
    chats: Vec<i64>,
    order: Order,
    permit: SendPermit,
    progress: Arc<Mutex<Progress>>,
    closing: Arc<AtomicBool>,
) -> Result<(), String> {
    for chat in chats {
        if closing.load(Ordering::Acquire) || !permit.wanted() {
            break;
        }
        let body = json!({"chat_id": chat, "text": order.text, "disable_web_page_preview": true});
        let allowed = || {
            if closing.load(Ordering::Acquire) || !permit.begin_send() {
                return false;
            }
            let mut state = progress
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            state.handed = true;
            state.pending = true;
            true
        };
        let limit = TIMEOUT.min(order.deadline.saturating_duration_since(Instant::now()));
        let exchange = call(&api, &token, "sendMessage", &body, limit, allowed);
        let result =
            tokio::time::timeout_at(tokio::time::Instant::from_std(order.deadline), exchange)
                .await
                .unwrap_or_else(|_| {
                    let state = progress
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    Err(if state.pending {
                        CallError::Unknown
                    } else {
                        CallError::BeforeSend
                    })
                });
        let mut state = progress
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.pending = false;
        match result {
            Ok(_) => {
                state.accepted += 1;
                state.error = None;
            }
            Err(error) => {
                state.error = Some(error);
                break;
            }
        }
    }
    progress
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .issue()
}

impl Active {
    fn new(
        api: &Api,
        token: &str,
        chats: &[i64],
        order: Order,
        permit: SendPermit,
        closing: &Arc<AtomicBool>,
    ) -> Self {
        let progress = Arc::new(Mutex::new(Progress {
            accepted: 0,
            total: chats.len(),
            handed: false,
            pending: false,
            error: None,
        }));
        let future = Box::pin(traverse(
            api.clone(),
            token.to_owned(),
            chats.to_vec(),
            order,
            permit.clone(),
            Arc::clone(&progress),
            Arc::clone(closing),
        ));
        Self {
            future,
            progress,
            permit,
        }
    }
    fn issue(&self) -> Result<(), String> {
        self.progress
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .issue()
    }
}

fn respond(command: CommandRequest, result: Result<(), String>, publisher: &MediaPublisher) {
    if command.abandoned()
        && let Err(error) = &result
    {
        publisher.tell("telegram", error.clone());
    }
    command.reply(result);
}

fn completed(line: &mut OrderLine<Order>, result: Result<(), String>, publisher: &MediaPublisher) {
    if let Some(command) = line.sent() {
        respond(command, result, publisher);
    } else {
        publisher.tell(
            "telegram",
            result
                .err()
                .unwrap_or_else(|| moli_i18n::tr!("pilotes.telegram.accepte_tard")),
        );
    }
}

fn expire_active(
    line: &mut OrderLine<Order>,
    active: &mut Option<Active>,
    publisher: &MediaPublisher,
) {
    if let Some(work) = active.as_ref()
        && Instant::now() >= work.permit.deadline()
        && line.sending()
    {
        if let Some(command) = line.sent() {
            respond(command, work.issue(), publisher);
        }
        if !work.permit.emitted() {
            *active = None;
        }
    }
}

fn admit(line: &mut OrderLine<Order>, active: Option<&Active>, command: CommandRequest) {
    if line.len() + usize::from(active.is_some() && !line.sending()) >= CAPACITY {
        command.reply(Err(moli_i18n::tr!("pilotes.ordres.trop")));
        return;
    }
    let text = match (&*command.key, &command.value) {
        ("notify", Value::Text(text)) => {
            message(text).ok_or_else(|| moli_i18n::tr!("pilotes.telegram.message_vide"))
        }
        ("notify", _) => Err(moli_i18n::tr!("pilotes.telegram.message_texte")),
        _ => Err(moli_i18n::tr!(
            "pilotes.telegram.ne_s_ecrit_pas",
            point = command.key
        )),
    };
    match text {
        Ok(text) => {
            let deadline = command.deadline;
            line.push(command, Order { text, deadline });
        }
        Err(error) => command.reply(Err(error)),
    }
}

async fn result(active: &mut Option<Active>) -> Result<(), String> {
    match active {
        Some(work) => work.future.as_mut().await,
        None => std::future::pending().await,
    }
}

pub(super) async fn run(config: &Config, ctx: &mut DriverCtx, api: &Api) -> anyhow::Result<()> {
    let Some(token) = initialize(config, ctx, api).await? else {
        return Ok(());
    };
    let publisher = ctx.media_publisher();
    let closing = Arc::new(AtomicBool::new(false));
    let mut line = OrderLine::new(CAPACITY);
    let mut active = None;
    loop {
        expire_active(&mut line, &mut active, &publisher);
        let wake = line
            .due()
            .unwrap_or_else(|| Instant::now() + Duration::from_secs(60));
        if active.is_none()
            && let Some((order, permit)) = line.to_send()
        {
            active = Some(Active::new(
                api,
                &token,
                &config.chats,
                order,
                permit,
                &closing,
            ));
        }
        tokio::select! {
            biased;
            command = next(ctx, api) => {
                let Some(command) = command else { break };
                received(api, &command);
                admit(&mut line, active.as_ref(), command);
            }
            answer = result(&mut active) => {
                completed(&mut line, answer, &publisher);
                active = None;
            }
            () = tokio::time::sleep_until(tokio::time::Instant::from_std(wake)) => {}
        }
    }
    closing.store(true, Ordering::Release);
    let command = line.sent();
    line.close();
    if let Some(mut work) = active {
        let answer = if work.permit.emitted() {
            work.future.as_mut().await
        } else {
            work.issue()
        };
        if let Some(command) = command {
            respond(command, answer, &publisher);
        } else if let Err(error) = answer {
            publisher.tell("telegram", error);
        }
    }
    Ok(())
}
