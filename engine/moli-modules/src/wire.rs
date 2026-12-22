use anyhow::{Result, ensure};
use base64::engine::general_purpose::STANDARD;
use moli_core::{Device, PointId, Value};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
pub const VERSION: u8 = 1;
pub const CATALOGUE: u32 = 1;
pub const MAX_COLD: usize = 65536;
pub const CHUNK: usize = 2048;
pub const MAX_DEVICES: usize = 1024;
pub const MAX_POINTS: usize = 16384;
pub use crate::health::{Contact, Health};
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Description {
    pub devices: Vec<Device>,
    pub catalogues: Vec<serde_json::Value>,
    #[serde(default)]
    pub health: Health,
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
        #[serde(rename = "b64", with = "base64_bytes")]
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
        contact: u64,
        cached: bool,
        #[serde(default)]
        pulse: bool,
    },
    Seen {
        v: u8,
        module: String,
        generation: String,
        sequence: u64,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        points: Vec<Contact>,
    },
    Availability {
        v: u8,
        module: String,
        generation: String,
        catalogue: u32,
        sequence: u64,
        device: moli_core::DeviceId,
        online: bool,
        contact: u64,
        cached: bool,
    },
    Occur {
        v: u8,
        module: String,
        generation: String,
        catalogue: u32,
        sequence: u64,
        point: PointId,
        value: Value,
        source_ms: u64,
    },
    Replace {
        v: u8,
        module: String,
        generation: String,
        next_generation: String,
        catalogue: u32,
    },
    Resync {
        v: u8,
        module: String,
        generation: String,
        id: String,
        describe: bool,
        expires_ms: u64,
    },
    Synced {
        v: u8,
        module: String,
        generation: String,
        id: String,
        first: u64,
        last: u64,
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
    Confirmed,
    Executed,
    Accepted,
    Sent,
    NotSent,
    Failed,
    Refused,
    Held,
    #[serde(other)]
    Uncertain,
}
impl Issue {
    pub const fn status(self) -> &'static str {
        match self {
            Self::Confirmed => "confirme",
            Self::Executed => "execute",
            Self::Accepted => "accepte",
            Self::Sent => "envoye",
            Self::Failed => "echec",
            Self::Refused => "refuse",
            Self::Held => "retenue",
            Self::Simulation | Self::NotSent => "non_envoye",
            Self::Uncertain => "incertain",
        }
    }
    /// None means the physical emission cannot be determined.
    pub const fn sent(self) -> Option<bool> {
        match self {
            Self::Simulation | Self::NotSent | Self::Refused | Self::Held => Some(false),
            Self::Uncertain => None,
            _ => Some(true),
        }
    }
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
            | Self::Availability { v, .. }
            | Self::Occur { v, .. }
            | Self::Replace { v, .. }
            | Self::Resync { v, .. }
            | Self::Synced { v, .. }
            | Self::Lost { v, .. }
            | Self::Command { v, .. }
            | Self::Cancel { v, .. }
            | Self::Result { v, .. }
            | Self::Request { v, .. }
            | Self::Snapshot { v, .. } => *v,
        }
    }
}
/// MQTT point keys, unlike module identifiers, may contain isolated dots.
pub fn point_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 64
        && !key.starts_with('.')
        && !key.ends_with('.')
        && !key.contains("..")
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}
mod base64_bytes {
    use super::{CHUNK, STANDARD};
    use base64::Engine as _;
    use serde::{Deserialize, Deserializer, Serializer, de::Error as _};
    pub fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(bytes))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(deserializer)?;
        if text.len() > CHUNK.div_ceil(3) * 4 {
            return Err(D::Error::custom("description chunk bound"));
        }
        let bytes = STANDARD.decode(text).map_err(D::Error::custom)?;
        if bytes.len() > CHUNK {
            return Err(D::Error::custom("description chunk bound"));
        }
        Ok(bytes)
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
