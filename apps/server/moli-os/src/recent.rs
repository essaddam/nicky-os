//! Recent storage is explicitly selected. No archive configuration means no client task.
use crate::config::Config;
use anyhow::Context as _;
use moli_history::HotBackend;
use moli_storage::{HotStore, Limits, StorageError, archive::ArchiveClient, journal::Journal};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio_util::sync::CancellationToken;

/// The vault instance of the archive token: reserved only with `[archive]`.
pub(crate) const VAULT: &str = "archive";

/// Where the recent engine may spill: on the data volume, never in `/tmp`.
const TMP: &str = "tmp";

/// The still empty spill directory of a data directory never used otherwise.
pub(crate) fn is_unused_tmp(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == TMP)
        && std::fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_none())
}

pub(crate) fn limits(config: &Config) -> Limits {
    Limits {
        max_pending_bytes: config.archive.as_ref().map_or_else(
            || Limits::default().max_pending_bytes,
            |archive| archive.max_pending_bytes,
        ),
    }
}
pub(crate) fn timezone(config: &Config) -> &str {
    config
        .energy
        .as_ref()
        .map_or(config.automations.timezone.as_str(), |energy| {
            energy.timezone.as_str()
        })
}

/// The delivered image leaves the Turso engine out. A configuration that asks
/// for it is refused where it would take the place of the one Moli reads
/// (`replaced`): a house that starts no longer would. What this build cannot read
/// is put back all the same, with a word.
pub(crate) fn restorable(
    backup: &Path,
    replaced: bool,
    engine: bool,
) -> anyhow::Result<Option<String>> {
    let turso = std::fs::read_to_string(backup.join("moli.toml"))
        .ok()
        .and_then(|text| text.parse::<toml::Table>().ok())
        .is_some_and(|config| {
            config
                .get("storage")
                .and_then(|storage| storage.get("hot_backend"))
                .and_then(toml::Value::as_str)
                == Some("turso")
        });
    if engine {
        return Ok(None);
    }
    anyhow::ensure!(!(replaced && turso), "{}", moli_i18n::tr!("backup.engine"));
    let unread = backup.join("moli.db").exists();
    Ok(unread.then(|| moli_i18n::tr!("backup.unread")))
}

/// Another process has the file: only one writes it at a time.
fn held(error: &StorageError) -> bool {
    matches!(error, StorageError::Io(error) if error.kind() == std::io::ErrorKind::WouldBlock)
}

/// An import, or the process this one replaces, may be about to let the file
/// go. A core that gives up at once stays without history until its next start.
fn wait_for(
    path: &Path,
    timezone: &str,
    limits: Limits,
    patience: Duration,
) -> Result<Arc<HotStore>, StorageError> {
    let end = Instant::now() + patience;
    loop {
        match HotStore::open(path, timezone, limits) {
            Err(error) if held(&error) && Instant::now() < end => {
                std::thread::sleep(Duration::from_millis(100));
            }
            opened => return opened,
        }
    }
}
pub(crate) async fn open(config: &Config) -> moli_api::Recent {
    if config.storage.hot_backend == HotBackend::Sqlite {
        return moli_api::Recent::default();
    }
    let path = config.server.data_dir.join("moli.db");
    let timezone = timezone(config).to_owned();
    let limits = limits(config);
    // Half of what the supervisor gives a core to say that it is ready.
    let patience = Duration::from_secs(5);
    let result =
        tokio::task::spawn_blocking(move || wait_for(&path, &timezone, limits, patience)).await;
    match result {
        Ok(Ok(store)) => {
            if config.archive.is_none() {
                tracing::warn!(
                    max_pending_bytes = limits.max_pending_bytes,
                    "recent storage without [archive]: nothing empties its export journal; once full, history and energy stop being recorded"
                );
            }
            moli_api::Recent {
                selected: true,
                store: Some(store),
                ..moli_api::Recent::default()
            }
        }
        other => {
            tracing::error!(error=?other,"recent storage unavailable; history, energy and export remain stopped");
            let message = if matches!(&other, Ok(Err(error)) if held(error)) {
                moli_i18n::tr!("serveur.archive.tenu")
            } else {
                moli_i18n::tr!("serveur.archive.unavailable")
            };
            moli_api::Recent {
                selected: true,
                error: Some(message),
                ..moli_api::Recent::default()
            }
        }
    }
}
pub(crate) fn export(
    config: &Config,
    hub: &moli_runtime::Hub,
    recent: &mut moli_api::Recent,
    cancel: &CancellationToken,
) -> Option<tokio::task::JoinHandle<()>> {
    let archive = config.archive.as_ref()?;
    let hot = recent.store.as_ref()?;
    let client = hub
        .secret(&VAULT.into(), &archive.token_secret)
        .ok_or(moli_storage::archive::ArchiveError::Configuration)
        .and_then(|token| ArchiveClient::new(hot.clone(), &archive.url, &token));
    match client {
        Ok(client) => {
            let (health, task) = client.start(cancel.clone());
            recent.archive = Some(health);
            Some(task)
        }
        Err(error) => {
            tracing::error!(%error, "archive export not started");
            recent.error = Some(error.to_string());
            None
        }
    }
}

/// Said while there is still time: a full export journal stops the recording.
pub(crate) fn watch(
    recent: &moli_api::Recent,
    cancel: &CancellationToken,
) -> Option<tokio::task::JoinHandle<()>> {
    let hot = recent.store.clone()?;
    let cancel = cancel.clone();
    Some(tokio::spawn(async move {
        let mut said = false;
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(600));
        loop {
            tokio::select! {
                biased;
                () = cancel.cancelled() => return,
                _ = tick.tick() => {}
            }
            let journal = Journal::new(hot.clone());
            if let Ok(Ok(stats)) = tokio::task::spawn_blocking(move || journal.stats()).await {
                if stats.warning && !said {
                    tracing::warn!(
                        pending_bytes = stats.pending_bytes,
                        max_pending_bytes = stats.max_bytes,
                        "the export journal is nearly full; once it is, history and energy stop being recorded"
                    );
                }
                said = stats.warning;
            }
        }
    }))
}

/// The migration (C3) recognises a house to move by its missing `moli.db`.
/// Starting an empty one beside the older files would hide them for good.
fn unmigrated(data_dir: &Path) -> bool {
    !data_dir.join("moli.db").exists()
        && ["history.db", "energy.db"]
            .iter()
            .any(|name| data_dir.join(name).exists())
}

/// Environment mutation uses re-exec before constructing Tokio; no unsafe `set_var`.
pub(crate) fn prepare_environment(config: &Config) -> anyhow::Result<()> {
    if config.storage.hot_backend == HotBackend::Sqlite {
        return Ok(());
    }
    // The lease creates a missing data directory privately and honours the
    // fence of an interrupted restore; the re-exec below releases it.
    let _lease = crate::backup::StorageLease::writer(&config.server.data_dir)?;
    anyhow::ensure!(
        config.server.demo || !unmigrated(&config.server.data_dir),
        "{}",
        moli_i18n::tr!("serveur.archive.reprise_absente")
    );
    let tmp = config.server.data_dir.join(TMP);
    let mut private = std::fs::DirBuilder::new();
    private.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut private, 0o700);
    private.create(&tmp)?;
    let tmp = std::fs::canonicalize(tmp)?;
    if std::env::var_os("TURSO_TMPDIR").as_deref() == Some(tmp.as_os_str()) {
        return Ok(());
    }
    let mut command = std::process::Command::new(std::env::current_exe()?);
    command
        .args(std::env::args_os().skip(1))
        .env("TURSO_TMPDIR", tmp);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        Err(command.exec()).context("cannot restart with the recent temporary directory")
    }
    #[cfg(not(unix))]
    {
        let code = command.status()?.code().unwrap_or(1);
        std::process::exit(code);
    }
}

/// A live writer alone may change its file: ask the running server.
fn request(
    config: &Config,
    path: &str,
    body: &serde_json::Value,
) -> anyhow::Result<serde_json::Value> {
    let address = config.server.listen;
    let host = if address.ip().is_unspecified() {
        "127.0.0.1".to_owned()
    } else {
        address.ip().to_string()
    };
    let request = moli_net::json_body(http::Request::post(path), body)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (status, bytes) = runtime.block_on(moli_net::web_bounded(
        &moli_net::WebUrl {
            host,
            port: address.port(),
            tls: false,
            path: path.to_owned(),
        },
        request,
        moli_net::WebLimits {
            connect: std::time::Duration::from_secs(5),
            exchange: std::time::Duration::from_secs(120),
            max_body: 65536,
        },
    ))?;
    if !status.is_success() {
        let answer = serde_json::from_slice::<serde_json::Value>(&bytes).unwrap_or_default();
        let cause = answer["error"].as_str().unwrap_or(status.as_str());
        anyhow::bail!(
            "{}",
            moli_i18n::tr!("serveur.archive.maintenance_failed", cause = cause)
        );
    }
    Ok(serde_json::from_slice(&bytes)?)
}
pub(crate) fn import(
    config: &Config,
    rows: &[moli_energy::ImportRow],
) -> anyhow::Result<moli_energy::ImportReport> {
    let hot = HotStore::open(
        &config.server.data_dir.join("moli.db"),
        timezone(config),
        limits(config),
    );
    match hot {
        Ok(hot) => moli_energy::import_hot(
            hot,
            config
                .energy
                .as_ref()
                .context("missing energy configuration")?,
            rows,
        )
        .map_err(Into::into),
        Err(error) if held(&error) => {
            let (mut report, priced) = moli_energy::prepare_import(
                config
                    .energy
                    .as_ref()
                    .context("missing energy configuration")?,
                rows,
            )?;
            let database = std::fs::canonicalize(config.server.data_dir.join("moli.db"))?;
            for chunk in priced.chunks(500) {
                let value = request(
                    config,
                    "/api/storage/energy-import",
                    &serde_json::json!({"database":database,"rows":chunk}),
                )?;
                let part: moli_energy::ImportReport = serde_json::from_value(value)?;
                report.inserted += part.inserted;
                report.repriced += part.repriced;
                report.skipped += part.skipped;
                report.invalid += part.invalid;
            }
            Ok(report)
        }
        Err(error) => Err(error.into()),
    }
}

type Recording = (
    Option<moli_history::History>,
    Option<moli_history::Recorder>,
);
/// An unusable recent file stops the history alone: the house still runs.
pub(crate) fn start_history(
    config: &Config,
    hub: &moli_runtime::Hub,
    recent: &mut moli_api::Recent,
    cancel: &CancellationToken,
) -> anyhow::Result<Recording> {
    match crate::start_history(config, hub, recent.store.as_ref(), cancel) {
        Ok(started) => Ok(started.unzip()),
        Err(error) if recent.selected => {
            tracing::error!(%error, "recent history unavailable");
            recent.error = Some(moli_i18n::tr!("serveur.archive.unavailable"));
            Ok((None, None))
        }
        Err(error) => Err(error),
    }
}

type Metering = Option<(moli_energy::Energy, tokio::task::JoinHandle<()>)>;
pub(crate) fn start_energy(
    config: &Config,
    hub: &moli_runtime::Hub,
    recent: &mut moli_api::Recent,
    cancel: &CancellationToken,
) -> anyhow::Result<(
    Option<moli_energy::Energy>,
    Option<tokio::task::JoinHandle<()>>,
)> {
    let result: Result<Metering, _> = match &config.energy {
        None => Ok(None),
        Some(energy) if recent.selected => recent
            .store
            .as_ref()
            .map(|hot| {
                moli_energy::Energy::start_hot(hub, hot.clone(), energy.clone(), cancel.clone())
            })
            .transpose(),
        Some(energy) => moli_energy::Energy::start(
            hub,
            &config.server.data_dir.join("energy.db"),
            energy.clone(),
            cancel.clone(),
        )
        .map(Some),
    };
    match result {
        Ok(result) => Ok(result.unzip()),
        Err(error) if recent.selected => {
            tracing::error!(%error,"recent energy unavailable");
            recent.error = Some(moli_i18n::tr!("serveur.archive.unavailable"));
            Ok((None, None))
        }
        Err(error) => Err(error).context("cannot open the energy database"),
    }
}

#[cfg(test)]
#[path = "recent_tests.rs"]
mod tests;
