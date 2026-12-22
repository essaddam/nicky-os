//! Bounded module send capabilities and acquired command outcomes.
use super::{Action, Hub, Instant, Outcome, Value};
use crate::{CommandMetadata, SendPermit};
use moli_core::PointId;
use moli_modules::wire::Issue;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex},
};
#[derive(Clone, Debug, serde::Serialize)]
pub struct ModuleCompletion {
    pub id: String,
    pub module: String,
    pub generation: String,
    pub point: PointId,
    pub status: Issue,
    pub late: bool,
    pub acquired_ms: u64,
}
#[derive(Debug)]
struct Capability {
    native: Option<Arc<crate::driver::NativeIssue>>,
    module: String,
    permit: SendPermit,
    stop: tokio_util::sync::CancellationToken,
    http_taken: bool,
    http_active: bool,
    retired: bool,
}
#[derive(Clone, Debug)]
pub(crate) struct ModuleHttpPermit {
    permit: SendPermit,
    stop: tokio_util::sync::CancellationToken,
}
impl ModuleHttpPermit {
    pub(crate) fn begin_send(&self) -> bool {
        !self.stop.is_cancelled() && self.permit.begin_send()
    }
}
/// Retains the command credit until the private HTTP future is actually harvested.
#[derive(Debug)]
pub(crate) struct HttpCollection {
    sends: Arc<Mutex<BTreeMap<String, Capability>>>,
    id: String,
}
impl Drop for HttpCollection {
    fn drop(&mut self) {
        if let Ok(mut sends) = self.sends.lock()
            && let Some(capability) = sends.get_mut(&self.id)
        {
            capability.http_active = false;
            if capability.retired
                && capability
                    .native
                    .as_ref()
                    .is_none_or(|native| native.collected())
            {
                sends.remove(&self.id);
            }
        }
    }
}
#[derive(Default, Debug)]
pub(super) struct Book {
    sends: Arc<Mutex<BTreeMap<String, Capability>>>,
    outcomes: Mutex<VecDeque<ModuleCompletion>>,
}
impl Hub {
    pub(crate) fn module_send_register(
        &self,
        id: &str,
        module: &str,
        permit: SendPermit,
        stop: tokio_util::sync::CancellationToken,
        native: Option<Arc<crate::driver::NativeIssue>>,
    ) -> bool {
        self.0.module_commands.sends.lock().is_ok_and(|mut sends| {
            if sends.len() >= 64
                || sends.contains_key(id)
                || sends.values().any(|capability| capability.module == module)
            {
                return false;
            }
            sends.insert(
                id.to_owned(),
                Capability {
                    native,
                    module: module.to_owned(),
                    permit,
                    stop,
                    http_taken: false,
                    http_active: false,
                    retired: false,
                },
            );
            true
        })
    }
    pub(crate) fn module_send_forget(&self, id: &str) {
        if let Ok(mut sends) = self.0.module_commands.sends.lock()
            && let Some(capability) = sends.get_mut(id)
        {
            if capability.http_active
                || capability
                    .native
                    .as_ref()
                    .is_some_and(|native| !native.collected())
            {
                capability.retired = true;
            } else {
                sends.remove(id);
            }
        }
    }
    pub(crate) fn module_http_permit(
        &self,
        module: &str,
        id: &str,
    ) -> Option<(ModuleHttpPermit, HttpCollection)> {
        let mut sends = self.0.module_commands.sends.lock().ok()?;
        let capability = sends
            .get_mut(id)
            .filter(|c| c.module == module && !c.http_taken)?;
        capability.http_taken = true;
        capability.http_active = true;
        Some((
            ModuleHttpPermit {
                permit: capability.permit.clone(),
                stop: capability.stop.clone(),
            },
            HttpCollection {
                sends: self.0.module_commands.sends.clone(),
                id: id.to_owned(),
            },
        ))
    }
    pub(crate) fn module_complete(
        &self,
        completion: ModuleCompletion,
        metadata: CommandMetadata,
        value: Value,
        started: Instant,
    ) {
        self.module_send_forget(&completion.id);
        if completion.late {
            // A second audit line preserves an acquired late outcome. It is
            // not a new order, a replay, or a mutation of the present value.
            let outcome = match completion.status {
                Issue::Confirmed | Issue::Executed | Issue::Accepted | Issue::Sent => Outcome::Ok,
                Issue::Failed => Outcome::Err(moli_i18n::tr!("modules.failed_error")),
                Issue::NotSent => Outcome::Err(moli_i18n::tr!("modules.not_sent_error")),
                Issue::Refused => Outcome::Err(moli_i18n::tr!("modules.refused_error")),
                Issue::Held => Outcome::Err(moli_i18n::tr!("modules.held_error")),
                Issue::Simulation => Outcome::Err(moli_i18n::tr!("modules.simulation_error")),
                Issue::Uncertain => Outcome::Err(moli_i18n::tr!("modules.uncertain_error")),
            };
            self.record_correlated(
                metadata.origin,
                metadata.actor,
                Action::Command {
                    point: completion.point.clone(),
                    value,
                },
                outcome,
                started,
                metadata.correlation.or_else(|| Some(completion.id.clone())),
            );
        }
        if let Ok(mut outcomes) = self.0.module_commands.outcomes.lock() {
            if outcomes.len() == 128 {
                outcomes.pop_front();
            }
            outcomes.push_back(completion);
        }
    }
    pub fn module_in_flight(&self) -> usize {
        self.0.module_commands.sends.lock().map_or(64, |s| s.len())
    }
    pub(crate) fn collect_native_sends(&self) {
        if let Ok(mut sends) = self.0.module_commands.sends.lock() {
            sends.retain(|_, capability| {
                !capability.retired
                    || capability.http_active
                    || capability
                        .native
                        .as_ref()
                        .is_some_and(|native| !native.collected())
            });
        }
    }
    /// Acquired outcomes, including those collected after the response deadline.
    /// At most 128 receipts; full late command audit uses the ordinary journal.
    pub fn module_completions(&self) -> Vec<ModuleCompletion> {
        self.0
            .module_commands
            .outcomes
            .lock()
            .map(|v| v.iter().cloned().collect())
            .unwrap_or_default()
    }
}
