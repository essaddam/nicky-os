//! D13 client. The configured owner obtains the token from the encrypted vault.
mod runner;
mod transport;
use crate::{
    HotStore, StorageError,
    journal::{ArchiveStatus, BatchLimits, Journal},
};
use http::{HeaderValue, Method, StatusCode};
pub use runner::{ArchiveHealth, HealthView};
use std::fmt;
use std::io::Write as _;
use std::sync::Arc;

#[derive(Debug)]
pub enum ArchiveError {
    Configuration,
    Transport,
    Response,
    Conflict,
    Redirect,
    Task,
    Limit,
    Storage(StorageError),
}
impl fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Storage(error) => error.fmt(f),
            other => f.write_str(&moli_i18n::tr!(match other {
                Self::Configuration => "serveur.archive.configuration",
                Self::Transport => "serveur.archive.transport",
                Self::Response => "serveur.archive.reponse",
                Self::Conflict => "serveur.archive.conflit",
                Self::Redirect => "serveur.archive.redirection",
                Self::Task => "serveur.archive.tache",
                Self::Limit => "serveur.archive.limite",
                Self::Storage(_) => unreachable!(),
            })),
        }
    }
}
impl std::error::Error for ArchiveError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Storage(error) => Some(error),
            _ => None,
        }
    }
}
impl From<StorageError> for ArchiveError {
    fn from(error: StorageError) -> Self {
        Self::Storage(error)
    }
}
#[derive(Debug)]
pub struct SyncResult {
    pub status: ArchiveStatus,
    pub sent: usize,
    pub sha256: Option<[u8; 32]>,
}
pub struct ArchiveClient {
    hot: Arc<HotStore>,
    endpoint: transport::Endpoint,
    token: HeaderValue,
    installation: String,
}
impl fmt::Debug for ArchiveClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ArchiveClient")
            .field("endpoint", &self.endpoint)
            .finish_non_exhaustive()
    }
}
async fn blocking<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, StorageError> + Send + 'static,
) -> Result<T, ArchiveError> {
    tokio::task::spawn_blocking(job)
        .await
        .map_err(|_| ArchiveError::Task)?
        .map_err(ArchiveError::from)
}
pub fn validate_url(url: &str) -> Result<(), ArchiveError> {
    transport::Endpoint::new(url).map(|_| ())
}

impl ArchiveClient {
    pub fn new(hot: Arc<HotStore>, url: &str, token: &str) -> Result<Self, ArchiveError> {
        if token.is_empty() || token.len() > 4096 {
            return Err(ArchiveError::Configuration);
        }
        let mut token = HeaderValue::from_str(&format!("Bearer {token}"))
            .map_err(|_| ArchiveError::Configuration)?;
        token.set_sensitive(true);
        let installation = hot.installation()?;
        Ok(Self {
            hot,
            endpoint: transport::Endpoint::new(url)?,
            token,
            installation,
        })
    }
    async fn accept(&self, status: ArchiveStatus) -> Result<(), ArchiveError> {
        let hot = self.hot.clone();
        blocking(move || {
            let journal = Journal::new(hot);
            let at = moli_core::now_ms();
            journal.acknowledge(status, at)?;
            journal.prune_published(at, 10_000).map(|_| ())
        })
        .await
    }
    async fn status(&self) -> Result<ArchiveStatus, ArchiveError> {
        let path = format!("/v1/installations/{}/status", self.installation);
        let (code, body) = self
            .endpoint
            .request(&self.token, Method::GET, &path, Vec::new())
            .await?;
        if code != StatusCode::OK {
            return Err(ArchiveError::Response);
        }
        let status = serde_json::from_slice(&body).map_err(|_| ArchiveError::Response)?;
        self.accept(status).await?;
        Ok(status)
    }
    /// One explicit, bounded reconciliation. The background owner applies the cadence.
    pub async fn sync_once(&mut self) -> Result<SyncResult, ArchiveError> {
        let status = self.status().await?;
        let hot = self.hot.clone();
        let batch = blocking(move || {
            Journal::new(hot).batch(
                status.durable_upto,
                BatchLimits {
                    operations: 5000,
                    bytes: 512 * 1024,
                },
            )
        })
        .await?;
        if batch.body.is_empty() {
            return Ok(SyncResult {
                status,
                sent: 0,
                sha256: None,
            });
        }
        let sent =
            usize::try_from(batch.last - batch.first + 1).map_err(|_| ArchiveError::Response)?;
        let range = (batch.first, batch.last);
        let encoded = tokio::task::spawn_blocking(move || {
            let sha256: [u8; 32] = ring::digest::digest(&ring::digest::SHA256, &batch.body)
                .as_ref()
                .try_into()
                .expect("SHA256 length");
            let mut encoder =
                flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            encoder
                .write_all(&batch.body)
                .map_err(|_| ArchiveError::Limit)?;
            let body = encoder.finish().map_err(|_| ArchiveError::Limit)?;
            if body.len() > 1024 * 1024 {
                return Err(ArchiveError::Limit);
            }
            Ok((body, sha256))
        })
        .await
        .map_err(|_| ArchiveError::Task)??;
        let path = format!(
            "/v1/installations/{}/batches/{}-{}",
            self.installation, range.0, range.1
        );
        let (code, body) = self
            .endpoint
            .request(&self.token, Method::POST, &path, encoded.0)
            .await?;
        if code == StatusCode::CONFLICT {
            self.status().await?;
            return Err(ArchiveError::Conflict);
        }
        if code != StatusCode::OK {
            return Err(ArchiveError::Response);
        }
        let status = serde_json::from_slice(&body).map_err(|_| ArchiveError::Response)?;
        self.accept(status).await?;
        Ok(SyncResult {
            status,
            sent,
            sha256: Some(encoded.1),
        })
    }
}
