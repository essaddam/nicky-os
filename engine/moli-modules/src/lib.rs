//! First V7 fixture kit. No provider transport or encrypted storage is opened here.
pub mod adapter;
pub mod context;
#[cfg(feature = "fixtures")]
pub mod fixtures;
pub mod health;
pub mod host;
pub mod link;
pub mod plan;
mod service_pool;
pub mod services;
pub mod wire;
pub use adapter::{Adapter, BoxFuture, Command, Observation, Registry};
pub use context::ModuleContext;
pub use link::ModuleLink;
pub use plan::{Group, HostPlan, Layout, Mode, Module};

pub mod catalogue;
