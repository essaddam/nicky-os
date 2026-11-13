//! Telegram, straight to the Bot API: Moli writes to the household itself,
//! no relay in between (no n8n, nothing else to keep alive).
//!
//! One device, « Telegram », whose `notify` point sends its text to the
//! configured chats: a command like any other, so it is journaled, guarded
//! and usable by automations (the « Telegram » channel) and by Moli.
//!
//! The bot's token lives in a secrets manager, never in `moli.toml`: the
//! container's start script hands it over in a tmpfs file (`token_file`). A
//! person writes `/start` to the bot once: Telegram lets a bot answer people
//! only after they spoke to it first.

use std::path::PathBuf;
use std::time::Duration;

use http::{Method, Request};
use http_body_util::Full;
use moli_core::{Access, Device, Kind, PointSpec, Semantic};
use moli_runtime::{BoxFuture, Driver, DriverCtx};
use serde::Deserialize;
use serde_json::Value as Json;

#[cfg(not(test))]
const HOST: &str = "api.telegram.org";
/// Telegram's limit is 4096 characters; a little room for the cut mark.
const MAX_TEXT: usize = 4000;
const TIMEOUT: Duration = Duration::from_secs(15);
const MAX_ANSWER: usize = 64 * 1024;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Where the token is (a tmpfs file written by the start script from the vault).
    #[serde(default = "default_token_file")]
    pub token_file: PathBuf,
    /// The chats messages go to (a person's chat id is their user id).
    pub chats: Vec<i64>,
}

fn default_token_file() -> PathBuf {
    PathBuf::from("/run/secrets/telegram.token")
}

#[derive(Debug)]
pub struct Telegram {
    config: Config,
}

impl Telegram {
    pub fn new(config: Config) -> anyhow::Result<Self> {
        anyhow::ensure!(
            !config.chats.is_empty(),
            "chats: at least one chat id (a person's user id)"
        );
        anyhow::ensure!(config.chats.len() <= 10, "chats: 10 at most");
        Ok(Self { config })
    }
}

impl Driver for Telegram {
    fn kind(&self) -> &'static str {
        "telegram"
    }

    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(run(&self.config, ctx))
    }
}

/// Owned endpoint; tests must provide their private wire before any I/O.
#[derive(Clone, Default)]
struct Api {
    #[cfg(test)]
    wire: Option<std::sync::Arc<order_tests::Wire>>,
}

impl Api {
    async fn token(&self, config: &Config) -> String {
        #[cfg(test)]
        {
            let _ = config;
            self.wire
                .as_ref()
                .expect("synthetic owner required")
                .token()
                .await
        }
        #[cfg(not(test))]
        {
            tokio::fs::read_to_string(&config.token_file)
                .await
                .unwrap_or_default()
                .trim()
                .to_owned()
        }
    }

    async fn exchange(
        &self,
        method: &str,
        request: Request<Full<moli_net::Body>>,
        limit: Duration,
        allowed: impl Fn() -> bool + Send + Sync,
    ) -> Result<(http::StatusCode, moli_net::Body), CallError> {
        #[cfg(test)]
        {
            let wire = self.wire.as_ref().expect("synthetic owner required");
            let active = wire.before_call(method).await;
            let result = moli_net::web_once_guarded(
                "127.0.0.1",
                wire.port,
                false,
                request,
                limit,
                MAX_ANSWER,
                allowed,
            )
            .await;
            wire.after_call(method).await;
            drop(active);
            result
                .map(|(status, _, body)| (status, body))
                .map_err(transport_error)
        }
        #[cfg(not(test))]
        {
            let _ = method;
            moli_net::web_once_guarded(HOST, 443, true, request, limit, MAX_ANSWER, allowed)
                .await
                .map(|(status, _, body)| (status, body))
                .map_err(transport_error)
        }
    }
}

fn transport_error(error: moli_net::OnceError) -> CallError {
    match error {
        moli_net::OnceError::BeforeSend => CallError::BeforeSend,
        moli_net::OnceError::AfterSend => CallError::Unknown,
    }
}

/// `123456:ABC-def_…`: what BotFather hands out.
fn token_ok(token: &str) -> bool {
    let Some((id, secret)) = token.split_once(':') else {
        return false;
    };
    !id.is_empty()
        && id.bytes().all(|b| b.is_ascii_digit())
        && secret.len() >= 30
        && secret
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The text Telegram gets: trimmed, never longer than it accepts.
fn message(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if text.chars().count() <= MAX_TEXT {
        return Some(text.to_owned());
    }
    let mut cut: String = text.chars().take(MAX_TEXT).collect();
    cut.push('…');
    Some(cut)
}

#[derive(Clone, Copy, Debug)]
enum CallError {
    BeforeSend,
    Unknown,
    NonJson(u16),
    Refused { status: u16, start: bool },
}

impl CallError {
    fn description(self) -> String {
        match self {
            Self::BeforeSend => moli_i18n::tr!("pilotes.telegram.non_envoye"),
            Self::Unknown => moli_i18n::tr!("pilotes.telegram.non_confirme"),
            Self::NonJson(status) => moli_i18n::tr!("pilotes.telegram.sans_json", status = status),
            Self::Refused { status, start } => {
                let mut text = moli_i18n::tr!("pilotes.telegram.refus_sans_echo", status = status);
                if start {
                    text.push_str(&moli_i18n::tr!("pilotes.telegram.ecrire_start"));
                }
                text
            }
        }
    }
}

fn request(
    token: &str,
    method: &str,
    body: &Json,
) -> Result<Request<Full<moli_net::Body>>, CallError> {
    Request::builder()
        .method(Method::POST)
        .uri(format!("/bot{token}/{method}"))
        .header("content-type", "application/json")
        .body(Full::new(moli_net::Body::from(body.to_string())))
        .map_err(|_| CallError::BeforeSend)
}

async fn call(
    api: &Api,
    token: &str,
    method: &str,
    body: &Json,
    limit: Duration,
    allowed: impl Fn() -> bool + Send + Sync,
) -> Result<Json, CallError> {
    let (status, bytes) = api
        .exchange(method, request(token, method, body)?, limit, allowed)
        .await?;
    let answer: Json =
        serde_json::from_slice(&bytes).map_err(|_| CallError::NonJson(status.as_u16()))?;
    if answer["ok"].as_bool() == Some(true) {
        return Ok(answer["result"].clone());
    }
    let why = answer["description"].as_str().unwrap_or("");
    Err(CallError::Refused {
        status: status.as_u16(),
        start: why.contains("chat not found") || why.contains("can't initiate"),
    })
}

async fn run(config: &Config, ctx: &mut DriverCtx) -> anyhow::Result<()> {
    run_at(config, ctx, &Api::default()).await
}

#[cfg(test)]
async fn run_fixture(
    config: &Config,
    ctx: &mut DriverCtx,
    wire: std::sync::Arc<order_tests::Wire>,
) -> anyhow::Result<()> {
    let api = Api {
        wire: Some(std::sync::Arc::clone(&wire)),
    };
    let result = run_at(config, ctx, &api).await;
    wire.returned_ok
        .store(result.is_ok(), std::sync::atomic::Ordering::Release);
    wire.returned
        .store(true, std::sync::atomic::Ordering::Release);
    result
}

async fn run_at(config: &Config, ctx: &mut DriverCtx, api: &Api) -> anyhow::Result<()> {
    orders::run(config, ctx, api).await
}

fn device(ctx: &DriverCtx, bot: &str) -> Device {
    let id = ctx.device_id("bot");
    Device {
        id: id.clone(),
        instance: ctx.instance().clone(),
        native_name: "Telegram".into(),
        manufacturer: Some("Telegram".into()),
        model: Some(format!("@{bot}").into()),
        description: Some(moli_i18n::tr!("pilotes.telegram.description").into()),
        native_room: None,
        members: Vec::new(),
        points: vec![PointSpec {
            key: "notify".into(),
            label: moli_i18n::tr!("pilotes.telegram.envoyer").into(),
            kind: Kind::Text,
            access: Access {
                read: false,
                write: true,
            },
            unit: None,
            semantic: Semantic::Other,
        }],
    }
}

mod orders;

#[cfg(test)]
mod order_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_look_like_botfathers() {
        assert!(token_ok("123456789:AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsaw"));
        assert!(!token_ok(""));
        assert!(!token_ok("123456789"));
        assert!(!token_ok("abc:AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsaw"));
        assert!(!token_ok("123:short"));
        assert!(!token_ok("123:AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsaw/../x"));
    }

    #[test]
    fn messages_fit_telegram() {
        assert_eq!(message("  "), None);
        assert_eq!(message(" bonjour ").as_deref(), Some("bonjour"));
        let long = "é".repeat(5000);
        let cut = message(&long).unwrap();
        assert_eq!(cut.chars().count(), MAX_TEXT + 1);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn a_driver_needs_someone_to_write_to() {
        let none = Config {
            token_file: default_token_file(),
            chats: vec![],
        };
        assert!(Telegram::new(none).is_err());
    }
}
