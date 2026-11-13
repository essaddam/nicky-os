//! 3D printers running Klipper with the Moonraker API (Snapmaker U1, Voron,
//! Prusa with Klipper…), over its local HTTP API (no auth on a trusted LAN).
//!
//! Reads the print (state, progress, time left, layers, every tool head and
//! its filament, bed, chamber), the lifetime totals and the job's thumbnail
//! (the device's image). Writes: the light, and `control` (pause, resume,
//! cancel), which the guard holds for a human when an agent asks.

mod model;
mod orders;

#[cfg(test)]
mod order_tests;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context as _, bail};
use http::{Method, Request};
use moli_core::{Device, DeviceId, Value};
use moli_runtime::media::{Image, SnapshotSource};
use moli_runtime::{BoxFuture, Driver, DriverCtx, SendPermit};
use serde::Deserialize;
use serde_json::Value as Json;
use tokio::time::Instant;

pub use model::{Job, ORDERS, STATES, Shape};

/// While printing: the progress moves.
const ACTIVE: Duration = Duration::from_secs(5);
const IDLE: Duration = Duration::from_secs(15);
/// Off (on a smart plug, often): asked again now and then.
const RETRY: Duration = Duration::from_secs(30);
const TOTALS_EVERY: Duration = Duration::from_secs(600);

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    /// Shown name; by default the machine's (« Snapmaker U1 ») or its host name.
    #[serde(default)]
    pub name: Option<String>,
}

fn default_port() -> u16 {
    7125
}

#[derive(Debug)]
pub struct Moonraker {
    config: Config,
}

impl Moonraker {
    #[must_use]
    pub fn new(config: Config) -> Self {
        Self { config }
    }
}

impl Driver for Moonraker {
    fn kind(&self) -> &'static str {
        "moonraker"
    }

    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(run(&self.config, ctx))
    }
}

#[derive(Clone, Debug)]
struct Api {
    host: String,
    port: u16,
}

impl Api {
    async fn call(&self, method: Method, path: &str) -> anyhow::Result<Vec<u8>> {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("accept", "application/json");
        let (status, body) =
            moli_net::plain(&self.host, self.port, moli_net::empty(request)?).await?;
        if !status.is_success() {
            let why: Json = serde_json::from_slice(&body).unwrap_or_default();
            let message = why["error"]["message"].as_str().unwrap_or("").to_owned();
            bail!("Moonraker {}: {message}", status.as_u16());
        }
        Ok(body.to_vec())
    }

    async fn command(&self, path: &str, permit: &SendPermit) -> Result<(), String> {
        let request = Request::builder()
            .method(Method::POST)
            .uri(path)
            .header("accept", "application/json");
        let exchange = async {
            let wanted = || permit.wanted();
            let begin_send = || permit.begin_send();
            let left = permit
                .deadline()
                .saturating_duration_since(std::time::Instant::now());
            let (status, body) = moli_net::web_if(
                &self.host,
                self.port,
                false,
                moli_net::empty(request)?,
                left.min(Duration::from_secs(4)),
                4 * 1024 * 1024,
                moli_net::WebGuard {
                    wanted: &wanted,
                    begin_send: &begin_send,
                },
            )
            .await?;
            if !status.is_success() {
                let why: Json = serde_json::from_slice(&body).unwrap_or_default();
                let message = why["error"]["message"].as_str().unwrap_or("");
                bail!("Moonraker {}: {message}", status.as_u16());
            }
            anyhow::Ok(())
        };
        exchange.await.map_err(|error| {
            if error.is::<moli_net::NotSent>() {
                moli_i18n::tr!("pilotes.ordres.non_envoye")
            } else {
                error.to_string()
            }
        })
    }

    async fn get(&self, path: &str) -> anyhow::Result<Json> {
        let body = self.call(Method::GET, path).await?;
        let json: Json = serde_json::from_slice(&body).context("Moonraker: not JSON")?;
        Ok(json["result"].clone())
    }
}

/// The job's thumbnail, as the printer's image.
#[derive(Debug)]
struct Thumbnail {
    api: Api,
    path: Arc<Mutex<Option<String>>>,
}

impl SnapshotSource for Thumbnail {
    fn snapshot(&self) -> BoxFuture<'_, anyhow::Result<Image>> {
        Box::pin(async move {
            let path = self
                .path
                .lock()
                .map_err(|_| anyhow::anyhow!("thumbnail lock"))?
                .clone()
                .context("no thumbnail for this print")?;
            let bytes = self
                .api
                .call(
                    Method::GET,
                    &format!("/server/files/gcodes/{}", model::encode(&path)),
                )
                .await?;
            let jpeg = std::path::Path::new(&path)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"));
            let content_type = if jpeg { "image/jpeg" } else { "image/png" };
            Ok(Image {
                content_type: content_type.into(),
                bytes,
            })
        })
    }
}

#[derive(Clone)]
struct Printer {
    id: DeviceId,
    shape: Shape,
    job: Option<Job>,
    totals_at: Option<Instant>,
}

struct Discovery {
    host: String,
    shape: Shape,
    machine: Option<String>,
}

/// Discovery only does network IO; declaration happens back in the loop.
async fn discover(api: &Api, config: &Config) -> anyhow::Result<Discovery> {
    let info = api.get("/printer/info").await?;
    let host = info["hostname"].as_str().unwrap_or(&config.host).to_owned();
    let objects: Vec<String> =
        serde_json::from_value(api.get("/printer/objects/list").await?["objects"].clone())
            .context("Moonraker: no object list")?;
    let shape = Shape::of(&objects);
    // Snapmaker says what machine it is; others may not.
    let machine = api.get("/machine/system_info").await.ok().and_then(|s| {
        s["system_info"]["product_info"]["machine_type"]
            .as_str()
            .map(str::to_owned)
    });
    Ok(Discovery {
        host,
        shape,
        machine,
    })
}

fn declare(
    found: Discovery,
    config: &Config,
    ctx: &DriverCtx,
    thumb: &Arc<Mutex<Option<String>>>,
) -> Printer {
    let Discovery {
        host,
        shape,
        machine,
    } = found;
    let id = ctx.device_id(&host);
    let name = config
        .name
        .clone()
        .or_else(|| machine.clone())
        .unwrap_or_else(|| host.clone());
    ctx.upsert_device(Device {
        id: id.clone(),
        instance: ctx.instance().clone(),
        native_name: name.into(),
        manufacturer: Some(
            machine
                .as_deref()
                .and_then(|m| m.split_whitespace().next())
                .unwrap_or("Klipper")
                .into(),
        ),
        model: machine.map(Into::into),
        description: Some(moli_i18n::tr!("pilotes.moonraker.imprimante_3d").into()),
        native_room: None,
        members: Vec::new(),
        points: shape.points(),
    });
    ctx.provide_snapshots(
        &id,
        Arc::new(Thumbnail {
            api: Api {
                host: config.host.clone(),
                port: config.port,
            },
            path: Arc::clone(thumb),
        }),
    );
    Printer {
        id,
        shape,
        job: None,
        totals_at: None,
    }
}

struct Reading {
    printer: Printer,
    values: Vec<(String, Value)>,
    active: bool,
}

/// One owned reading; no borrow of the command receiver across network waits.
async fn poll(api: &Api, mut printer: Printer) -> anyhow::Result<Reading> {
    let status = api.get(&printer.shape.query()).await?["status"].clone();
    let file = status["print_stats"]["filename"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    if printer.job.as_ref().map(|j| j.file.as_str()) != Some(file.as_str()) {
        printer.job = if file.is_empty() {
            None
        } else {
            let meta = api
                .get(&format!(
                    "/server/files/metadata?filename={}",
                    model::encode(&file)
                ))
                .await
                .unwrap_or_default();
            Some(Job::from_metadata(&file, &meta))
        };
    }
    let mut values = model::values(&printer.shape, &status, printer.job.as_ref());
    let active = values
        .iter()
        .any(|(k, v)| k == "printing" && *v == Value::Bool(true));
    if printer
        .totals_at
        .is_none_or(|at| at.elapsed() >= TOTALS_EVERY)
    {
        if let Ok(totals) = api.get("/server/history/totals").await {
            values.extend(model::totals(&totals));
        }
        printer.totals_at = Some(Instant::now());
    }
    Ok(Reading {
        printer,
        values,
        active,
    })
}

async fn run(config: &Config, ctx: &mut DriverCtx) -> anyhow::Result<()> {
    orders::run(config, ctx).await
}
