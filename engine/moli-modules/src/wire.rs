use anyhow::{Result, ensure};
use moli_core::{Device, PointId, Value};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
pub const VERSION: u8 = 1;
pub const CATALOGUE: u32 = 1;
pub const MAX_COLD: usize = 65536;
pub const CHUNK: usize = 768;
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Description {
    pub devices: Vec<Device>,
    pub catalogues: Vec<serde_json::Value>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Frame {
    Describe {
        v: u8,
        module: String,
        generation: String,
        catalogue: u32,
        index: u16,
        total: u16,
        bytes: Vec<u8>,
    },
    Observe {
        v: u8,
        module: String,
        generation: String,
        catalogue: u32,
        sequence: u64,
        point: PointId,
        value: Value,
        source_ms: u64,
    },
    Seen {
        v: u8,
        module: String,
        generation: String,
    },
    Lost {
        v: u8,
        module: String,
        generation: String,
    },
    Command {
        v: u8,
        module: String,
        generation: String,
        catalogue: u32,
        id: String,
        point: PointId,
        value: Value,
        expires_ms: u64,
    },
    Cancel {
        v: u8,
        module: String,
        generation: String,
        id: String,
        expires_ms: u64,
    },
    Result {
        v: u8,
        module: String,
        generation: String,
        id: String,
        status: Issue,
    },
    Request {
        v: u8,
        epoch: String,
        id: String,
        point: PointId,
        value: Value,
        generation: String,
        catalogue: u32,
    },
    Snapshot {
        v: u8,
        epoch: String,
        id: String,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Issue {
    Simulation,
    Refused,
    Uncertain,
}
impl Frame {
    pub fn encode(&self) -> Result<Vec<u8>> {
        let bytes = serde_json::to_vec(self)?;
        ensure!(bytes.len() <= 4096, "module frame bound");
        if matches!(self, Self::Command { .. }) {
            ensure!(bytes.len() <= 1024, "command frame bound");
        }
        Ok(bytes)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        ensure!(bytes.len() <= 4096, "module frame bound");
        let frame: Self = serde_json::from_slice(bytes)?;
        ensure!(frame.version() == VERSION, "module wire version");
        if matches!(frame, Self::Command { .. }) {
            ensure!(bytes.len() <= 1024, "command frame bound");
        }
        Ok(frame)
    }
    pub fn version(&self) -> u8 {
        match self {
            Self::Describe { v, .. }
            | Self::Observe { v, .. }
            | Self::Seen { v, .. }
            | Self::Lost { v, .. }
            | Self::Command { v, .. }
            | Self::Cancel { v, .. }
            | Self::Result { v, .. }
            | Self::Request { v, .. }
            | Self::Snapshot { v, .. } => *v,
        }
    }
}
pub fn topic(kind: &str, id: &str) -> String {
    format!("moli/v1/{kind}/{id}")
}
pub fn nonce() -> Result<String> {
    let mut bytes = [0u8; 16];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut bytes)
        .map_err(|_| anyhow::anyhow!("random source unavailable"))?;
    let mut nonce = String::with_capacity(32);
    for byte in bytes {
        write!(nonce, "{byte:02x}")?;
    }
    Ok(nonce)
}
