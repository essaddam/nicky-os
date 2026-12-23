//! Moli OS binary: one process, every surface.

mod backup;
mod catalogue;
mod config;
mod modules;
#[cfg(test)]
#[path = "../tests/modules_boot/mod.rs"]
mod modules_boot;
mod recent;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

#[cfg(test)]
#[path = "timer_cli_tests.rs"]
mod timer_cli_tests;

#[cfg(test)]
mod backup_demo_tests;

use anyhow::{Context as _, bail, ensure};
use clap::{Parser, Subcommand};
use moli_core::InstanceId;
use moli_home_assistant::{Config as HomeAssistantConfig, Gateway as HomeAssistantGateway};
use moli_migration::Registry as MigrationRegistry;
use moli_runtime::{Driver, Hub, HubOptions, MasterKey, spawn_driver};
use tokio_util::sync::CancellationToken;
use tracing_subscriber::EnvFilter;

use crate::config::{Config, DriverConfig};

#[derive(Parser)]
#[command(
    name = "moli-os",
    version,
    about = "Agent-native, ultra-light home automation"
)]
struct Cli {
    #[arg(long, hide = true, global = true)]
    module_core: bool,
    /// Configuration file.
    #[arg(
        short,
        long,
        env = "MOLI_CONFIG",
        default_value = "moli.toml",
        global = true
    )]
    config: PathBuf,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Run the hub, its drivers and every surface (default).
    Serve,
    /// Validate the configuration and exit.
    CheckConfig,
    /// Operator tools for the encrypted secret store (values are never shown).
    #[command(subcommand)]
    Secrets(SecretsCommand),
    /// Device profiles (declarative drivers).
    #[command(subcommand)]
    Profile(ProfileCommand),
    /// The integration catalogue: one package per integration.
    #[command(subcommand)]
    Catalogue(CatalogueCommand),
    /// Energy history.
    #[command(subcommand)]
    Energy(EnergyCommand),
    /// Tuya devices.
    #[command(subcommand)]
    Tuya(TuyaCommand),
    #[command(about = moli_i18n::tr("backup.help"))]
    Backup { dir: PathBuf },
    /// Put a backup back into the data directory (moli-os stopped).
    Restore {
        dir: PathBuf,
        /// Overwrite the files already there.
        #[arg(long)]
        force: bool,
        #[arg(long, help = moli_i18n::tr("backup.check_help"))]
        check: bool,
    },
    /// Exit 0 if the local instance answers `/api/health` (container
    /// healthcheck: the image has no curl).
    Health,
    /// Start or cancel a timer through the running server, under its guard.
    Timer {
        device: String,
        #[command(subcommand)]
        operation: TimerAction,
        #[arg(long, global = true)]
        request_id: Option<String>,
    },
    /// Assign a civil date/time or zoned datetime through the running server.
    Temporal { device: String, value: String },
    /// Read or edit executable definitions through the running API. Drafts stay inert.
    #[command(subcommand)]
    Dependency(DependencyCommand),
    #[command(subcommand)]
    Scene(SceneCommand),
    /// Apply a counter operation through the running API, under its guard.
    Counter {
        device: String,
        #[arg(value_enum)]
        operation: CounterAction,
        #[arg(long)]
        request_id: Option<String>,
    },
    /// Press an event button through the running local API (never starts drivers).
    Press {
        point: String,
        /// Reuse this identity only when retrying the same intent.
        #[arg(long)]
        request_id: Option<String>,
    },
}

#[derive(Subcommand)]
enum DependencyCommand {
    /// Read the durable duration and its known/unknown coverage.
    Duration {
        device: String,
    },
    List,
    Get {
        device: String,
        #[arg(long,default_value="schedule",value_parser=["schedule","computed","scene"])]
        kind: String,
    },
    Preview {
        device: String,
        #[arg(long,default_value="schedule",value_parser=["schedule","computed","scene"])]
        kind: String,
    },
    /// Stage the typed JSON definition from a bounded file. Human publication uses the dashboard.
    Draft {
        device: String,
        #[arg(long,default_value="schedule",value_parser=["schedule","computed","scene"])]
        kind: String,
        expected: u64,
        file: PathBuf,
    },
}

#[derive(Subcommand)]
enum SceneCommand {
    Preview { device: String },
    Run { device: String, file: PathBuf },
    Status { run: String },
    Cancel { run: String },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum CounterAction {
    Increment,
    Reset,
}

#[derive(Clone, Copy, Subcommand)]
enum TimerAction {
    Start { seconds: u32 },
    Cancel,
}

#[derive(Subcommand)]
enum TuyaCommand {
    /// File what the Tuya cloud knows (JSON on standard input, see
    /// plugins/home-assistant/tools/tuya-export.py): local keys into the encrypted store,
    /// the rest into the devices file. Keys are never printed. Restart
    /// moli-os afterwards.
    Import {
        /// The tuya driver instance the keys belong to.
        #[arg(long, default_value = "tuya")]
        instance: String,
        /// Default: `tuya.json` in the data directory.
        #[arg(long)]
        devices_file: Option<std::path::PathBuf>,
    },
}

#[derive(Subcommand)]
enum EnergyCommand {
    /// Import hourly history (JSON lines `{"meter", "hour" (ms), "kwh"}` on
    /// standard input), e.g. from Home Assistant statistics. Only hours
    /// before Moli's own recording are taken; safe to run twice, and while
    /// moli-os runs.
    Import,
    /// A demo house only (`[server] demo = true`): file a made-up past for
    /// its meters (a family villa's habits), up to now. Run it before the
    /// first start.
    Demo {
        #[arg(long, default_value_t = 400)]
        days: u32,
    },
}

#[derive(Subcommand)]
enum CatalogueCommand {
    /// Check every package (manifest against this binary, profile compiled,
    /// fixtures replayed on the points) and print a table. Fails on any
    /// error; warnings say what was never held against a real answer.
    Check {
        /// The catalogue: one folder per integration.
        #[arg(default_value = "plugins")]
        dir: PathBuf,
    },
}

#[derive(Subcommand)]
enum ProfileCommand {
    /// Validate a profile file (or a built-in id) and print what it declares.
    /// The gate every agent-written profile must pass before use.
    Check { profile: String },
    /// Approve a profile file: print every path it reads and writes, then
    /// record its SHA-256 in the data directory (trusted-profiles.toml).
    /// Only approved files run; any edit needs a new approval. Restart
    /// moli-os afterwards.
    Trust { profile: String },
    /// List the built-in profiles.
    List,
}

#[derive(Subcommand)]
enum SecretsCommand {
    /// Forget one secret of a driver instance (revoked key, replaced bridge…).
    /// Restart moli-os afterwards.
    Forget { instance: String, name: String },
    /// Store one secret of a driver instance, read from standard input
    /// (never from the command line, never printed). Safe while moli-os runs;
    /// restart it afterwards (drivers read their secrets at start).
    Set { instance: String, name: String },
}

fn main() -> anyhow::Result<()> {
    let boot = Instant::now();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,rumqttc=warn,rmcp=warn")),
        )
        .with_target(false)
        // stdout carries the V7 child protocol (`MOLI_V7_READY`); the master
        // inherits stderr, so the journal stays visible under supervision.
        .with_writer(std::io::stderr)
        .init();

    let cli = Cli::parse();
    if cli.module_core {
        // The bootstrap can be read from stdin only once: a re-exec for the
        // recent temporary directory has to happen before that.
        recent::prepare_environment(&Config::load(&cli.config)?)?;
        modules::read_core()?;
    }
    if let Some(Command::Health) = &cli.command {
        return health();
    }
    if let Some(Command::Restore {
        dir, check: true, ..
    }) = &cli.command
    {
        backup::check(dir)?;
        // Intact all the same: another build can restore it.
        if let Some(warning) = recent::restorable(dir, false, moli_storage::ENGINE)? {
            eprintln!("{warning}");
        }
        return Ok(());
    }
    // Profile tools need no configuration (any agent can check a profile
    // anywhere), except approving one: that is for this installation.
    if let Some(Command::Profile(command)) = &cli.command {
        return profile_command(command, &cli.config);
    }
    if let Some(Command::Catalogue(CatalogueCommand::Check { dir })) = &cli.command {
        return catalogue::run(dir, KINDS);
    }
    // A new house starts without a configuration: `serve` writes a minimal
    // one; every other command needs the real thing.
    let serving = matches!(cli.command, None | Some(Command::Serve));
    let starting = serving && !cli.config.exists() && fresh(&cli.config);
    // Even creation of a starter config must obey an interrupted restore fence.
    let starter_lease = if starting {
        Some(backup::StorageLease::writer(
            cli.config
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(std::path::Path::new(".")),
        )?)
    } else {
        None
    };
    let config = if starting {
        Config::starter(&cli.config)?
    } else {
        Config::load(&cli.config)?
    };
    if serving && config.modules.is_some() && !cli.module_core {
        return modules::delegate(&cli.config);
    }
    let lease = if local_storage_writer(cli.command.as_ref()) && starter_lease.is_none() {
        Some(backup::StorageLease::writer(&config.server.data_dir)?)
    } else {
        starter_lease
    };
    // Loading config precedes locating its storage lock. Reload under the lease
    // so a concurrent restore cannot leave a server using the previous guard.
    let config = if !starting && let Some(lease) = &lease {
        let current = Config::load(&cli.config)?;
        ensure!(
            lease.covers(&current.server.data_dir)?,
            "{}",
            moli_i18n::tr!("backup.changed")
        );
        current
    } else {
        config
    };
    if local_storage_writer(cli.command.as_ref()) {
        recent::prepare_environment(&config)?;
    }
    if let Some(Command::Restore { dir, .. }) = &cli.command {
        let resolved = |path: &std::path::Path| std::fs::canonicalize(path).ok();
        let own = resolved(&config.server.data_dir.join("moli.toml"));
        let replaced = own.is_some() && own == resolved(&cli.config);
        if let Some(warning) = recent::restorable(dir, replaced, moli_storage::ENGINE)? {
            eprintln!("{warning}");
        }
    }
    run_command(cli.command.unwrap_or(Command::Serve), config, boot)
}

fn local_storage_writer(command: Option<&Command>) -> bool {
    matches!(
        command,
        None | Some(
            Command::Serve
                | Command::CheckConfig
                | Command::Secrets(_)
                | Command::Tuya(_)
                | Command::Energy(_)
        )
    )
}

#[cfg(test)]
mod backup_cli_tests {
    use super::*;

    #[test]
    fn local_writer_hooks_cover_every_disk_mutating_command() {
        for args in [
            vec!["moli-os"],
            vec!["moli-os", "serve"],
            vec!["moli-os", "secrets", "set", "fixture", "key"],
            vec!["moli-os", "secrets", "forget", "fixture", "key"],
            vec!["moli-os", "tuya", "import"],
            vec!["moli-os", "energy", "import"],
            vec!["moli-os", "energy", "demo"],
        ] {
            assert!(local_storage_writer(
                Cli::try_parse_from(args).unwrap().command.as_ref()
            ));
        }
    }

    #[test]
    fn read_only_and_remote_commands_do_not_take_the_writer_lease() {
        for args in [
            vec!["moli-os", "health"],
            vec!["moli-os", "profile", "list"],
            vec!["moli-os", "timer", "fixture", "cancel"],
            vec!["moli-os", "restore", "fixture", "--check"],
            vec!["moli-os", "backup", "fixture"],
        ] {
            assert!(!local_storage_writer(
                Cli::try_parse_from(args).unwrap().command.as_ref()
            ));
        }
    }
}

fn run_command(command: Command, config: Config, boot: Instant) -> anyhow::Result<()> {
    let data_dir = &config.server.data_dir;
    match command {
        Command::Profile(_) | Command::Catalogue(_) | Command::Health => {
            unreachable!("handled above")
        }
        Command::Dependency(command) => dependency_command(&config, command),
        Command::Scene(command) => scene_command(&config, command),
        Command::Backup { dir } => backup::backup(data_dir, &dir),
        Command::Temporal { device, value } => temporal_command(&config, &device, value),
        Command::Press { point, request_id } => press(&config, &point, request_id.as_deref()),
        Command::Timer {
            device,
            operation,
            request_id,
        } => timer_command(&config, &device, operation, request_id.as_deref()),
        Command::Counter {
            device,
            operation,
            request_id,
        } => {
            let operation = match operation {
                CounterAction::Increment => "increment",
                CounterAction::Reset => "reset",
            };
            send_operation(
                &config,
                &format!("{device}/{operation}"),
                request_id.as_deref(),
                "moli-os counter",
            )
        }
        Command::Restore { dir, force, .. } => backup::restore(data_dir, &dir, force),
        Command::Tuya(TuyaCommand::Import {
            instance,
            devices_file,
        }) => tuya_import(&config, &instance, devices_file),
        Command::Energy(EnergyCommand::Import) => energy_import(&config),
        Command::Energy(EnergyCommand::Demo { days }) => energy_demo(&config, days),
        Command::CheckConfig => {
            for driver in &config.drivers {
                build_driver(driver, &config.server.data_dir)?;
            }
            println!("configuration OK ({} driver(s))", config.drivers.len());
            Ok(())
        }
        Command::Secrets(SecretsCommand::Forget { instance, name }) => {
            let key = master_key(&config.server.data_dir, false)?.context(
                "no master key (MOLI_MASTER_KEY[_FILE], or master.key in the data directory)",
            )?;
            let path = config.server.data_dir.join("secrets.enc");
            let secret_name = format!("{instance}/{name}");
            let existed = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?
                .block_on(moli_runtime::forget_secret(&path, &key, &secret_name))?;
            println!(
                "{instance}/{name}: {}",
                if existed { "forgotten" } else { "not found" }
            );
            Ok(())
        }
        Command::Secrets(SecretsCommand::Set { instance, name }) => {
            // Require a pipe so a typed secret never reaches terminal history.
            if std::io::IsTerminal::is_terminal(&std::io::stdin()) {
                bail!(
                    "pipe the value, never type it: read -rs V; printf %s \"$V\" | moli-os secrets set {instance} {name}"
                );
            }
            let key = master_key(&config.server.data_dir, false)?.context(
                "no master key (MOLI_MASTER_KEY[_FILE], or master.key in the data directory)",
            )?;
            let mut value = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut value)?;
            let value = value.trim();
            if value.is_empty() {
                bail!("empty value on standard input");
            }
            let path = config.server.data_dir.join("secrets.enc");
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?
                .block_on(moli_runtime::set_secret(
                    &path,
                    &key,
                    &format!("{instance}/{name}"),
                    value,
                ))?;
            println!(
                "{instance}/{name}: stored ({} characters)",
                value.chars().count()
            );
            Ok(())
        }
        Command::Serve => tokio::runtime::Builder::new_multi_thread()
            .worker_threads(config.server.worker_threads)
            .enable_all()
            .build()?
            .block_on(serve(config, boot)),
    }
}

/// The file that says a data directory is a examples's: only such a directory
/// (or an empty one) is ever emptied.
const DEMO_MARKER: &str = ".moli-demo";

/// A demo house starts as its seed says, every time (`[server] demo_seed`):
/// what visitors changed is gone, the energy past reaches today.
fn demo_fresh(config: &Config) -> anyhow::Result<()> {
    let (true, Some(seed)) = (config.server.demo, &config.server.demo_seed) else {
        return Ok(());
    };
    let data = &config.server.data_dir;
    std::fs::create_dir_all(data).with_context(|| format!("cannot create {}", data.display()))?;
    let entries = std::fs::read_dir(data)?.collect::<Result<Vec<_>, _>>()?;
    let empty = entries.iter().all(|entry| {
        entry.file_name() == backup::STORAGE_LOCK || recent::is_unused_tmp(&entry.path())
    });
    if !empty && !data.join(DEMO_MARKER).exists() {
        bail!(
            "{} holds data that is not a demo's (no {DEMO_MARKER}): it is never emptied",
            data.display()
        );
    }
    for entry in entries {
        if entry.file_name() == backup::STORAGE_LOCK {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            std::fs::remove_dir_all(&path)?;
        } else {
            std::fs::remove_file(&path)?;
        }
    }
    std::fs::write(
        data.join(DEMO_MARKER),
        "a demo house: emptied at every start
",
    )?;
    for entry in
        std::fs::read_dir(seed).with_context(|| format!("cannot read {}", seed.display()))?
    {
        let entry = entry?;
        if entry.file_type()?.is_file() && entry.file_name() != backup::STORAGE_LOCK {
            std::fs::copy(entry.path(), data.join(entry.file_name()))?;
        }
    }
    if config.energy.is_some() {
        energy_demo(config, 400)?;
    }
    tracing::info!(seed = %seed.display(), "demo house reset");
    Ok(())
}

async fn serve(config: Config, boot: Instant) -> anyhow::Result<()> {
    // Install cooperative handling before the fixture core can admit storage work.
    #[cfg(unix)]
    let module_signals = if config.modules.is_some() {
        Some(modules::StopSignals::install()?)
    } else {
        None
    };
    demo_fresh(&config)?;
    let language = moli_api::settings::language(&config.server.data_dir)
        .unwrap_or_else(|| config.server.language.clone());
    if !moli_i18n::set_language(&language) {
        tracing::warn!(%language, "unknown language: Moli speaks {}", moli_i18n::FALLBACK);
    }
    let hub = open_hub(&config)?;
    let cancel = CancellationToken::new();
    let prepared_home_assistant = prepare_home_assistant(&config, &hub).await?;
    let mut tasks = Vec::new();
    let mut recorder = None;
    let mut metering = None;
    let mut saver = None;
    let mut automating = None;
    let mut module_runtime = None;
    // Every handle is retained outside the fallible startup/serve future.
    // Its failure still closes admission and joins admitted business work.
    let serving = async {
        let mut recent = recent::open(&config).await;
        // History first: it must be listening before drivers publish anything.
        let (history, recording) = recent::start_history(&config, &hub, &mut recent, &cancel)?;
        recorder = recording;
        // Energy too: a reading missed is energy filed in the wrong hour.
        let (energy, measuring) = recent::start_energy(&config, &hub, &mut recent, &cancel)?;
        metering = measuring;
        tasks.extend(recent::export(&config, &hub, &mut recent, &cancel));
        tasks.extend(recent::watch(&recent, &cancel));
        // Bind and read the PIN before starting any module actor.
        let listener = tokio::net::TcpListener::bind(config.server.listen).await
            .with_context(|| format!("cannot listen on {}", config.server.listen))?;
        let ui_pin = from_env_or_file("MOLI_UI_PIN")?.as_deref().map(moli_api::UiPin::new);
        module_runtime = modules::start(&config, &hub, &cancel).await?;
        let (drivers, gates) = spawn_drivers(&config, &hub, &cancel, prepared_home_assistant)?;
        tasks.extend(drivers);
        if let Some(task) = start_timer_scheduler(&config, &hub, &cancel) { tasks.push(task); }
        tasks.extend(spawn_house_drivers(&config, &hub, energy.as_ref(), &cancel));
        let (household, whereabouts) = spawn_household(&config, &hub, gates.phones.clone(), &cancel);
        tasks.push(whereabouts);
        saver = Some(housekeeping(&hub, &cancel));
        let (assistant, automations, task) = start_brains(
            &config, &hub, energy.as_ref(), history.as_ref(), &cancel,
        ).await?;
        automating = Some(task);
        let surfaces = moli_api::Options {
            mqtt: module_runtime.as_ref().map(|running| running.gateway.clone()),
            allowed_hosts: config.server.allowed_hosts.clone(), ui_pin, history, recent,
            bench_path: Some(config.server.data_dir.join("bench.json")), energy,
            home_path: Some(config.server.data_dir.join("home.json")), assistant,
            automations: Some(automations), access: config.server.access.clone(),
            demo: config.server.demo, household: Some(household), weather: weather(&config),
            ..gates.into_api_options()
        };
        tracing::info!(listen=%config.server.listen,drivers=tasks.len(),boot_ms=boot.elapsed().as_millis(),"moli-os ready");
        if config.modules.is_some() { println!("MOLI_V7_READY core"); }
        let signalled = async move {
            #[cfg(unix)]
            if let Some(signals) = module_signals { signals.wait().await; } else { wait_for_signal().await; }
            #[cfg(not(unix))]
            wait_for_signal().await;
        };
        axum::serve(listener, moli_api::router(hub.clone(), cancel.clone(), &surfaces)
            .into_make_service_with_connect_info::<std::net::SocketAddr>())
            .with_graceful_shutdown(graceful_shutdown(cancel.clone(), signalled)).await?;
        Ok::<_, anyhow::Error>(())
    }.await;
    cancel.cancel();
    let module_result = if let Some(running) = module_runtime {
        running.stop().await
    } else {
        Ok(())
    };
    for task in tasks {
        let _ = task.await;
    }
    if let Some(task) = saver {
        let _ = task.await;
    }
    if let Some(task) = automating {
        let _ = task.await;
    }
    if let Some(task) = recorder {
        stop_history(task).await;
    }
    if let Some(task) = metering {
        let _ = task.await;
    }
    let persisted = hub.persist_state().await.context("final state cache write");
    serving?;
    module_result?;
    persisted.map(|_| ())
}

/// Opens the hub's state files and encrypted vault before drivers start.
fn open_hub(config: &Config) -> anyhow::Result<Hub> {
    // The master key comes from the environment (a secrets manager), or a
    // new house's key file.
    let secrets = master_key(&config.server.data_dir, true)?
        .map(|key| (config.server.data_dir.join("secrets.enc"), key));
    if secrets.is_none() {
        tracing::warn!("no master key: drivers cannot persist pairing credentials");
    }
    Hub::new(HubOptions {
        labels_path: Some(config.server.data_dir.join("labels.toml")),
        state_path: Some(config.server.data_dir.join("state.json")),
        button_state_path: Some(config.server.data_dir.join("button-occurrences.json")),
        counter_state_path: Some(config.server.data_dir.join("helper-counters.json")),
        timer_state_path: Some(config.server.data_dir.join("helper-timers.json")),
        temporal_state_path: Some(config.server.data_dir.join("helper-datetimes.json")),
        dependency_state_path: Some(config.server.data_dir.join("dependencies.json")),
        duration_state_path: Some(config.server.data_dir.join("durations.json")),
        journal_path: Some(config.server.data_dir.join("journal.jsonl")),
        addresses_path: Some(config.server.data_dir.join("addresses.json")),
        secrets,
        guard: config.guard.policy()?,
        ..HubOptions::default()
    })
    .context("cannot open the data directory (labels, journal, secrets)")
}

/// The sky over the house (the dashboard's forecast and weather map):
/// where the assistant places it, else the automations (for the sun).
fn weather(config: &Config) -> Option<moli_weather::Weather> {
    let assistant = config.assistant.as_ref();
    let latitude = assistant
        .and_then(|a| a.latitude)
        .or(config.automations.latitude);
    let longitude = assistant
        .and_then(|a| a.longitude)
        .or(config.automations.longitude);
    // The demo house sits nowhere: no sky from the outside world.
    if config.server.demo {
        return None;
    }
    latitude.zip(longitude).map(|(lat, lon)| {
        moli_weather::Weather::new(lat, lon, Some(config.server.data_dir.clone()))
    })
}

/// The automations engine, and Moli (who drafts them and writes their
/// messages).
async fn start_brains(
    config: &Config,
    hub: &Hub,
    energy: Option<&moli_energy::Energy>,
    history: Option<&moli_history::History>,
    cancel: &CancellationToken,
) -> anyhow::Result<(
    Option<moli_assistant::Assistant>,
    moli_automation::Automations,
    tokio::task::JoinHandle<()>,
)> {
    let (automations, task) = moli_automation::Automations::start(
        hub,
        config.automations.clone(),
        Some(&config.server.data_dir),
        cancel.clone(),
    )
    .await
    .context("cannot load the automations")?;
    let assistant = start_assistant(config, hub, energy, history)?;
    if let Some(moli) = &assistant {
        moli.set_automations(automations.clone());
        automations.set_writer(Arc::new(moli.clone()));
        // The voice satellites (already running) find Moli from now on.
        hub.set_voice_brain(Arc::new(moli.clone()));
        moli.start_recap();
    }
    Ok((assistant, automations, task))
}

/// The home's own assistant: always there (without `[assistant]`, with its
/// defaults), waiting for a key given from the dashboard if it has none.
fn start_assistant(
    config: &Config,
    hub: &Hub,
    energy: Option<&moli_energy::Energy>,
    history: Option<&moli_history::History>,
) -> anyhow::Result<Option<moli_assistant::Assistant>> {
    let mut settings = config.assistant.clone().unwrap_or_default();
    // The forecast's location: the one the automations already know.
    if settings.latitude.zip(settings.longitude).is_none() {
        settings.latitude = config.automations.latitude;
        settings.longitude = config.automations.longitude;
    }
    let moli = moli_assistant::Assistant::new(
        hub.clone(),
        energy.cloned(),
        history.cloned(),
        Some(config.server.data_dir.join("home.json")),
        settings,
    )
    .context("[assistant]")?;
    moli.load_voice_prefs(config.server.data_dir.join("assistant.json"));
    moli.open_exchanges(config.server.data_dir.join("assistant-exchanges.jsonl"));
    moli.open_recordings(config.server.data_dir.join("recordings"));
    Ok(Some(moli))
}

/// `moli-os tuya import`: keys into the encrypted store, the rest into the
/// devices file.
fn tuya_import(
    config: &Config,
    instance: &str,
    devices_file: Option<std::path::PathBuf>,
) -> anyhow::Result<()> {
    if std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        bail!("pipe the export in: it holds local keys, never type or paste them");
    }
    let key = master_key(&config.server.data_dir, false)?
        .context("no master key (MOLI_MASTER_KEY[_FILE], or master.key in the data directory)")?;
    let devices_file = devices_file.unwrap_or_else(|| config.server.data_dir.join("tuya.json"));
    let import: moli_tuya::ImportFile = serde_json::from_reader(std::io::stdin().lock())
        .context("invalid import (expected the JSON of tuya-export.py)")?;
    let existing = match std::fs::read(&devices_file) {
        Ok(bytes) => Some(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let (file, keys) = moli_tuya::merge_import(import, existing);
    let path = config.server.data_dir.join("secrets.enc");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    for (name, value) in &keys {
        runtime.block_on(moli_runtime::set_secret(
            &path,
            &key,
            &format!("{instance}/{name}"),
            value,
        ))?;
    }
    let text = serde_json::to_string_pretty(&file)?;
    std::fs::write(&devices_file, text + "\n")
        .with_context(|| format!("cannot write {}", devices_file.display()))?;
    println!(
        "{} devices filed in {}, {} local keys stored (encrypted)",
        file.devices.len(),
        devices_file.display(),
        keys.len()
    );
    Ok(())
}

/// `moli-os energy import`: hourly history from elsewhere (HA statistics).
fn energy_import(config: &Config) -> anyhow::Result<()> {
    let energy = config
        .energy
        .as_ref()
        .context("no [energy] section in the configuration")?;
    let mut rows = Vec::new();
    for (n, line) in std::io::stdin().lines().enumerate() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        rows.push(
            serde_json::from_str::<moli_energy::ImportRow>(&line)
                .with_context(|| format!("line {}", n + 1))?,
        );
    }
    let report = if config.storage.hot_backend == moli_history::HotBackend::Turso {
        recent::import(config, &rows)?
    } else {
        moli_energy::import(&config.server.data_dir.join("energy.db"), energy, &rows)?
    };
    println!(
        "{} hours imported, {} priced, {} skipped (known or recorded live), {} invalid",
        report.inserted, report.repriced, report.skipped, report.invalid
    );
    Ok(())
}

fn energy_demo(config: &Config, days: u32) -> anyhow::Result<()> {
    if !config.server.demo {
        bail!("a made-up past is for a demo house only ([server] demo = true)");
    }
    let energy = config
        .energy
        .as_ref()
        .context("no [energy] section in the configuration")?;
    let tz = jiff::tz::TimeZone::get(&energy.timezone)?;
    let meters: Vec<String> = energy.meters.iter().map(|m| m.id.clone()).collect();
    let rows: Vec<moli_energy::ImportRow> =
        moli_demo::history::history(&meters, &tz, jiff::Timestamp::now(), days)
            .into_iter()
            .map(|(meter, hour, kwh)| moli_energy::ImportRow { meter, hour, kwh })
            .collect();
    let report = if config.storage.hot_backend == moli_history::HotBackend::Turso {
        recent::import(config, &rows)?
    } else {
        moli_energy::import(&config.server.data_dir.join("energy.db"), energy, &rows)?
    };
    println!(
        "{} hours imported, {} skipped (known or recorded live)",
        report.inserted, report.skipped
    );
    Ok(())
}

const HOUSEKEEPING: std::time::Duration = std::time::Duration::from_secs(15);
/// State cache flush every 4 housekeeping rounds (one minute).
const STATE_FLUSH_ROUNDS: u32 = 4;
/// The master key, from `MOLI_MASTER_KEY_FILE` (preferred: a tmpfs file,
/// never on disk) or `MOLI_MASTER_KEY`; else a new house's key file,
/// `master.key` in the data directory. `serve` creates that file when there
/// is no key at all and no secret yet (a store encrypted with an unknown key
/// never gets a new one). It never goes into a backup: keep a copy elsewhere.
fn master_key(data_dir: &std::path::Path, create: bool) -> anyhow::Result<Option<MasterKey>> {
    if let Some(key) = from_env_or_file("MOLI_MASTER_KEY")? {
        return Ok(Some(MasterKey::new(key)));
    }
    let path = data_dir.join("master.key");
    match std::fs::read_to_string(&path) {
        Ok(key) if key.trim().is_empty() => {
            bail!(
                "{} is empty: put the house's key back (a new one would not open its secrets)",
                path.display()
            )
        }
        Ok(key) => return Ok(Some(MasterKey::new(key.trim().to_owned()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
    }
    if !create {
        return Ok(None);
    }
    if data_dir.join("secrets.enc").exists() {
        tracing::warn!(
            "secrets.enc exists but no master key: give MOLI_MASTER_KEY[_FILE] (a new key would not open it)"
        );
        return Ok(None);
    }
    let key = MasterKey::generate()?;
    if let Err(e) =
        std::fs::create_dir_all(data_dir).and_then(|()| write_private(&path, key.expose_for_file()))
    {
        // Moli still starts, without a store (as before a key existed).
        tracing::warn!(path = %path.display(), error = %e, "no master key written: secrets cannot be kept");
        return Ok(None);
    }
    tracing::warn!(
        path = %path.display(),
        "{}",
        moli_i18n::tr!("serveur.coffre.nouvelle_cle")
    );
    Ok(Some(key))
}

/// A new file only its owner can read, whole or absent (a power cut never
/// leaves an empty key): written aside, synced, then linked into place,
/// never over an existing one.
fn write_private(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    let aside = path.with_extension("new");
    let _ = std::fs::remove_file(&aside);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options.open(&aside).and_then(|mut file| {
        std::io::Write::write_all(&mut file, text.as_bytes())?;
        file.sync_all()
    });
    let linked = written.and_then(|()| {
        std::fs::hard_link(&aside, path).or_else(|e| {
            // Some shared folders have no hard links: a rename, still never
            // over an existing key.
            if path.exists() {
                Err(e)
            } else {
                std::fs::rename(&aside, path)
            }
        })
    });
    let _ = std::fs::remove_file(&aside);
    linked
}

/// Whether the configuration's folder holds no house yet (a wrong path next
/// to a house's data must fail, never start an empty house beside it).
fn fresh(config: &std::path::Path) -> bool {
    let dir = config
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    ![
        "secrets.enc",
        "state.json",
        "history.db",
        "moli.db",
        "journal.jsonl",
        "master.key",
    ]
    .iter()
    .any(|f| dir.join(f).exists())
}

/// A secret from `{NAME}_FILE` (preferred: a tmpfs file) or `{NAME}`.
fn from_env_or_file(name: &str) -> anyhow::Result<Option<String>> {
    if let Ok(path) = std::env::var(format!("{name}_FILE")) {
        let value = std::fs::read_to_string(&path)
            .with_context(|| format!("cannot read {name} file {path}"))?;
        return Ok(Some(value.trim().to_owned()));
    }
    Ok(std::env::var(name).ok())
}

fn profile_command(command: &ProfileCommand, config_path: &std::path::Path) -> anyhow::Result<()> {
    match command {
        ProfileCommand::List => {
            for (id, _) in moli_profile::BUILTIN {
                println!("{id}");
            }
        }
        ProfileCommand::Check { profile } => {
            let (compiled, file) = moli_profile::open(profile)?;
            print_profile(&compiled, file.as_ref());
        }
        ProfileCommand::Trust { profile } => {
            let (compiled, file) = moli_profile::open(profile)?;
            let Some(file) = file else {
                bail!(
                    "{profile} is built in: it ships reviewed with the binary, nothing to approve"
                );
            };
            let config = Config::load(config_path)?;
            let lease = backup::StorageLease::writer(&config.server.data_dir)?;
            let config = Config::load(config_path)?;
            ensure!(
                lease.covers(&config.server.data_dir)?,
                "{}",
                moli_i18n::tr!("backup.changed")
            );
            print_profile(&compiled, Some(&file));
            let trust_file = config.server.data_dir.join(moli_profile::TRUST_FILE);
            let recorded = moli_profile::trust(&trust_file, &file).with_context(|| {
                format!("cannot record the approval in {}", trust_file.display())
            })?;
            let what = match recorded {
                moli_profile::Recorded::Added => "approved",
                moli_profile::Recorded::Replaced => {
                    "approved (the previous version of this file no longer is)"
                }
                moli_profile::Recorded::AlreadyTrusted => "already approved",
            };
            println!(
                "{what}: sha256 {} in {}. Restart moli-os.",
                file.sha256,
                trust_file.display()
            );
        }
    }
    Ok(())
}

/// What a profile reads and writes, every path in full: what a human
/// approves.
fn print_profile(compiled: &moli_profile::Compiled, file: Option<&moli_profile::ProfileFile>) {
    println!("✓ {} — {}", compiled.meta.id, compiled.meta.name);
    if let Some(file) = file {
        println!("  file    {}", file.path);
        println!("  sha256  {}", file.sha256);
    }
    let scheme = if compiled.meta.https { "https" } else { "http" };
    match &compiled.meta.host {
        Some(host) => println!("  host    {scheme}://{host}"),
        None => println!("  host    {scheme}, the instance's `host`"),
    }
    if let Some(secret) = &compiled.meta.secret {
        println!("  secret  {secret} (from the encrypted store, sent to that host only)");
    }
    if !compiled.vars.is_empty() {
        let vars: Vec<&str> = compiled.vars.iter().map(String::as_str).collect();
        println!("  needs vars: {}", vars.join(", "));
    }
    for r in &compiled.requests {
        let method = match &r.call {
            moli_profile::Call::Get => "GET".to_owned(),
            moli_profile::Call::Meross { namespace, .. } => {
                format!("POST (meross GET {namespace})")
            }
        };
        println!(
            "  request {:<10} every {:>5}s  {:?}  {method} {}",
            r.id,
            r.every.as_secs(),
            r.format,
            r.path
        );
        for (name, value) in &r.headers {
            println!("          header {name}: {value}");
        }
    }
    for p in &compiled.points {
        let unit = p
            .spec
            .unit
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default();
        println!(
            "  point   {:<20} {:<12} {:<6} {:?}",
            p.spec.key,
            format!("{:?}", p.spec.semantic),
            unit,
            p.spec.kind
        );
    }
    if compiled.writes.is_empty() {
        println!("  writes: none (read-only)");
        return;
    }
    println!("  writes (each one is a command: guard and journal apply):");
    for w in &compiled.writes {
        println!("  write   {:<20} GET {}", w.key, w.path);
        if let Some(i) = w.refresh {
            println!("          then reads {}", compiled.requests[i].id);
        }
        if let Some(expect) = &w.expect {
            println!("          done only if the answer contains {expect:?}");
        }
    }
}

/// Every 15 s: held orders nobody decided on expire; last known values are
/// flushed (only when changed) every minute.
fn housekeeping(hub: &Hub, cancel: &CancellationToken) -> tokio::task::JoinHandle<()> {
    let (hub, cancel) = (hub.clone(), cancel.clone());
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(HOUSEKEEPING);
        let mut rounds = 0u32;
        let mut unmatched: Vec<String> = Vec::new();
        loop {
            tokio::select! {
                () = cancel.cancelled() => break,
                _ = tick.tick() => {}
            }
            hub.expire_approvals();
            rounds = rounds.wrapping_add(1);
            // Logged once per change, not every round.
            let lost = hub.unmatched_protected_rooms();
            // (Skip the first round: drivers are still loading.)
            if rounds > 1 && lost != unmatched {
                if !lost.is_empty() {
                    tracing::warn!(rooms = ?lost, "protected rooms match no device: protection not applying");
                }
                unmatched = lost;
            }
            if !rounds.is_multiple_of(STATE_FLUSH_ROUNDS) {
                continue;
            }
            if let Err(e) = hub.persist_state().await {
                tracing::warn!(error = %e, "state cache not written");
            }
        }
    })
}

/// Waits for the history's last batch and the retention floors queued.
async fn stop_history(recorder: moli_history::Recorder) {
    if let Ok(Err(e)) = recorder.await {
        tracing::error!(error = %e, "history stopped with floors not written: purges suspended");
    }
}

/// History: every change, kept by its policy (`[storage]`; `history_days`
/// days without one, 0 disables it).
fn start_history(
    config: &Config,
    hub: &Hub,
    hot: Option<&Arc<moli_storage::HotStore>>,
    cancel: &CancellationToken,
) -> anyhow::Result<Option<(moli_history::History, moli_history::Recorder)>> {
    if config.server.history_days == 0 {
        return Ok(None);
    }
    let (filter, retention) = config
        .storage
        .compile(config.server.history_days)
        .map_err(anyhow::Error::msg)?;
    let options = moli_history::Options {
        path: config.server.data_dir.join("history.db"),
        filter,
        retention,
    };
    let started = if config.storage.hot_backend == moli_history::HotBackend::Turso {
        let Some(hot) = hot else {
            return Ok(None);
        };
        moli_history::History::start_hot(hub, &options, hot.clone(), cancel.clone())
    } else {
        moli_history::History::start(hub, &options, cancel.clone())
    }
    .context("cannot open the history database")?;
    Ok(Some(started))
}

/// Every driver kind this binary builds (`[[driver]] kind`): what the
/// catalogue checks packages against, without building anything. A kind
/// missing here is unknown, whatever `build_driver`'s match says.
const KINDS: &[&str] = &[
    "alexa",
    "androidtv",
    "ariston",
    "asuswrt",
    "bambu",
    "cast",
    "demo",
    "esphome",
    "frigate",
    "helpers",
    "host",
    "home-assistant",
    "huawei-lte",
    "hue",
    "igd",
    "ipp",
    "landroid",
    "moonraker",
    "netatmo",
    "netgear",
    "nuki",
    "overkiz",
    "philips",
    "phones",
    "presence",
    "profile",
    "reolink",
    "reservations",
    "roborock",
    "samsung",
    "sonos",
    "tapo",
    "telegram",
    "tuya",
    "twinkly",
    "voltalis",
    "wyoming",
    "z2m",
];

/// Every enabled driver, running. The phones driver and the API share its
/// gateway (pairing, reports): returned along.
/// The devices Moli runs for the house itself: the light fixtures (D12)
/// and the « Énergie » figures as points, for automations.
fn spawn_house_drivers(
    config: &Config,
    hub: &Hub,
    energy: Option<&moli_energy::Energy>,
    cancel: &CancellationToken,
) -> Vec<tokio::task::JoinHandle<()>> {
    let mut tasks = Vec::new();
    if !config.fixtures.is_empty() {
        tasks.push(spawn_driver(
            hub,
            InstanceId::from(moli_lights::INSTANCE),
            Arc::new(moli_lights::Fixtures::new(
                hub.clone(),
                config.fixtures.clone(),
            )),
            cancel.clone(),
        ));
    }
    if let Some(energy) = energy {
        tasks.push(spawn_driver(
            hub,
            InstanceId::from(moli_energy::points::INSTANCE),
            Arc::new(moli_energy::points::Points::new(energy.clone())),
            cancel.clone(),
        ));
    }
    tasks
}

/// The household's people (`data/people.json`), and the driver that says
/// where each one is (`personnes:*`).
fn spawn_household(
    config: &Config,
    hub: &Hub,
    phones: Option<moli_phones::Gateway>,
    cancel: &CancellationToken,
) -> (moli_api::Household, tokio::task::JoinHandle<()>) {
    let owners = config
        .server
        .access
        .as_ref()
        .map(|a| a.owners.clone())
        .unwrap_or_default();
    let household = moli_api::Household::open(hub, Some(&config.server.data_dir), &owners);
    let task = spawn_driver(
        hub,
        InstanceId::from(moli_api::PEOPLE_INSTANCE),
        household.whereabouts(hub, phones),
        cancel.clone(),
    );
    (household, task)
}

#[derive(Default)]
struct PreparedHomeAssistant {
    drivers: std::collections::BTreeMap<String, Arc<dyn Driver>>,
    gateways: std::collections::BTreeMap<String, HomeAssistantGateway>,
}

/// Open the single migration registry and build every HA gateway before any
/// driver task can publish or receive a physical command.
async fn prepare_home_assistant(
    config: &Config,
    hub: &Hub,
) -> anyhow::Result<PreparedHomeAssistant> {
    let mut configs = Vec::new();
    let mut installations = std::collections::BTreeSet::new();
    let mut native_owners = std::collections::BTreeMap::<InstanceId, String>::new();

    for driver in config
        .drivers
        .iter()
        .filter(|driver| driver.enabled != Some(false) && driver.kind == "home-assistant")
    {
        let options: HomeAssistantConfig =
            driver.options.clone().try_into().map_err(|_| {
                anyhow::anyhow!(moli_i18n::tr!("home_assistant.status.configuration"))
            })?;
        let options = options
            .validate()
            .map_err(|_| anyhow::anyhow!(moli_i18n::tr!("home_assistant.status.configuration")))?;
        ensure!(
            installations.insert(options.installation.clone()),
            "{}",
            moli_i18n::tr!("home_assistant.status.configuration")
        );

        // Reject duplicate native references instead of relying on Config's
        // normalization, and require each owner to be a running Overkiz driver.
        if let Some(native) = driver
            .options
            .get("native_instances")
            .and_then(toml::Value::as_array)
            && native.len() != options.native_instances.len()
        {
            bail!("{}", moli_i18n::tr!("home_assistant.status.configuration"));
        }
        for instance in &options.native_instances {
            let Some(native) = config
                .drivers
                .iter()
                .find(|candidate| candidate.id == instance.as_str())
            else {
                bail!("{}", moli_i18n::tr!("home_assistant.status.configuration"));
            };
            ensure!(
                native.kind == "overkiz" && native.enabled != Some(false),
                "{}",
                moli_i18n::tr!("home_assistant.status.configuration")
            );
            if native_owners
                .insert(instance.clone(), driver.id.clone())
                .is_some()
            {
                bail!("{}", moli_i18n::tr!("home_assistant.status.configuration"));
            }
            // This must precede Registry::open and every driver startup.
            hub.manage_write_instance(instance);
        }
        // Exercise the public validation-only constructor at the same startup
        // boundary used by configured integrations.
        let _validated = moli_home_assistant::HomeAssistant::new(options.clone())
            .map_err(|_| anyhow::anyhow!(moli_i18n::tr!("home_assistant.status.configuration")))?;
        configs.push((driver.id.clone(), options));
    }

    // Always reopen the one durable registry: an old migration file must keep
    // its native devices fenced even after the bridge is removed from config.
    let registry =
        MigrationRegistry::open(hub.clone(), config.server.data_dir.join("migration.json"))
            .await
            .map_err(|_| anyhow::anyhow!(moli_i18n::tr!("home_assistant.api.unavailable")))?;

    let mut prepared = PreparedHomeAssistant::default();
    for (instance, options) in configs {
        let gateway = HomeAssistantGateway::new(&options, hub.clone(), registry.clone()).map_err(
            |error| {
                let key = match error.code() {
                    "unavailable" => "home_assistant.status.unavailable",
                    "unsupported" => "home_assistant.status.unsupported",
                    _ => "home_assistant.status.configuration",
                };
                anyhow::anyhow!(moli_i18n::tr!(key))
            },
        )?;
        let driver = moli_home_assistant::HomeAssistant::with_gateway(options, gateway)
            .map_err(|_| anyhow::anyhow!(moli_i18n::tr!("home_assistant.status.configuration")))?;
        let gateway = driver
            .gateway()
            .context("prepared Home Assistant driver has no gateway")?;
        prepared.gateways.insert(instance.clone(), gateway);
        prepared.drivers.insert(instance, Arc::new(driver));
    }
    Ok(prepared)
}

/// What some drivers share with the API: the phones' pairing and reports,
/// the computers' agents.
#[derive(Default)]
struct Gateways {
    cast: std::collections::BTreeMap<String, moli_cast::gateway::Gateway>,
    androidtv: std::collections::BTreeMap<String, moli_androidtv_driver::pairing::PairingGateway>,
    home_assistant: std::collections::BTreeMap<String, HomeAssistantGateway>,
    phones: Option<moli_phones::Gateway>,
    machines: Option<moli_host::agents::Agents>,
    netatmo: std::collections::BTreeMap<InstanceId, moli_api::NetatmoEndpoint>,
}

impl Gateways {
    /// The API handles shared by enabled drivers.
    fn into_api_options(self) -> moli_api::Options {
        moli_api::Options {
            androidtv: self.androidtv,
            cast: self.cast,
            home_assistant: self.home_assistant,
            machines: self.machines,
            netatmo: self.netatmo,
            phones: self.phones,
            ..moli_api::Options::default()
        }
    }
}

fn spawn_drivers(
    config: &Config,
    hub: &Hub,
    cancel: &CancellationToken,
    mut prepared_home_assistant: PreparedHomeAssistant,
) -> anyhow::Result<(Vec<tokio::task::JoinHandle<()>>, Gateways)> {
    let mut tasks = Vec::new();
    let mut prepared_native = Vec::new();
    let mut gates = Gateways::default();
    let mut deferred_home_assistant = Vec::new();
    let cast_owners = cast_ownership(config);
    for driver in config.drivers.iter().filter(|d| d.enabled != Some(false)) {
        let context = || format!("driver {:?} options", driver.id);
        let built: Arc<dyn Driver> = match driver.kind.as_str() {
            "home-assistant" => {
                let instance = driver.id.clone();
                let gateway = prepared_home_assistant
                    .gateways
                    .remove(&instance)
                    .context("Home Assistant gateway was not prepared before startup")?;
                let driver = prepared_home_assistant
                    .drivers
                    .remove(&instance)
                    .context("Home Assistant driver was not prepared before startup")?;
                gates.home_assistant.insert(instance, gateway);
                driver
            }
            "androidtv" => {
                let options = driver.options.clone().try_into().with_context(context)?;
                let tv = moli_androidtv_driver::AndroidTv::new(options)?;
                gates.androidtv.insert(driver.id.clone(), tv.gateway());
                Arc::new(tv)
            }
            "cast" => {
                let options = driver.options.clone().try_into().with_context(context)?;
                let cast = moli_cast::Cast::with_ownership(options, cast_owners.clone())?;
                gates.cast.insert(driver.id.clone(), cast.gateway());
                Arc::new(cast)
            }
            "netatmo" => {
                let (native, endpoint) = netatmo_driver(driver)?;
                gates
                    .netatmo
                    .insert(InstanceId::from(driver.id.as_str()), endpoint);
                Arc::new(native)
            }
            "phones" => {
                let options = driver.options.clone().try_into().with_context(context)?;
                let (gateway, phones_driver) = moli_phones::open(options, &config.server.data_dir)?;
                gates.phones = Some(gateway);
                Arc::new(phones_driver)
            }
            "host" => {
                let options = driver.options.clone().try_into().with_context(context)?;
                let (agents, host) = moli_host::open(options);
                gates.machines = Some(agents);
                Arc::new(host)
            }
            _ => build_driver(driver, &config.server.data_dir)?,
        };
        if driver.kind == "home-assistant" {
            deferred_home_assistant.push((driver.id.clone(), built));
        } else {
            prepared_native.push((InstanceId::from(driver.id.as_str()), built));
        }
    }
    // Finish fallible construction before creating the first actor, so a
    // later invalid configuration cannot detach already-started drivers.
    for (instance, driver) in prepared_native {
        tasks.push(spawn_driver(hub, instance, driver, cancel.clone()));
    }
    // The MQTT bridge only starts after its native owners have registered with
    // the Hub, so an early HA message cannot target an absent driver queue.
    for (instance, driver) in deferred_home_assistant {
        tasks.push(spawn_driver(
            hub,
            InstanceId::from(instance.as_str()),
            driver,
            cancel.clone(),
        ));
    }
    Ok((tasks, gates))
}

/// Reserve configured TV hosts before starting any Cast actor. This never
/// probes the network or transfers an existing driver's ownership.
fn cast_ownership(config: &Config) -> moli_cast::ownership::Ownership {
    let owners = moli_cast::ownership::Ownership::default();
    for driver in config
        .drivers
        .iter()
        .filter(|driver| driver.enabled != Some(false))
    {
        if matches!(driver.kind.as_str(), "androidtv" | "philips" | "samsung")
            && let Some(host) = driver.options.get("host").and_then(toml::Value::as_str)
        {
            let _ = owners.reserve_external("", host);
        }
        if driver.kind == "cast"
            && let Some(ids) = driver
                .options
                .get("external_ids")
                .and_then(toml::Value::as_array)
        {
            for id in ids.iter().filter_map(toml::Value::as_str) {
                let _ = owners.reserve_external(&id.replace('-', ""), "");
            }
        }
    }
    owners
}

/// Configuration checking and startup use the same callback identity rules.
/// Constructing the driver and its endpoint performs no network operation.
fn netatmo_driver(
    config: &DriverConfig,
) -> anyhow::Result<(moli_netatmo::Netatmo, moli_api::NetatmoEndpoint)> {
    let options: moli_netatmo::Config = config
        .options
        .clone()
        .try_into()
        .with_context(|| format!("driver {:?} options", config.id))?;
    let invalid = || anyhow::anyhow!(moli_i18n::tr!("netatmo.status.configuration"));
    options
        .callback(&InstanceId::from(config.id.as_str()))
        .map_err(|_| invalid())?;
    let origin = options.public_origin.clone();
    let native = moli_netatmo::Netatmo::new(options).map_err(|_| invalid())?;
    let endpoint =
        moli_api::NetatmoEndpoint::new(native.gateway(), origin).map_err(|_| invalid())?;
    Ok((native, endpoint))
}

fn build_driver(
    config: &DriverConfig,
    data_dir: &std::path::Path,
) -> anyhow::Result<Arc<dyn Driver>> {
    let context = || format!("driver {:?} options", config.id);
    if !KINDS.contains(&config.kind.as_str()) {
        bail!(
            "unknown driver kind {:?} (driver {:?}; known: {})",
            config.kind,
            config.id,
            KINDS.join(", ")
        );
    }
    Ok(match config.kind.as_str() {
        "alexa" => Arc::new(moli_alexa::Alexa::new(
            config.options.clone().try_into().with_context(context)?,
        )),
        "androidtv" => Arc::new(moli_androidtv_driver::AndroidTv::new(
            config.options.clone().try_into().with_context(context)?,
        )?),
        "ariston" => Arc::new(moli_ariston::Ariston::new(
            config.options.clone().try_into().with_context(context)?,
        )),
        "asuswrt" => Arc::new(moli_asuswrt::Asuswrt::new(
            config.options.clone().try_into().with_context(context)?,
        )?),
        "bambu" => Arc::new(moli_bambu::Bambu::new(
            config.options.clone().try_into().with_context(context)?,
        )),
        "cast" => Arc::new(moli_cast::Cast::new(
            config.options.clone().try_into().with_context(context)?,
        )?),
        "demo" => Arc::new(moli_demo::Demo::new(
            config.options.clone().try_into().with_context(context)?,
        )?),
        "esphome" => Arc::new(moli_esphome::Esphome::new(
            config.options.clone().try_into().with_context(context)?,
        )),
        "frigate" => Arc::new(moli_frigate::Frigate::new(
            config.options.clone().try_into().with_context(context)?,
        )),
        "helpers" => Arc::new(moli_helpers::Helpers::new(
            config.options.clone().try_into().with_context(context)?,
        )?),
        "host" => Arc::new(moli_host::Host::new(
            config.options.clone().try_into().with_context(context)?,
        )),
        "huawei-lte" => Arc::new(moli_huawei_lte::HuaweiLte::new(
            config.options.clone().try_into().with_context(context)?,
        )?),
        "hue" => Arc::new(moli_hue::Hue::new(
            config.options.clone().try_into().with_context(context)?,
        )),
        "igd" => Arc::new(moli_igd::Igd::new(
            config.options.clone().try_into().with_context(context)?,
        )),
        "ipp" => Arc::new(moli_ipp::Ipp::new(
            config.options.clone().try_into().with_context(context)?,
        )),
        "landroid" => Arc::new(moli_landroid::Landroid::new(
            config.options.clone().try_into().with_context(context)?,
        )),
        "moonraker" => Arc::new(moli_moonraker::Moonraker::new(
            config.options.clone().try_into().with_context(context)?,
        )),
        _ => build_driver_n_to_z(config, data_dir)?,
    })
}

/// The second alphabetic group keeps each driver factory below the length limit.
fn build_driver_n_to_z(
    config: &DriverConfig,
    data_dir: &std::path::Path,
) -> anyhow::Result<Arc<dyn Driver>> {
    let context = || format!("driver {:?} options", config.id);
    Ok(match config.kind.as_str() {
        "home-assistant" => bail!("Home Assistant drivers require a prepared migration registry"),
        "netatmo" => Arc::new(netatmo_driver(config)?.0),
        "netgear" => Arc::new(moli_netgear::Netgear::new(
            config.options.clone().try_into().with_context(context)?,
        )?),
        "nuki" => Arc::new(moli_nuki::Nuki::new(
            config.options.clone().try_into().with_context(context)?,
        )),
        "overkiz" => Arc::new(moli_overkiz::Overkiz::new(
            config.options.clone().try_into().with_context(context)?,
        )?),
        "philips" => Arc::new(moli_philips::Philips::new(
            config.options.clone().try_into().with_context(context)?,
        )),
        "phones" => Arc::new(
            moli_phones::open(
                config.options.clone().try_into().with_context(context)?,
                data_dir,
            )?
            .1,
        ),
        "presence" => Arc::new(moli_presence::Presence::new(
            config.options.clone().try_into().with_context(context)?,
        )?),
        "profile" => Arc::new(moli_profile::ProfileDriver::new(
            config.options.clone().try_into().with_context(context)?,
            data_dir.join(moli_profile::TRUST_FILE),
        )?),
        "reolink" => Arc::new(moli_reolink::Reolink::new(
            config.options.clone().try_into().with_context(context)?,
        )),
        "reservations" => Arc::new(moli_reservations::Reservations::new(
            config.options.clone().try_into().with_context(context)?,
        )?),
        "roborock" => Arc::new(moli_roborock::Roborock::new(
            config.options.clone().try_into().with_context(context)?,
        )),
        "samsung" => Arc::new(
            moli_samsung::Samsung::new(config.options.clone().try_into().with_context(context)?)
                .with_context(context)?,
        ),
        "sonos" => Arc::new(moli_sonos::Sonos::new(
            config.options.clone().try_into().with_context(context)?,
        )),
        "tapo" => Arc::new(moli_tapo::Tapo::new(
            config.options.clone().try_into().with_context(context)?,
        )),
        "telegram" => Arc::new(moli_telegram::Telegram::new(
            config.options.clone().try_into().with_context(context)?,
        )?),
        "tuya" => Arc::new(moli_tuya::Tuya::new(
            config.options.clone().try_into().with_context(context)?,
        )),
        "twinkly" => Arc::new(moli_twinkly::Twinkly::new(
            config.options.clone().try_into().with_context(context)?,
        )?),
        "voltalis" => Arc::new(moli_voltalis::Voltalis::new(
            config.options.clone().try_into().with_context(context)?,
        )),
        "wyoming" => Arc::new(moli_wyoming::Wyoming::new(
            config.options.clone().try_into().with_context(context)?,
        )?),
        "z2m" => Arc::new(moli_z2m::Z2m::new(
            config.options.clone().try_into().with_context(context)?,
        )),
        other => bail!("driver kind {other:?} is in KINDS but never built"),
    })
}

/// `moli-os health`: the local instance answers, quickly.
fn health() -> anyhow::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let request = moli_net::empty(
        http::Request::builder()
            .method(http::Method::GET)
            .uri("/api/health")
            .header(http::header::HOST, "127.0.0.1"),
    )?;
    let (status, _) = runtime.block_on(moli_net::plain("127.0.0.1", 8790, request))?;
    if !status.is_success() {
        bail!("health: {status}");
    }
    Ok(())
}

fn dependency_command(config: &Config, command: DependencyCommand) -> anyhow::Result<()> {
    let encode = |device: &str| {
        device
            .bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                    char::from(b).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect::<String>()
    };
    let (method, path, body) = match command {
        DependencyCommand::Duration { device } => (
            http::Method::GET,
            format!("/api/durations/{}", encode(&device)),
            serde_json::Value::Null,
        ),
        DependencyCommand::List => (
            http::Method::GET,
            "/api/dependencies".into(),
            serde_json::Value::Null,
        ),
        DependencyCommand::Get { device, kind } => (
            http::Method::GET,
            format!("/api/dependencies/{kind}/{}", encode(&device)),
            serde_json::Value::Null,
        ),
        DependencyCommand::Preview { device, kind } => (
            http::Method::GET,
            format!("/api/dependencies/{kind}/{}/preview", encode(&device)),
            serde_json::Value::Null,
        ),
        DependencyCommand::Draft {
            device,
            kind,
            expected,
            file,
        } => {
            use std::io::Read;
            let mut bytes = Vec::new();
            std::fs::File::open(file)?
                .take(256 * 1024 + 1)
                .read_to_end(&mut bytes)?;
            ensure!(
                bytes.len() <= 256 * 1024,
                "{}",
                moli_i18n::tr!("serveur.dependance.definition")
            );
            let definition: moli_runtime::DependencyDefinition = serde_json::from_slice(&bytes)?;
            (
                http::Method::PUT,
                format!("/api/dependencies/{kind}/{}", encode(&device)),
                serde_json::json!({"expected": expected, "definition": definition}),
            )
        }
    };
    dependency_http(config, method, path, &body)
}

fn scene_command(config: &Config, command: SceneCommand) -> anyhow::Result<()> {
    fn encode(id: &str) -> String {
        id.bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                    char::from(b).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect()
    }
    let (method, path, body) = match command {
        SceneCommand::Preview { device } => (
            http::Method::GET,
            format!("/api/scenes/{}/preview", encode(&device)),
            serde_json::Value::Null,
        ),
        SceneCommand::Status { run } => (
            http::Method::GET,
            format!("/api/scene-runs/{}", encode(&run)),
            serde_json::Value::Null,
        ),
        SceneCommand::Cancel { run } => (
            http::Method::POST,
            format!("/api/scene-runs/{}/cancel", encode(&run)),
            serde_json::json!({}),
        ),
        SceneCommand::Run { device, file } => {
            use std::io::Read;
            let mut bytes = Vec::new();
            std::fs::File::open(file)?
                .take(256 * 1024 + 1)
                .read_to_end(&mut bytes)?;
            ensure!(
                bytes.len() <= 256 * 1024,
                "{}",
                moli_i18n::tr!("serveur.scene.definition")
            );
            let preview: moli_runtime::ScenePreview = serde_json::from_slice(&bytes)?;
            (
                http::Method::POST,
                format!("/api/scenes/{}/run", encode(&device)),
                serde_json::to_value(preview)?,
            )
        }
    };
    dependency_http(config, method, path, &body)
}

fn dependency_http(
    config: &Config,
    method: http::Method,
    path: String,
    body: &serde_json::Value,
) -> anyhow::Result<()> {
    let address = config.server.listen;
    let host = if address.ip().is_unspecified() {
        "127.0.0.1".to_owned()
    } else {
        address.ip().to_string()
    };
    let request = moli_net::json_body(
        http::Request::builder()
            .method(method)
            .uri(path)
            .header("x-moli-origin", "cli")
            .header(http::header::HOST, &host),
        body,
    )?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (status, body) = runtime.block_on(moli_net::plain(&host, address.port(), request))?;
    println!("{}", String::from_utf8_lossy(&body));
    ensure!(
        status.is_success(),
        "{}",
        moli_i18n::tr!("serveur.commande.echouee", status = status.as_u16())
    );
    Ok(())
}

fn press(config: &Config, point: &str, request_id: Option<&str>) -> anyhow::Result<()> {
    send_operation(config, point, request_id, "moli-os press")
}

fn start_timer_scheduler(
    config: &Config,
    hub: &Hub,
    cancel: &CancellationToken,
) -> Option<tokio::task::JoinHandle<()>> {
    let configured = config
        .drivers
        .iter()
        .filter(|driver| driver.enabled != Some(false) && driver.kind == "helpers")
        .any(|driver| {
            driver
                .options
                .get("helper")
                .and_then(toml::Value::as_array)
                .is_some_and(|helpers| {
                    helpers.iter().any(|helper| {
                        helper.get("kind").and_then(toml::Value::as_str) == Some("timer")
                    })
                })
        });
    configured.then(|| {
        let hub = hub.clone();
        let cancel = cancel.clone();
        tokio::spawn(async move {
            hub.run_timers(cancel).await;
        })
    })
}

fn send_operation(
    config: &Config,
    point: &str,
    request_id: Option<&str>,
    actor: &str,
) -> anyhow::Result<()> {
    send_value_operation(config, point, &serde_json::Value::Null, request_id, actor)
}

fn temporal_command(config: &Config, device: &str, value: String) -> anyhow::Result<()> {
    send_value_operation(
        config,
        &format!("{device}/value"),
        &serde_json::Value::String(value),
        None,
        "moli-os temporal",
    )
}

fn timer_command(
    config: &Config,
    device: &str,
    operation: TimerAction,
    request_id: Option<&str>,
) -> anyhow::Result<()> {
    let (key, value) = match operation {
        TimerAction::Start { seconds } => {
            if !(1..=moli_core::MAX_TIMER_SECONDS).contains(&seconds) {
                bail!("{}", moli_runtime::TimerError::Value);
            }
            ("start", serde_json::json!(seconds))
        }
        TimerAction::Cancel => ("cancel", serde_json::Value::Null),
    };
    send_value_operation(
        config,
        &format!("{device}/{key}"),
        &value,
        request_id,
        "moli-os timer",
    )
}

fn send_value_operation(
    config: &Config,
    point: &str,
    value: &serde_json::Value,
    request_id: Option<&str>,
    actor: &str,
) -> anyhow::Result<()> {
    if let Some(id) = request_id {
        let _: moli_core::RequestId = id
            .parse()
            .map_err(|_| moli_runtime::OccurrenceError::RequestId)?;
    }
    let address = config.server.listen;
    let host = if address.ip().is_unspecified() {
        "127.0.0.1".to_owned()
    } else {
        address.ip().to_string()
    };
    let request = moli_net::json_body(
        http::Request::builder()
            .method(http::Method::POST)
            .uri("/api/command")
            .header(http::header::HOST, &host),
        &serde_json::json!({ "point": point, "value": value, "request_id": request_id, "actor": actor }),
    )?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (status, body) = runtime.block_on(moli_net::plain(&host, address.port(), request))?;
    println!("{}", String::from_utf8_lossy(&body));
    if !status.is_success() {
        bail!(
            "{}",
            moli_i18n::tr!("serveur.commande.echouee", status = status.as_u16())
        );
    }
    Ok(())
}

async fn graceful_shutdown(
    cancel: CancellationToken,
    signal: impl std::future::Future<Output = ()> + Send,
) {
    tokio::select! {
        () = cancel.cancelled() => {},
        () = signal => {},
    }
    tracing::info!("shutting down");
    cancel.cancel();
}

async fn wait_for_signal() {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    static NEXT_HOME_ASSISTANT_TEST: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(1);

    fn home_assistant_options(config_text: &str) -> (Config, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "moli-ha-prepare-{}-{}",
            std::process::id(),
            NEXT_HOME_ASSISTANT_TEST.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut config: Config = toml::from_str(config_text).unwrap();
        config.server.data_dir = root.clone();
        (config, root)
    }

    #[tokio::test]
    async fn home_assistant_native_targets_must_be_enabled_overkiz_instances() {
        let (config, root) = home_assistant_options(
            r#"
[[driver]]
id = "bridge"
kind = "home-assistant"
[driver.options]
installation = "ha-fixture"
native_instances = ["not-overkiz"]

[[driver]]
id = "not-overkiz"
kind = "helpers"
"#,
        );
        let hub = Hub::new(HubOptions::default()).unwrap();
        let result = prepare_home_assistant(&config, &hub).await;
        assert!(result.is_err(), "non-Overkiz native reference is rejected");
        assert_eq!(hub.stats().drivers, 0, "preparation must not start drivers");
        assert!(!config.server.data_dir.join("migration.json").exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn home_assistant_cannot_duplicate_a_native_writer_or_installation() {
        let duplicate_native = r#"
[[driver]]
id = "bridge-a"
kind = "home-assistant"
[driver.options]
installation = "ha-fixture-a"
native_instances = ["overkiz-a"]

[[driver]]
id = "bridge-b"
kind = "home-assistant"
[driver.options]
installation = "ha-fixture-b"
native_instances = ["overkiz-a"]

[[driver]]
id = "overkiz-a"
kind = "overkiz"
"#;
        let (config, root) = home_assistant_options(duplicate_native);
        let hub = Hub::new(HubOptions::default()).unwrap();
        assert!(prepare_home_assistant(&config, &hub).await.is_err());
        assert_eq!(hub.stats().drivers, 0);
        assert!(!config.server.data_dir.join("migration.json").exists());
        let _ = std::fs::remove_dir_all(root);

        let duplicate_installation = r#"
[[driver]]
id = "bridge-a"
kind = "home-assistant"
[driver.options]
installation = "ha-fixture"

[[driver]]
id = "bridge-b"
kind = "home-assistant"
[driver.options]
installation = "ha-fixture"
"#;
        let (config, root) = home_assistant_options(duplicate_installation);
        let hub = Hub::new(HubOptions::default()).unwrap();
        assert!(prepare_home_assistant(&config, &hub).await.is_err());
        assert_eq!(hub.stats().drivers, 0);
        assert!(!config.server.data_dir.join("migration.json").exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn native_write_instances_are_closed_before_gateways_are_prepared() {
        let (config, root) = home_assistant_options(
            r#"
[[driver]]
id = "bridge"
kind = "home-assistant"
[driver.options]
installation = "ha-fixture"
native_instances = ["overkiz-a"]

[[driver]]
id = "overkiz-a"
kind = "overkiz"
"#,
        );
        let hub = Hub::new(HubOptions::default()).unwrap();
        let device = moli_core::DeviceId::new(&InstanceId::from("overkiz-a"), "cover");
        let prepared = prepare_home_assistant(&config, &hub).await.unwrap();
        assert_eq!(prepared.drivers.len(), 1);
        assert_eq!(prepared.gateways.len(), 1);
        assert_eq!(
            hub.write_authority(&device),
            Some(moli_runtime::WriteAuthority {
                generation: 1,
                allowed: false,
            })
        );
        assert_eq!(hub.stats().drivers, 0, "preparation must not start drivers");
        drop(prepared);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn cast_builder_is_network_free_and_requires_an_explicit_scope() {
        let mut config = driver("cast");
        config.options = toml::from_str("host='192.168.1.10'").unwrap();
        assert_eq!(
            build_driver(&config, &std::env::temp_dir()).unwrap().kind(),
            "cast"
        );
        config.options = toml::from_str("interface='192.168.1.2'\nprefix=24").unwrap();
        assert!(build_driver(&config, &std::env::temp_dir()).is_ok());
        config.options = toml::from_str("host='203.0.113.10'").unwrap();
        assert!(build_driver(&config, &std::env::temp_dir()).is_err());
        config.options = toml::Value::Table(toml::Table::new());
        assert!(build_driver(&config, &std::env::temp_dir()).is_err());
    }

    #[tokio::test]
    async fn cast_enabled_and_disabled_gateways_follow_the_configuration() {
        let config: Config = toml::from_str("[[driver]]\nid='example'\nkind='cast'\n[driver.options]\nhost='192.168.1.10'\n[[driver]]\nid='disabled'\nkind='cast'\nenabled=false\n[driver.options]\nhost='192.168.1.11'\n").unwrap();
        let hub = Hub::new(HubOptions::default()).unwrap();
        let cancel = CancellationToken::new();
        let (tasks, gates) =
            spawn_drivers(&config, &hub, &cancel, PreparedHomeAssistant::default()).unwrap();
        assert_eq!(tasks.len(), 1);
        assert_eq!(gates.cast.len(), 1);
        let options = gates.into_api_options();
        assert!(options.cast.contains_key("example"));
        assert!(!options.cast.contains_key("disabled"));
        assert!(hub.snapshot().devices.is_empty());
        cancel.cancel();
        for task in tasks {
            task.await.unwrap();
        }
    }

    #[tokio::test]
    async fn cast_cannot_activate_a_host_configured_as_a_television() {
        let config: Config = toml::from_str(
            "[[driver]]\nid='tv'\nkind='androidtv'\n[driver.options]\nhost='192.168.1.10'\n",
        )
        .unwrap();
        let native = moli_cast::Cast::with_ownership(
            toml::from_str("host='192.168.1.10'").unwrap(),
            cast_ownership(&config),
        )
        .unwrap();
        let gateway = native.gateway();
        let hub = Hub::new(HubOptions::default()).unwrap();
        let cancel = CancellationToken::new();
        // Only Cast is started: the television's transport is never contacted.
        let task = spawn_driver(
            &hub,
            InstanceId::from("cast"),
            Arc::new(native),
            cancel.clone(),
        );
        for _ in 0..1000 {
            if gateway.state().phase != moli_cast::gateway::Phase::Unavailable {
                break;
            }
            tokio::task::yield_now().await;
        }
        let candidates = gateway.discover().await.unwrap();
        assert_eq!(
            gateway
                .approve(candidates.generation, "receiver".into(), true)
                .await
                .unwrap_err(),
            moli_cast::gateway::Error::OwnedElsewhere
        );
        assert!(hub.snapshot().devices.is_empty());
        cancel.cancel();
        task.await.unwrap();
    }

    #[test]
    fn androidtv_builder_is_network_free() {
        let mut config = driver("androidtv");
        config.options = toml::from_str("host='tv.example.invalid'").unwrap();
        assert_eq!(
            build_driver(&config, &std::env::temp_dir()).unwrap().kind(),
            "androidtv"
        );
    }
    #[tokio::test]
    async fn androidtv_enabled_instance_registers_its_own_pairing_gateway() {
        let config: Config = toml::from_str(
            "[[driver]]\nid='example'\nkind='androidtv'\n[driver.options]\nhost='tv.example.invalid'\n",
        )
        .unwrap();
        let hub = Hub::new(HubOptions::default()).unwrap();
        let cancel = CancellationToken::new();
        let (tasks, gates) =
            spawn_drivers(&config, &hub, &cancel, PreparedHomeAssistant::default()).unwrap();
        assert_eq!(tasks.len(), 1);
        assert_eq!(gates.androidtv.len(), 1);
        assert!(gates.androidtv.contains_key("example"));
        cancel.cancel();
        for task in tasks {
            task.await.unwrap();
        }
    }
    #[tokio::test]
    async fn androidtv_disabled_instance_has_no_task_or_pairing_gateway() {
        let config:Config=toml::from_str("[[driver]]\nid='example'\nkind='androidtv'\nenabled=false\n[driver.options]\nhost='tv.example.invalid'\n").unwrap();
        let hub = Hub::new(HubOptions::default()).unwrap();
        let (tasks, gates) = spawn_drivers(
            &config,
            &hub,
            &CancellationToken::new(),
            PreparedHomeAssistant::default(),
        )
        .unwrap();
        assert!(tasks.is_empty());
        assert!(gates.androidtv.is_empty());
        assert!(hub.snapshot().drivers.is_empty());
    }

    fn driver(kind: &str) -> DriverConfig {
        DriverConfig {
            health_devices: std::collections::BTreeMap::new(),
            health: moli_modules::health::Cadence {
                period_ms: None,
                missed_reports: 2,
            },
            id: "t".into(),
            kind: kind.into(),
            enabled: None,
            options: toml::Value::Table(toml::Table::new()),
        }
    }

    #[test]
    fn hilink_is_built_offline_and_rejects_implicit_plaintext_or_unknown_auth() {
        let mut config = driver("huawei-lte");
        config.options = toml::from_str(
            "host = 'modem.example.invalid'\nport = 8443\ntransport = 'https'\nauth = 'sha256-v4'",
        )
        .unwrap();
        let data = std::env::temp_dir();
        assert_eq!(build_driver(&config, &data).unwrap().kind(), "huawei-lte");
        config.options["auth"] = toml::Value::String("try-all".into());
        assert!(build_driver(&config, &data).is_err());
        config.options["auth"] = toml::Value::String("none".into());
        config.options["transport"] = toml::Value::String("http".into());
        assert!(build_driver(&config, &data).is_err());
    }

    #[test]
    fn asuswrt_is_built_without_network_and_plain_auth_requires_consent() {
        let mut config = driver("asuswrt");
        config.options =
            toml::from_str("host = 'router.example.invalid'\nport = 8443\ntransport = 'https'")
                .unwrap();
        let data = std::env::temp_dir();
        assert_eq!(build_driver(&config, &data).unwrap().kind(), "asuswrt");
        config.options["transport"] = toml::Value::String("http".into());
        assert!(build_driver(&config, &data).is_err());
    }

    fn netatmo_config(enabled: bool) -> Config {
        let mut config: Config = toml::from_str("").unwrap();
        let mut weather = driver("netatmo");
        weather.enabled = Some(enabled);
        weather.options = toml::from_str("public_origin = 'https://weather.example.com'").unwrap();
        config.drivers.push(weather);
        config
    }

    #[test]
    fn netatmo_is_built_and_rejects_invalid_callback_identity() {
        let mut config = netatmo_config(true);
        let data = std::env::temp_dir();
        let built = build_driver(&config.drivers[0], &data)
            .unwrap_or_else(|error| panic!("native weather driver: {error}"));
        assert_eq!(built.kind(), "netatmo");
        config.drivers[0].id = "invalid:callback".into();
        assert!(build_driver(&config.drivers[0], &data).is_err());
    }

    #[tokio::test]
    async fn netatmo_enabled_instance_exposes_exactly_its_gateway() {
        let config = netatmo_config(true);
        let hub = Hub::new(HubOptions::default()).unwrap();
        let cancel = CancellationToken::new();
        let (tasks, gates) =
            spawn_drivers(&config, &hub, &cancel, PreparedHomeAssistant::default())
                .unwrap_or_else(|error| panic!("enabled weather driver: {error}"));
        assert_eq!(tasks.len(), 1);
        assert_eq!(gates.netatmo.len(), 1);
        assert!(gates.netatmo.contains_key(&InstanceId::from("t")));
        cancel.cancel();
        for task in tasks {
            tokio::time::timeout(std::time::Duration::from_secs(1), task)
                .await
                .unwrap()
                .unwrap();
        }
    }

    #[tokio::test]
    async fn netatmo_disabled_instance_needs_no_options_or_gateway() {
        let mut config = netatmo_config(false);
        config.drivers[0].options = toml::Value::Table(toml::Table::new());
        let hub = Hub::new(HubOptions::default()).unwrap();
        let (tasks, gates) = spawn_drivers(
            &config,
            &hub,
            &CancellationToken::new(),
            PreparedHomeAssistant::default(),
        )
        .unwrap();
        assert!(tasks.is_empty());
        assert!(gates.netatmo.is_empty());
    }

    #[test]
    fn netatmo_has_a_complete_native_catalogue_package() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins");
        let rows = catalogue::check(&dir, KINDS).unwrap();
        let row = rows.iter().find(|row| row.id == "netatmo").unwrap();
        assert!(row.errors.is_empty(), "{:?}", row.errors);
        assert_eq!(row.driver, "netatmo");
        assert_eq!(row.transport, "https");
    }

    #[test]
    fn kinds_are_what_build_driver_builds() {
        let data = std::env::temp_dir();
        for kind in KINDS {
            // Empty options: built, or refused for its options, never for its kind.
            if let Err(e) = build_driver(&driver(kind), &data) {
                let e = format!("{e:#}");
                assert!(!e.contains("driver kind"), "{kind}: {e}");
            }
        }
        let Err(e) = build_driver(&driver("x10"), &data) else {
            panic!("an unknown kind is built");
        };
        assert!(e.to_string().contains("unknown driver kind"), "{e}");
    }

    #[test]
    fn the_catalogue_describes_every_driver_and_built_in_profile() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins");
        let rows = catalogue::check(&dir, KINDS).unwrap();
        for row in &rows {
            assert!(row.errors.is_empty(), "{}: {:?}", row.id, row.errors);
        }
        let natives: std::collections::BTreeSet<&str> = rows
            .iter()
            .filter(|r| r.driver != "profile")
            .map(|r| r.driver.as_str())
            .collect();
        let kinds: std::collections::BTreeSet<&str> =
            KINDS.iter().copied().filter(|k| *k != "profile").collect();
        assert_eq!(natives, kinds, "one package per native kind");
        let profiles: std::collections::BTreeSet<&str> = rows
            .iter()
            .filter(|r| r.driver == "profile")
            .map(|r| r.id.as_str())
            .collect();
        let builtin: std::collections::BTreeSet<&str> =
            moli_profile::BUILTIN.iter().map(|(id, _)| *id).collect();
        assert_eq!(profiles, builtin, "one package per built-in profile");
    }
}

#[cfg(test)]
mod temporal_cli_tests {
    use super::*;
    #[test]
    fn auto_h3_cli_sends_an_explicit_string_to_the_running_server() {
        let cli = Cli::try_parse_from([
            "moli-os",
            "temporal",
            "fixture:sample",
            "2026-10-25T02:30:00+01:00",
        ])
        .unwrap();
        assert!(
            matches!(cli.command,Some(Command::Temporal {device,value}) if device=="fixture:sample" && value=="2026-10-25T02:30:00+01:00")
        );
    }
}
