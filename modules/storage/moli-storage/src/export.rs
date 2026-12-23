use crate::HotStore;
use serde::{Deserialize, Serialize};
mod ack;
mod batch;
mod budget;
pub(crate) use ack::fence;
pub(crate) use budget::{configure, reserve};
use std::sync::Arc;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchiveStatus {
    pub durable_upto: i64,
    pub published_upto: i64,
    pub generation: i64,
}
#[derive(Clone, Copy, Debug)]
pub struct BatchLimits {
    pub operations: usize,
    pub bytes: usize,
}
impl Default for BatchLimits {
    fn default() -> Self {
        Self {
            operations: 5000,
            bytes: 8 * 1024 * 1024,
        }
    }
}
pub struct ExportBatch {
    pub first: i64,
    pub last: i64,
    pub body: Vec<u8>,
}
impl std::fmt::Debug for ExportBatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExportBatch")
            .field("first", &self.first)
            .field("last", &self.last)
            .field("bytes", &self.body.len())
            .finish()
    }
}
#[derive(Debug)]
pub struct Journal {
    pub(crate) hot: Arc<HotStore>,
}
impl Journal {
    pub fn new(hot: Arc<HotStore>) -> Self {
        Self { hot }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ExportStats {
    pub status: ArchiveStatus,
    pub replay_floor: i64,
    pub pending_bytes: u64,
    pub max_bytes: u64,
    pub pending_operations: u64,
    pub warning: bool,
    pub updating: bool,
    pub redactions: u64,
    pub uncertain_redactions: u64,
    pub oldest_enqueue_ms: Option<u64>,
}
impl Journal {
    pub fn stats(&self) -> Result<ExportStats, crate::StorageError> {
        let mut slot = self
            .hot
            .diagnostic_reader
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if slot.is_none() {
            *slot = Some(self.hot.reader()?);
        }
        slot.as_ref().expect("initialized diagnostic reader").query_row("SELECT a.durable_upto,a.published_upto,a.generation,a.replay_floor,b.pending_bytes,b.max_bytes,m.next_seq-1-a.durable_upto,EXISTS(SELECT 1 FROM archive_pending),(SELECT COUNT(*) FROM redactions WHERE alerted=1),(SELECT COUNT(*) FROM redactions WHERE alerted=1 AND uncertain=1),(SELECT queued_at FROM export_journal WHERE seq>a.durable_upto ORDER BY seq LIMIT 1) FROM archive_ack a,export_budget b,meta m WHERE a.id=1 AND b.id=1 AND m.id=1",(),|r|{
            let pending:i64=r.get(4)?;let maximum:i64=r.get(5)?;let ops:i64=r.get(6)?;let redactions:i64=r.get(8)?;let uncertain:i64=r.get(9)?;
            let unsigned=|value:i64|u64::try_from(value).map_err(|_|crate::StorageError::Invalid("invalid_export_counters".into()));
            Ok(ExportStats{status:ArchiveStatus{durable_upto:r.get(0)?,published_upto:r.get(1)?,generation:r.get(2)?},replay_floor:r.get(3)?,pending_bytes:unsigned(pending)?,max_bytes:unsigned(maximum)?,pending_operations:unsigned(ops)?,warning:pending.saturating_mul(10)>=maximum.saturating_mul(8),updating:r.get(7)?,redactions:unsigned(redactions)?,uncertain_redactions:unsigned(uncertain)?,oldest_enqueue_ms:r.get::<_,Option<i64>>(10)?.map(unsigned).transpose()?})
        })
    }
}
