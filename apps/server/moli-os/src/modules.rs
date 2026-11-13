//! Optional synthetic V7 startup, before any vault or StorageLease acquisition.
use anyhow::{Context as _, Result, ensure};
use moli_modules::{
    ModuleContext, ModuleLink,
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
                .contains(&module.id.as_str()),
                "reserved module identity"
            );
            ensure!(
                !config.drivers.iter().any(|d| d.id == module.id),
                "legacy/module owner collision"
            );
        }
        // This opt-in is a synthetic vertical. Other production configurations
        // remain legacy; it does not activate any real provider beside fixtures.
        ensure!(
            config
                .drivers
                .iter()
                .all(|d| d.enabled == Some(false) || d.kind == "demo"),
            "V7 fixture mode accepts only synthetic legacy witnesses"
        );
        ensure!(
            config.assistant.is_none() && config.fixtures.is_empty(),
            "fixture mode does not open provider clients or physical light composites"
        );
    }
    Ok(())
}
#[derive(Debug)]
pub struct Running {
    pub gateway: Gateway,
    transport: JoinHandle<Result<()>>,
    hosts: Vec<JoinHandle<Result<()>>>,
    bus: Option<moli_courtier::MqttBus>,
    stop: CancellationToken,
}
impl Running {
    pub async fn stop(self) -> Result<()> {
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
    if specs.is_empty() {
        return Ok(None);
    }
    let stop = parent.child_token();
    let mut bus = None;
    let link = if layout.mode == Mode::Merged {
        let broker = moli_courtier::MqttBus::start()?;
        let link = ModuleLink::Local(broker.link(moli_courtier::Role::Hub)?);
        bus = Some(broker);
        link
    } else {
        ModuleLink::remote(
            port.context("broker port missing")?,
            credentials.as_ref().context("core credentials missing")?,
            moli_courtier::Role::Hub,
        )
        .await?
    };
    // Complete all fallible fixture/link construction before starting an actor.
    let prepared = if let Some(bus) = &bus {
        let role = moli_courtier::Role::Module {
            ids: specs.iter().map(|m| m.id.clone()).collect(),
        };
        let host_link = ModuleLink::Local(bus.link(role)?);
        let modules = specs
            .iter()
            .cloned()
            .map(|spec| ModuleContext::new(spec, moli_modules::wire::nonce()?))
            .collect::<Result<Vec<_>>>()?;
        Some((host_link, modules))
    } else {
        None
    };
    let (gateway, transport) = HubMqtt::start(hub.clone(), link, specs, stop.clone()).await?;
    let mut hosts = Vec::new();
    if let Some((link, modules)) = prepared {
        hosts.push(tokio::spawn(moli_modules::host::run(
            link,
            modules,
            stop.clone(),
        )));
    }
    Ok(Some(Running {
        gateway,
        transport,
        hosts,
        bus,
        stop,
    }))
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
