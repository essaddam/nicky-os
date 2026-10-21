//! Recent storage is explicitly selected. No archive configuration means no client task.
use crate::config::Config;
use anyhow::Context as _;
use moli_history::HotBackend;
use moli_storage::{HotStore, Limits, archive::ArchiveClient};
use std::path::Path;

use tokio_util::sync::CancellationToken;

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
pub(crate) async fn open(config: &Config) -> moli_api::Recent {
    if config.storage.hot_backend == HotBackend::Sqlite {
        return moli_api::Recent::default();
    }
    let path = config.server.data_dir.join("moli.db");
    let timezone = timezone(config).to_owned();
    let limits = limits(config);
    let result =
        tokio::task::spawn_blocking(move || HotStore::open(&path, &timezone, limits)).await;
    match result {
        Ok(Ok(store)) => moli_api::Recent {
            selected: true,
            store: Some(store),
            ..moli_api::Recent::default()
        },
        other => {
            tracing::error!(error=?other,"recent storage unavailable; history, energy and export remain stopped");
            moli_api::Recent {
                selected: true,
                error: Some(moli_i18n::tr!("serveur.archive.unavailable")),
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
        .secret(&"archive".into(), &archive.token_secret)
        .ok_or(moli_storage::archive::ArchiveError::Configuration)
        .and_then(|token| ArchiveClient::new(hot.clone(), &archive.url, &token));
    match client {
        Ok(client) => {
            let (health, task) = client.start(cancel.clone());
            recent.archive = Some(health);
            Some(task)
        }
        Err(error) => {
            recent.error = Some(error.to_string());
            None
        }
    }
}

/// Environment mutation uses re-exec before constructing Tokio; no unsafe set_var.
pub(crate) fn prepare_environment(config: &Config) -> anyhow::Result<()> {
    if config.storage.hot_backend == HotBackend::Sqlite {
        return Ok(());
    }
    let tmp = config.server.data_dir.join("tmp");
    std::fs::create_dir_all(&tmp)?;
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

/// A stopped writer may be opened here. A live writer alone services maintenance.
pub(crate) fn snapshot(config: &Config, target: &Path) -> anyhow::Result<()> {
    let path = config.server.data_dir.join("moli.db");
    match HotStore::open(&path, timezone(config), limits(config)) {
        Ok(hot) => hot.snapshot(target).map_err(Into::into),
        Err(moli_storage::StorageError::Io(error))
            if error.kind() == std::io::ErrorKind::WouldBlock =>
        {
            request(
                config,
                "/api/storage/snapshot",
                &serde_json::json!({"database":std::fs::canonicalize(&path)?,"target":target}),
            )
            .map(|_| ())
        }
        Err(error) => Err(error.into()),
    }
}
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
    anyhow::ensure!(
        status.is_success(),
        "{}",
        moli_i18n::tr!("serveur.archive.maintenance_failed")
    );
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
        Err(moli_storage::StorageError::Io(error))
            if error.kind() == std::io::ErrorKind::WouldBlock =>
        {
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
        Err(error) => Err(error.into()),
    }
}

pub(crate) fn backup(config: &Config, dir: &Path) -> anyhow::Result<()> {
    if config.server.data_dir.join("moli.db").exists() {
        crate::backup::with_recent(&config.server.data_dir, dir, |target| {
            snapshot(config, target)
        })
    } else {
        crate::backup::backup(&config.server.data_dir, dir)
    }
}

#[cfg(test)]
#[path = "recent_tests.rs"]
mod tests;
