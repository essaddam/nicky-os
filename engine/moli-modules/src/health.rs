//! Declared contact cadence, independent of source and host wall clocks.
use anyhow::{Result, ensure};
use moli_core::{Device, DeviceId, PointId};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, time::Duration};

pub const DEFAULT_HEARTBEAT_MS: u64 = 10_000;
pub const MIN_HEARTBEAT_MS: u64 = 1_000;
pub const MAX_HEARTBEAT_MS: u64 = 30_000;
pub const MAX_PERIOD_MS: u64 = 7 * 24 * 60 * 60 * 1_000;
pub const MAX_MISSED_REPORTS: u8 = 100;
pub const HOST_MISSED_REPORTS: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Cadence {
    /// None explicitly declares an event-only or sleeping device.
    pub period_ms: Option<u64>,
    pub missed_reports: u8,
}
impl Default for Cadence {
    fn default() -> Self {
        Self {
            period_ms: Some(60_000),
            missed_reports: 2,
        }
    }
}
impl Cadence {
    pub fn validate(self) -> Result<()> {
        ensure!(
            self.period_ms
                .is_none_or(|ms| ms > 0 && ms <= MAX_PERIOD_MS)
                && self.missed_reports <= MAX_MISSED_REPORTS,
            "device cadence bound"
        );
        Ok(())
    }
    pub fn timeout(self) -> Option<Duration> {
        self.period_ms
            .map(|ms| Duration::from_millis(ms) * (u32::from(self.missed_reports) + 1))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Health {
    pub heartbeat_ms: u64,
    pub devices: BTreeMap<DeviceId, Cadence>,
}
impl Default for Health {
    fn default() -> Self {
        Self {
            heartbeat_ms: DEFAULT_HEARTBEAT_MS,
            devices: BTreeMap::new(),
        }
    }
}
impl Health {
    pub fn validate(&self, devices: &[Device]) -> Result<()> {
        ensure!(
            (MIN_HEARTBEAT_MS..=MAX_HEARTBEAT_MS).contains(&self.heartbeat_ms)
                && self.devices.len() <= devices.len(),
            "host cadence/scope bound"
        );
        for (id, cadence) in &self.devices {
            ensure!(
                devices.iter().any(|device| device.id == *id),
                "undeclared health device"
            );
            cadence.validate()?;
        }
        Ok(())
    }
    /// Make omitted defaults explicit in the published description.
    pub fn resolve(mut self, devices: &[Device]) -> Result<Self> {
        self.validate(devices)?;
        for device in devices {
            self.devices.entry(device.id.clone()).or_default();
        }
        Ok(self)
    }
    pub fn host_timeout(&self) -> Duration {
        Duration::from_millis(self.heartbeat_ms) * (HOST_MISSED_REPORTS + 1)
    }
}

/// Monotone proof supplied by the authenticated source in this generation.
/// Re-serving a cached reading preserves its contact number.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contact {
    pub point: PointId,
    pub contact: u64,
}
