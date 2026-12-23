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
use std::time::Instant;

#[derive(Debug)]
pub enum ArchiveError {
    Configuration,
    Transport,
    Response,
    /// Publishing what it received: it answers again within moments.
    Busy,
    Conflict,
    Redirect,
    Task,
    Limit,
    Storage(StorageError),
}
impl fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Storage(StorageError::ArchiveAhead) => {
                f.write_str(&moli_i18n::tr!("serveur.archive.en_avance"))
            }
            Self::Storage(StorageError::Invalid(code)) => {
                f.write_str(&moli_i18n::tr!("serveur.archive.refus", code = code))
            }
            // Its cause is technical: it goes to the log (`runner`).
            Self::Storage(_) => f.write_str(&moli_i18n::tr!("serveur.archive.stockage")),
            other => f.write_str(&moli_i18n::tr!(match other {
                Self::Configuration => "serveur.archive.configuration",
                Self::Transport => "serveur.archive.transport",
                Self::Response => "serveur.archive.reponse",
                Self::Busy => "serveur.archive.occupee",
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
    clock: Clock,
}
/// Dates the answers of the archive: what it published stays a week in the
/// journal, for an archive put back from a backup. That week only counts the
/// time Moli runs, on from what the file kept of it. A wall clock being set, or
/// being wrong, could make it last an hour.
struct Clock {
    from: u64,
    since: Instant,
    /// Where a start would go on from.
    kept: u64,
}
impl Clock {
    fn now(&self) -> u64 {
        let running = u64::try_from(self.since.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.from.saturating_add(running)
    }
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
fn accepted(code: StatusCode, body: &[u8]) -> Result<(), ArchiveError> {
    #[derive(serde::Deserialize)]
    struct Refusal {
        error: String,
    }
    let busy =
        || serde_json::from_slice::<Refusal>(body).is_ok_and(|refusal| refusal.error == "busy");
    match code {
        StatusCode::OK => Ok(()),
        // The same code also tells of a storage failure over there.
        StatusCode::SERVICE_UNAVAILABLE if busy() => Err(ArchiveError::Busy),
        _ => Err(ArchiveError::Response),
    }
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
        let from = Journal::new(hot.clone()).time()?;
        let clock = Clock {
            from,
            since: Instant::now(),
            kept: from,
        };
        Ok(Self {
            hot,
            endpoint: transport::Endpoint::new(url)?,
            token,
            installation,
            clock,
        })
    }
    async fn accept(&self, status: ArchiveStatus) -> Result<(), ArchiveError> {
        let hot = self.hot.clone();
        let at = self.clock.now();
        blocking(move || {
            let journal = Journal::new(hot);
            journal.acknowledge(status, at)?;
            journal.prune_published(at, 10_000).map(|_| ())
        })
        .await
    }
    /// Once an hour, whether the archive answers or not: a start goes on from
    /// there. Otherwise, with an archive only reached for a while after each
    /// one, that week would last months.
    async fn keep_time(&mut self) {
        let at = self.clock.now();
        if at.saturating_sub(self.clock.kept) < 3_600_000 {
            return;
        }
        let hot = self.hot.clone();
        if blocking(move || Journal::new(hot).keep_time(at))
            .await
            .is_ok()
        {
            self.clock.kept = at;
        }
    }
    async fn status(&self) -> Result<ArchiveStatus, ArchiveError> {
        let path = format!("/v1/installations/{}/status", self.installation);
        let (code, body) = self
            .endpoint
            .request(&self.token, Method::GET, &path, Vec::new())
            .await?;
        accepted(code, &body)?;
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
        accepted(code, &body)?;
        let status = serde_json::from_slice(&body).map_err(|_| ArchiveError::Response)?;
        self.accept(status).await?;
        Ok(SyncResult {
            status,
            sent,
            sha256: Some(encoded.1),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Limits;
    use std::time::Duration;
    const HOUR: u64 = 3_600_000;

    #[tokio::test]
    async fn the_time_moli_ran_is_kept_while_the_archive_cannot_be_reached() {
        let dir = std::env::temp_dir().join(format!("moli-archive-time-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let hot = HotStore::open(&dir.join("moli.db"), "UTC", Limits::default()).unwrap();
        let client = || ArchiveClient::new(hot.clone(), "http://127.0.0.1:1", "token").unwrap();
        let mut started = client();
        let five_hours = Duration::from_millis(5 * HOUR);
        started.clock.since = started.clock.since.checked_sub(five_hours).unwrap();
        let cancel = tokio_util::sync::CancellationToken::new();
        let (_, task) = started.start(cancel.clone());
        let journal = Journal::new(hot.clone());
        tokio::time::timeout(Duration::from_secs(10), async {
            while journal.time().unwrap() == 0 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        cancel.cancel();
        task.await.unwrap();
        journal.keep_time(1).unwrap();
        let next = client().clock.now();
        assert!((5 * HOUR..6 * HOUR).contains(&next), "{next}");
        drop((journal, hot));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
