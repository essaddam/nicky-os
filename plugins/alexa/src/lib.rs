//! Amazon Echo speakers in the house, through the Alexa app's own web API
//! (unofficial: Amazon publishes nothing to drive music): music by search on
//! a speaker or a multi-room group, play and pause, volume, a sentence, an
//! announcement, an Alexa command. The account is connected once from the
//! dashboard: Amazon's own sign-in page, then its last address pasted into
//! Moli (no password ever goes through Moli); the refresh token it gives is
//! kept in the encrypted secret store.

mod api;
mod auth;
mod client;
mod echo;
mod encode;
mod owner;

// Historical preparatory model; the real connected-path tests are owned_tests.
#[cfg(test)]
mod order_model;

#[cfg(test)]
mod guard_tests;

#[cfg(test)]
mod privacy_tests;

#[cfg(test)]
mod owned_tests;

use std::collections::HashMap;
use std::time::Duration;

use moli_core::{Access, Device, DeviceId, Kind, PointSpec, Semantic, Value};
use moli_runtime::{BoxFuture, Driver, DriverCtx};
use serde::Deserialize;
use std::sync::Arc;

use crate::api::{Failure, Session};
use crate::echo::Echo;

const REFRESH: &str = "refresh_token";
const SERIAL: &str = "device_serial";
/// What the speakers play, looked at this often.
const POLL: Duration = Duration::from_secs(30);
/// The speakers' volumes.
const VOLUMES: Duration = Duration::from_secs(120);
/// The account's speakers (one added, renamed…).
const DEVICES: Duration = Duration::from_secs(30 * 60);
/// The site's cookies are good two weeks: renewed well before.
const SESSION: Duration = Duration::from_secs(4 * 24 * 3600);
const RETRY_MIN: Duration = Duration::from_secs(30);
const RETRY_MAX: Duration = Duration::from_secs(15 * 60);

fn default_domain() -> String {
    "amazon.fr".into()
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The account's Amazon site: `amazon.fr`, `amazon.de`, `amazon.com`…
    #[serde(default = "default_domain")]
    pub domain: String,
    /// The music service by default (`AMAZON_MUSIC`, `SPOTIFY`, `DEEZER`,
    /// `TUNEIN`…); empty: the account's own.
    #[serde(default)]
    pub music: String,
}

impl Config {
    /// (`fr-FR`, `fr_FR`) from the site.
    fn languages(&self) -> (&'static str, &'static str) {
        match self.domain.rsplit('.').next().unwrap_or_default() {
            "fr" => ("fr-FR", "fr_FR"),
            "de" => ("de-DE", "de_DE"),
            "it" => ("it-IT", "it_IT"),
            "es" => ("es-ES", "es_ES"),
            "uk" => ("en-GB", "en_GB"),
            _ => ("en-US", "en_US"),
        }
    }
}

#[derive(Debug)]
pub struct Alexa {
    config: Config,
}

impl Alexa {
    #[must_use]
    pub fn new(config: Config) -> Self {
        Self { config }
    }
}

impl Driver for Alexa {
    fn kind(&self) -> &'static str {
        "alexa"
    }

    fn shutdown_grace(&self) -> Option<Duration> {
        Some(Duration::from_secs(2))
    }

    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(run(&self.config, ctx))
    }
}

fn text_point(key: &str, label: &str, write: bool) -> PointSpec {
    PointSpec {
        key: key.into(),
        label: label.into(),
        kind: Kind::Text,
        access: Access { read: true, write },
        unit: None,
        semantic: Semantic::Config,
    }
}

/// The account: its state, and where the dashboard signs it in.
fn account_device(ctx: &DriverCtx, id: &DeviceId) -> Device {
    Device {
        id: id.clone(),
        instance: ctx.instance().clone(),
        native_name: moli_i18n::tr!("pilotes.alexa.compte").into(),
        manufacturer: Some("Amazon".into()),
        model: Some("Alexa".into()),
        description: Some(moli_i18n::tr!("pilotes.alexa.description").into()),
        native_room: None,
        members: Vec::new(),
        points: vec![
            text_point(
                "status",
                &moli_i18n::tr!("pilotes.alexa.etat_compte"),
                false,
            ),
            text_point(
                "sign_in_url",
                &moli_i18n::tr!("pilotes.alexa.page_amazon"),
                false,
            ),
            text_point(
                "sign_in",
                &moli_i18n::tr!("pilotes.alexa.adresse_collee"),
                true,
            ),
        ],
    }
}

fn set_text(ctx: &DriverCtx, id: &DeviceId, key: &str, text: &str) {
    ctx.set_state(id, key, Value::Text(text.into()));
}

async fn run(config: &Config, ctx: &mut DriverCtx) -> anyhow::Result<()> {
    owner::run(config, ctx, Arc::new(client::Web)).await
}

/// Immutable session view captured at admission, bound to its owning epoch.
#[derive(Clone)]
struct Home {
    session: Arc<Session>,
    speakers: Arc<HashMap<DeviceId, Echo>>,
    music: String,
}
impl Home {
    fn echo(&self, serial: &str) -> Option<&Echo> {
        self.speakers.values().find(|e| e.serial == serial)
    }
}

fn text(value: &Value) -> Result<String, Failure> {
    match value {
        Value::Text(t) => api::sayable(t).map_err(Failure::Other),
        _ => Err(Failure::Other(anyhow::anyhow!("text expected"))),
    }
}

async fn send(home: &Home, client: &client::Client, command: &owner::Order) -> Result<(), Failure> {
    let e = home
        .speakers
        .get(&command.device)
        .ok_or_else(|| Failure::Other(anyhow::anyhow!("unknown speaker")))?;
    // A request may have waited while device/group metadata changed. Preserve
    // the group's existing readonly volume rule at this final routing lookup.
    if e.group && &*command.key == "volume" {
        return Err(Failure::Other(anyhow::anyhow!(
            "volume cannot be written for a group"
        )));
    }
    let s = &home.session;
    let (customer, locale) = (s.customer.as_str(), s.locale.as_str());
    // A group's members, for what a group cannot do itself.
    let members: Vec<&Echo> = e.members.iter().filter_map(|m| home.echo(m)).collect();
    let each = |f: &dyn Fn(&Echo) -> serde_json::Value| {
        if e.group && !members.is_empty() {
            api::together(members.iter().map(|m| f(m)).collect())
        } else {
            f(e)
        }
    };
    match (&*command.key, &command.value) {
        ("playing", Value::Bool(play)) => {
            s.player(
                client,
                e,
                if *play { "PlayCommand" } else { "PauseCommand" },
            )
            .await
        }
        ("volume", v) => {
            let level = v
                .as_f64()
                .ok_or_else(|| Failure::Other(anyhow::anyhow!("a number is expected")))?;
            #[allow(clippy::cast_possible_truncation)]
            let level = level.round() as i64;
            s.run(client, &api::volume(e, customer, locale, level))
                .await
        }
        ("play", v) => {
            let phrase = &text(v)?;
            s.play(client, e, phrase, &home.music).await
        }
        ("say", v) => {
            let words = &text(v)?;
            s.run(client, &each(&|m| api::speak(m, customer, locale, words)))
                .await
        }
        ("announce", v) => {
            let words = &text(v)?;
            let targets: Vec<&Echo> = if e.group { members.clone() } else { vec![e] };
            s.run(client, &api::announce(&targets, customer, locale, words))
                .await
        }
        ("command", v) => {
            let words = &text(v)?;
            s.run(
                client,
                &each(&|m| api::text_command(m, customer, locale, words)),
            )
            .await
        }
        (key, _) => Err(Failure::Other(anyhow::anyhow!("{key} cannot be written"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_site_gives_the_languages() {
        let config = |domain: &str| Config {
            domain: domain.into(),
            music: String::new(),
        };
        assert_eq!(config("amazon.fr").languages(), ("fr-FR", "fr_FR"));
        assert_eq!(config("amazon.co.uk").languages(), ("en-GB", "en_GB"));
        assert_eq!(config("amazon.com").languages(), ("en-US", "en_US"));
        let parsed: Config = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(parsed.domain, "amazon.fr");
        assert!(serde_json::from_value::<Config>(serde_json::json!({ "password": "x" })).is_err());
    }
}
