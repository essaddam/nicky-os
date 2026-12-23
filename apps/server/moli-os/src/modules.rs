//! Optional synthetic V7 startup, before any vault or StorageLease acquisition.
use anyhow::{Context as _, Result, ensure};
use moli_modules::{
    ModuleLink,
    plan::{Boot, Mode},
};
use moli_runtime::{
    Hub,
    mqtt::{Gateway, HubMqtt},
};
use std::{path::Path, sync::OnceLock};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
static BOOT: OnceLock<Boot> = OnceLock::new();
pub fn read_core() -> Result<()> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::io::stdin().take(65537).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 65536, "core bootstrap bound");
    let boot: Boot = serde_json::from_slice(&bytes)?;
    ensure!(
        matches!(boot, Boot::Core { .. }),
        "worker role cannot open core storage"
    );
    BOOT.set(boot)
        .map_err(|_| anyhow::anyhow!("core bootstrap already installed"))
}
pub fn delegate(config: &Path) -> Result<()> {
    let executable = std::env::current_exe()?
        .parent()
        .context("adjacent directory")?
        .join(format!("moli-master{}", std::env::consts::EXE_SUFFIX));
    ensure!(executable.is_file(), "adjacent master missing");
    let mut command = std::process::Command::new(executable);
    command.arg("--config").arg(config);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(command.exec().into())
    }
    #[cfg(not(unix))]
    {
        ensure!(command.status()?.success(), "master failed");
        Ok(())
    }
}
pub fn validate(config: &crate::config::Config) -> Result<()> {
    if let Some(layout) = &config.modules {
        ensure!(cfg!(unix), "V7 fixture process supervision requires Unix");
        layout.plan()?;
        let active = layout
            .modules
            .iter()
            .filter(|m| m.enabled)
            .collect::<Vec<_>>();
        for module in &active {
            ensure!(
                ![
                    moli_runtime::CORE_NAMESPACE,
                    "assistant",
                    "automations",
                    "energie",
                    "lumieres",
                    "personnes"
                ]
                .contains(&module.id.as_str())
                    && (config.archive.is_none() || module.id != crate::recent::VAULT),
                "reserved module identity"
            );
            ensure!(
                !config.drivers.iter().any(|d| d.id == module.id),
                "legacy/module owner collision"
            );
        }
        let mut all = layout.modules.clone();
        for spec in facade_specs(config) {
            spec.validate()?;
            all.push(spec.module);
        }
        moli_modules::Layout {
            mode: Mode::Merged,
            modules: all,
            groups: vec![],
        }
        .plan()?;
    }
    Ok(())
}

fn facade_specs(config: &crate::config::Config) -> Vec<moli_runtime::mqtt::legacy::Spec> {
    use moli_runtime::mqtt::legacy::Spec;
    let event = moli_modules::health::Cadence {
        period_ms: None,
        missed_reports: 2,
    };
    let mut specs = config
        .drivers
        .iter()
        .filter(|d| d.enabled != Some(false))
        .map(|d| Spec {
            module: moli_modules::Module {
                id: d.id.clone(),
                kind: d.kind.clone(),
                enabled: true,
                source_ref: d.id.clone(),
            },
            cadence: d.health,
            devices: d.health_devices.clone(),
        })
        .collect::<Vec<_>>();
    for (id, kind, enabled) in [
        ("personnes", "people", true),
        ("energie", "energy", config.energy.is_some()),
        ("lumieres", "lights", !config.fixtures.is_empty()),
    ] {
        if enabled {
            specs.push(Spec {
                module: moli_modules::Module {
                    id: id.into(),
                    kind: kind.into(),
                    enabled: true,
                    source_ref: id.into(),
                },
                cadence: event,
                devices: std::collections::BTreeMap::new(),
            });
        }
    }
    specs
}
#[derive(Debug)]
pub struct Running {
    pub gateway: Gateway,
    transport: JoinHandle<Result<()>>,
    services: Option<JoinHandle<Result<()>>>,
    service_worker: JoinHandle<Result<()>>,
    // Own the admission channel through worker collection, including native-only plans.
    _service_pool: moli_modules::services::ServicePool,
    hosts: Vec<JoinHandle<Result<()>>>,
    bus: Option<moli_courtier::MqttBus>,
    stop: CancellationToken,
    shutting_down: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
impl Running {
    pub async fn stop(self) -> Result<()> {
        self.shutting_down
            .store(true, std::sync::atomic::Ordering::Release);
        self.stop.cancel();
        let mut failed = None;
        for host in self.hosts {
            if !matches!(host.await, Ok(Ok(()))) {
                failed = Some(anyhow::anyhow!("module host stop failed"));
            }
        }
        if !matches!(self.transport.await, Ok(Ok(()))) {
            failed = Some(anyhow::anyhow!("Hub MQTT stop failed"));
        }
        if let Some(services) = self.services
            && !matches!(services.await, Ok(Ok(())))
        {
            failed = Some(anyhow::anyhow!("module services stop failed"));
        }
        if !matches!(self.service_worker.await, Ok(Ok(()))) {
            failed = Some(anyhow::anyhow!("service worker collection failed"));
        }
        if let Some(bus) = self.bus {
            bus.stop()?;
        }
        if let Some(error) = failed {
            return Err(error);
        }
        Ok(())
    }
}
pub async fn start(
    config: &crate::config::Config,
    hub: &Hub,
    parent: &CancellationToken,
) -> Result<Option<Running>> {
    let Some(layout) = &config.modules else {
        return Ok(None);
    };
    let boot = BOOT
        .get()
        .context("module core must be launched by the adjacent master")?;
    let Boot::Core {
        port,
        credentials,
        layout: expected,
        services,
        facade_credentials,
    } = boot
    else {
        return Err(anyhow::anyhow!("invalid core role"));
    };
    ensure!(
        serde_json::to_value(expected)? == serde_json::to_value(layout)?,
        "module plan changed after master validation"
    );
    let specs = layout
        .modules
        .iter()
        .filter(|m| m.enabled)
        .cloned()
        .collect::<Vec<_>>();
    let native_specs = facade_specs(config);
    let stop = parent.child_token();
    let shutting_down = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (bus, link) = prepare_hub_link(layout.mode, *port, credentials.as_ref()).await?;
    let provider = std::sync::Arc::new(moli_runtime::mqtt::services::HubServices::new(hub.clone()));
    let (pool, service_worker) = moli_modules::services::ServicePool::new(provider);
    let listener = if let Some(services) = services {
        Some(tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, services.port)).await?)
    } else {
        None
    };
    // Complete all fallible fixture/link construction before starting an actor.
    let prepared = prepare_host(bus.as_ref(), &specs, &pool)?;
    let facade_link = prepare_facade_link(
        bus.as_ref(),
        *port,
        facade_credentials.as_ref(),
        &native_specs,
    )
    .await?;
    let facade = moli_runtime::mqtt::legacy::Facade::prepare(hub, &native_specs, parent.clone())?;
    let mut owners = specs;
    owners.extend(native_specs.into_iter().map(|s| s.module));
    let (gateway, transport) = HubMqtt::start(hub.clone(), link, owners, stop.clone()).await?;
    let transport = watch(transport, parent, shutting_down.clone());
    let service_worker = watch(
        tokio::spawn(service_worker.run(stop.clone())),
        parent,
        shutting_down.clone(),
    );
    let mut hosts = Vec::new();
    hosts.push(watch(
        tokio::spawn(facade.run(facade_link)),
        parent,
        shutting_down.clone(),
    ));
    if let Some((link, modules)) = prepared {
        hosts.push(watch(
            tokio::spawn(moli_modules::host::run(link, modules, stop.clone())),
            parent,
            shutting_down.clone(),
        ));
    }
    let services = if let (Some(listener), Some(boot)) = (listener, services) {
        Some(watch(
            tokio::spawn(moli_modules::services::serve(
                listener,
                boot.clone(),
                pool.clone(),
                stop.clone(),
            )),
            parent,
            shutting_down.clone(),
        ))
    } else {
        None
    };
    Ok(Some(Running {
        gateway,
        transport,
        services,
        service_worker,
        _service_pool: pool,
        hosts,
        bus,
        stop,
        shutting_down,
    }))
}

async fn prepare_hub_link(
    mode: Mode,
    port: Option<u16>,
    credentials: Option<&moli_courtier::Credentials>,
) -> Result<(Option<moli_courtier::MqttBus>, ModuleLink)> {
    if mode == Mode::Merged {
        let bus = moli_courtier::MqttBus::start()?;
        let link = ModuleLink::Local(bus.link(moli_courtier::Role::Hub)?);
        return Ok((Some(bus), link));
    }
    let link = ModuleLink::remote(
        port.context("broker port missing")?,
        credentials.context("core credentials missing")?,
        moli_courtier::Role::Hub,
    )
    .await?;
    Ok((None, link))
}

async fn prepare_facade_link(
    bus: Option<&moli_courtier::MqttBus>,
    port: Option<u16>,
    credentials: Option<&moli_courtier::Credentials>,
    specs: &[moli_runtime::mqtt::legacy::Spec],
) -> Result<ModuleLink> {
    let role = moli_courtier::Role::Module {
        ids: specs.iter().map(|s| s.module.id.clone()).collect(),
    };
    if let Some(bus) = bus {
        return Ok(ModuleLink::Local(bus.link(role)?));
    }
    ModuleLink::remote(
        port.context("broker port missing")?,
        credentials.context("facade credentials missing")?,
        role,
    )
    .await
}

type PreparedHost = (ModuleLink, Vec<moli_modules::ModuleContext>);
fn prepare_host(
    bus: Option<&moli_courtier::MqttBus>,
    specs: &[moli_modules::Module],
    pool: &moli_modules::services::ServicePool,
) -> Result<Option<PreparedHost>> {
    let Some(bus) = bus else {
        return Ok(None);
    };
    if specs.is_empty() {
        return Ok(None);
    }
    let role = moli_courtier::Role::Module {
        ids: specs.iter().map(|m| m.id.clone()).collect(),
    };
    let link = ModuleLink::Local(bus.link(role)?);
    let registry = moli_modules::fixtures::registry()?;
    let modules = specs
        .iter()
        .cloned()
        .map(|spec| {
            let services = moli_modules::services::Services::local(&spec.id, pool.clone());
            registry.create(spec, moli_modules::wire::nonce()?, services)
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Some((link, modules)))
}

/// Keep ownership of a worker, including panics. An unexpected completion asks
/// the core to drain its ordinary durable shutdown; only the master relaunches.
fn watch(
    task: JoinHandle<Result<()>>,
    parent: &CancellationToken,
    shutting_down: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> JoinHandle<Result<()>> {
    let parent = parent.clone();
    tokio::spawn(async move {
        let result = task
            .await
            .unwrap_or_else(|_| Err(anyhow::anyhow!("module worker panicked")));
        if !parent.is_cancelled() && !shutting_down.load(std::sync::atomic::Ordering::Acquire) {
            parent.cancel();
            return result.and(Err(anyhow::anyhow!("module worker stopped unexpectedly")));
        }
        result
    })
}
#[cfg(test)]
mod worker_tests {
    use super::*;
    #[tokio::test]
    async fn failed_merged_worker_requests_cooperative_shutdown_and_is_collected() {
        let parent = CancellationToken::new();
        let shutdown = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let task = watch(
            tokio::spawn(async { anyhow::bail!("synthetic worker failure") }),
            &parent,
            shutdown,
        );
        assert!(task.await.unwrap().is_err());
        assert!(parent.is_cancelled());
    }
    #[tokio::test]
    async fn ordinary_worker_collection_does_not_request_another_shutdown() {
        let parent = CancellationToken::new();
        let shutdown = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let task = watch(tokio::spawn(async { Ok(()) }), &parent, shutdown);
        task.await.unwrap().unwrap();
        assert!(!parent.is_cancelled());
    }
}

#[cfg(unix)]
#[derive(Debug)]
pub struct StopSignals {
    terminate: tokio::signal::unix::Signal,
    interrupt: tokio::signal::unix::Signal,
}
#[cfg(unix)]
impl StopSignals {
    pub fn install() -> std::io::Result<Self> {
        Ok(Self {
            terminate: tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?,
            interrupt: tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?,
        })
    }
    pub async fn wait(mut self) {
        tokio::select! {_ = self.terminate.recv()=>{},_ = self.interrupt.recv()=>{}}
    }
}
