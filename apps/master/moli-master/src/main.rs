//! Separate startup owner. Only adjacent, fixed child executables are accepted.
pub mod supervise;
use anyhow::{Context as _, Result, ensure};
use moli_courtier::{Credentials, Peer, Role};
use moli_modules::plan::{Boot, Layout, Mode};
use serde::Deserialize;
use std::path::PathBuf;
#[derive(Deserialize)]
struct Configuration {
    modules: Layout,
    #[serde(default)]
    server: Language,
    #[serde(default, rename = "driver")]
    drivers: Vec<Native>,
    #[serde(default, rename = "fixture")]
    fixtures: Vec<toml::Value>,
    energy: Option<toml::Value>,
}
#[derive(Deserialize)]
struct Native {
    id: String,
    enabled: Option<bool>,
}
#[derive(Deserialize)]
struct Language {
    #[serde(default = "french")]
    language: String,
}
fn french() -> String {
    "fr".into()
}
impl Default for Language {
    fn default() -> Self {
        Self { language: french() }
    }
}
fn credentials(id: &str) -> Result<Credentials> {
    Ok(Credentials {
        client_id: id.into(),
        token: moli_modules::wire::nonce()?,
    })
}
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let (config, configuration) = read_configuration()?;
    let native_ids = native_ids(&configuration);
    let language = configuration.server.language;
    let layout = configuration.modules;
    let plans = layout.plan()?;
    let (core, worker) = executables()?;
    let stop = tokio_util::sync::CancellationToken::new();
    let signal = supervise::signals(stop.clone())?;
    let mut children = Vec::new();
    let launch = async {
        let services = service_boot(&layout)?;
        let remote = layout.mode != Mode::Merged && (!plans.is_empty() || !native_ids.is_empty());
        let mut core_credentials = None;
        let mut facade_credentials = None;
        let mut host_credentials = Vec::new();
        let mut port = None;
        if remote {
            let reserved = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
            let selected = reserved.local_addr()?.port();
            drop(reserved);
            port = Some(selected);
            let core_peer = credentials("core")?;
            core_credentials = Some(core_peer.clone());
            let mut peers = vec![Peer {
                credentials: core_peer,
                role: Role::Hub,
                generation: "core".into(),
            }];
            let facade_peer = facade_peer(&native_ids)?;
            facade_credentials = Some(facade_peer.credentials.clone());
            peers.push(facade_peer);
            for (index, plan) in plans.iter().enumerate() {
                let credential = credentials(&format!("host_{index}"))?;
                host_credentials.push(credential.clone());
                peers.push(Peer {
                    credentials: credential,
                    role: Role::Module {
                        ids: plan.modules.iter().map(|m| m.id.clone()).collect(),
                    },
                    generation: plan.id.clone(),
                });
            }
            children.push(
                supervise::start(
                    &worker,
                    &[],
                    &Boot::Broker {
                        port: selected,
                        peers,
                    },
                    false,
                )
                .await?,
            );
            ensure!(!stop.is_cancelled(), "startup cancelled");
        }
        children.push(
            supervise::start(
                &core,
                &["--config", &config, "--module-core", "serve"],
                &Boot::Core {
                    facade_credentials,
                    port,
                    credentials: core_credentials,
                    layout: layout.clone(),
                    services: services.clone(),
                },
                true,
            )
            .await?,
        );
        ensure!(!stop.is_cancelled(), "startup cancelled");
        if let Some(port) = port {
            for (plan, credentials) in plans.into_iter().zip(host_credentials) {
                children.push(
                    supervise::start(
                        &worker,
                        &[],
                        &host_boot(port, credentials, plan, &language, services.as_ref()),
                        false,
                    )
                    .await?,
                );
                ensure!(!stop.is_cancelled(), "startup cancelled");
            }
        }
        Ok::<_, anyhow::Error>(())
    }
    .await;
    let monitored = if launch.is_ok() {
        supervise::monitor(&mut children, &stop).await
    } else {
        Ok(())
    };
    let stopped = supervise::stop(&mut children).await;
    stop.cancel();
    signal.await?;
    launch.and(monitored).and(stopped)
}

fn native_ids(configuration: &Configuration) -> Vec<String> {
    let mut native_ids = configuration
        .drivers
        .iter()
        .filter(|d| d.enabled != Some(false))
        .map(|d| d.id.clone())
        .collect::<Vec<_>>();
    native_ids.push("personnes".into());
    if configuration.energy.is_some() {
        native_ids.push("energie".into());
    }
    if !configuration.fixtures.is_empty() {
        native_ids.push("lumieres".into());
    }
    native_ids
}

fn facade_peer(ids: &[String]) -> Result<Peer> {
    Ok(Peer {
        credentials: credentials("facade_core")?,
        role: Role::Module { ids: ids.to_vec() },
        generation: "facade_core".into(),
    })
}

fn host_boot(
    port: u16,
    credentials: Credentials,
    plan: moli_modules::plan::HostPlan,
    language: &str,
    services: Option<&moli_modules::services::ServiceBoot>,
) -> Boot {
    let services = services.map(|boot| moli_modules::services::ServiceBoot {
        port: boot.port,
        tokens: boot
            .tokens
            .iter()
            .filter(|(id, _)| plan.modules.iter().any(|module| &module.id == *id))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect(),
    });
    Boot::Host {
        port,
        credentials,
        plan,
        language: language.to_owned(),
        services,
    }
}

fn service_boot(layout: &Layout) -> Result<Option<moli_modules::services::ServiceBoot>> {
    let active: Vec<_> = layout
        .modules
        .iter()
        .filter(|module| module.enabled)
        .collect();
    if active.is_empty() {
        return Ok(None);
    }
    let reserved = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
    let port = reserved.local_addr()?.port();
    drop(reserved);
    let mut tokens = std::collections::BTreeMap::new();
    for spec in active {
        tokens.insert(spec.id.clone(), moli_modules::wire::nonce()?);
    }
    Ok(Some(moli_modules::services::ServiceBoot { port, tokens }))
}

fn read_configuration() -> Result<(String, Configuration)> {
    ensure!(
        cfg!(unix),
        "V7 process supervision requires cooperative Unix signalling"
    );
    let args = std::env::args().collect::<Vec<_>>();
    ensure!(
        args.len() == 3 && args[1] == "--config",
        "--config <path> required"
    );
    let config = PathBuf::from(&args[2]);
    let text = std::fs::read_to_string(&config)?;
    ensure!(text.len() <= 1024 * 1024, "configuration bound");
    let configuration: Configuration = toml::from_str(&text)?;
    let language = &configuration.server.language;
    ensure!(
        moli_i18n::set_language(language),
        "unsupported module language"
    );
    Ok((args[2].clone(), configuration))
}

fn executables() -> Result<(PathBuf, PathBuf)> {
    let dir = std::env::current_exe()?
        .parent()
        .context("adjacent directory")?
        .to_path_buf();
    let core = dir.join(format!("moli-os{}", std::env::consts::EXE_SUFFIX));
    let worker = dir.join(format!("moli-module-host{}", std::env::consts::EXE_SUFFIX));
    ensure!(
        core.is_file() && worker.is_file(),
        "known adjacent executables missing"
    );
    Ok((core, worker))
}
