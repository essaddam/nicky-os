//! Startup-only topology extracted from the accepted host POC; fixture family only.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    Merged,
    Grouped,
    Isolated,
}

/// Open type identifier; the application supplies its registry at composition.
pub type Kind = String;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Module {
    pub id: String,
    pub kind: Kind,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default = "fixture_source")]
    pub source_ref: String,
}
fn yes() -> bool {
    true
}
fn fixture_source() -> String {
    "fixture".into()
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub id: String,
    pub modules: Vec<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    pub mode: Mode,
    pub modules: Vec<Module>,
    #[serde(default)]
    pub groups: Vec<Group>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct HostPlan {
    pub id: String,
    pub modules: Vec<Module>,
}
fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

impl Layout {
    pub fn plan(&self) -> Result<Vec<HostPlan>> {
        ensure!(
            self.modules.len() <= 32 && self.groups.len() <= 8,
            "module/group bound exceeded"
        );
        let mut known = BTreeMap::new();
        let mut owners = BTreeSet::new();
        for module in &self.modules {
            ensure!(
                safe_id(&module.id) && safe_id(&module.source_ref) && safe_id(&module.kind),
                "invalid module/source identity"
            );
            ensure!(
                known.insert(module.id.clone(), module.clone()).is_none(),
                "duplicate module identity"
            );
            if module.enabled {
                ensure!(
                    owners.insert((module.kind.clone(), module.source_ref.clone())),
                    "duplicate source owner"
                );
            }
        }
        let active: Vec<_> = self.modules.iter().filter(|m| m.enabled).cloned().collect();
        match self.mode {
            Mode::Merged => Ok(if active.is_empty() {
                Vec::new()
            } else {
                vec![HostPlan {
                    id: "merged".into(),
                    modules: active,
                }]
            }),
            Mode::Isolated => Ok(active
                .into_iter()
                .map(|module| HostPlan {
                    id: module.id.clone(),
                    modules: vec![module],
                })
                .collect()),
            Mode::Grouped => {
                let mut ids = BTreeSet::new();
                let mut assigned = BTreeSet::new();
                let mut plans = Vec::new();
                for group in &self.groups {
                    ensure!(
                        safe_id(&group.id) && ids.insert(group.id.clone()),
                        "invalid or duplicate group identity"
                    );
                    let mut modules = Vec::new();
                    for name in &group.modules {
                        let module = known.get(name).context("unknown module in group")?;
                        ensure!(
                            assigned.insert(name.clone()),
                            "module assigned to multiple groups"
                        );
                        if module.enabled {
                            modules.push(module.clone());
                        }
                    }
                    if !modules.is_empty() {
                        plans.push(HostPlan {
                            id: group.id.clone(),
                            modules,
                        });
                    }
                }
                ensure!(
                    active.iter().all(|m| assigned.contains(&m.id)),
                    "active module has no process group"
                );
                Ok(plans)
            }
        }
    }
}

/// Private parent-to-child bootstrap. Credentials travel through stdin, never
/// a configuration file, command argument, status response or Debug dump.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case", deny_unknown_fields)]
pub enum Boot {
    Broker {
        port: u16,
        peers: Vec<moli_courtier::Peer>,
    },
    Host {
        port: u16,
        credentials: moli_courtier::Credentials,
        plan: HostPlan,
        language: String,
        #[serde(default)]
        services: Option<crate::services::ServiceBoot>,
    },
    Core {
        port: Option<u16>,
        credentials: Option<moli_courtier::Credentials>,
        layout: Layout,
        #[serde(default)]
        services: Option<crate::services::ServiceBoot>,
        #[serde(default)]
        facade_credentials: Option<moli_courtier::Credentials>,
    },
}
