//! Public, transport-independent V7 module API.
use crate::{ModuleContext, plan::Module, services::Services, wire::Issue};
use anyhow::{Result, ensure};
use moli_core::{Device, PointId, Value};
use std::{
    collections::BTreeMap,
    future::Future,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    time::Instant,
};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Clone, Debug)]
pub struct Observation {
    pub point: PointId,
    pub value: Value,
    /// An unchanged provider record keeps its revision. None attests a real
    /// new contact. Capture this together with the value, never after polling.
    pub revision: Option<u64>,
}

/// Single-use physical send boundary. Recheck after every await before emission.
/// Once `begin_send` succeeds, finish acquiring the result even after cancellation.
#[derive(Clone, Debug)]
pub struct Command {
    pub id: String,
    pub point: PointId,
    pub value: Value,
    pub deadline: Instant,
    pub expires_ms: u64,
    until: Instant,
    original_expires_ms: u64,
    state: Arc<AtomicU8>,
}
impl Command {
    pub(crate) fn new(
        id: String,
        point: PointId,
        value: Value,
        deadline: Instant,
        expires_ms: u64,
    ) -> Self {
        Self {
            id,
            point,
            value,
            deadline,
            expires_ms,
            until: deadline,
            original_expires_ms: expires_ms,
            state: Arc::new(AtomicU8::new(0)),
        }
    }
    pub fn wanted(&self) -> bool {
        self.state.load(Ordering::Acquire) & 1 == 0
            && Instant::now() < self.deadline.min(self.until)
    }
    /// Call immediately before the first write, with no intervening await.
    pub fn begin_send(&self) -> bool {
        self.wanted()
            && self
                .state
                .compare_exchange(0, 2, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
    }
    /// HTTP commands transfer their live capability to the host-side transport.
    /// Do not call begin_send before this: the provider checks it after connect.
    pub async fn http(
        &self,
        services: &Services,
        mut request: crate::services::Request,
    ) -> Result<crate::services::Response> {
        ensure!(
            self.wanted()
                && self
                    .state
                    .compare_exchange(0, 4, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok(),
            "command cancelled/expired/already attempted"
        );
        let crate::services::Request::Http {
            command,
            expires_ms,
            ..
        } = &mut request
        else {
            anyhow::bail!("HTTP request required");
        };
        *command = Some(self.id.clone());
        *expires_ms = self.expires_ms.min(self.original_expires_ms);
        let result = services.call(request).await;
        if matches!(
            &result,
            Ok(crate::services::Response::Http { .. }
                | crate::services::Response::Failed { after_send: true })
                | Err(_)
        ) {
            self.state.fetch_or(2, Ordering::AcqRel);
        }
        result
    }
    pub fn emitted(&self) -> bool {
        self.state.load(Ordering::Acquire) & 2 != 0
    }
    pub(crate) fn cancel(&self) {
        self.state.fetch_or(1, Ordering::AcqRel);
    }
}

pub trait Adapter: Send + Sync + 'static {
    fn take_description(&mut self) -> Vec<Device>;
    fn health(&self) -> crate::health::Health {
        crate::health::Health::default()
    }
    /// Return a complete replacement schema when the inventory changes.
    fn description_update(&self) -> BoxFuture<'_, Result<Option<Vec<Device>>>> {
        Box::pin(async { Ok(None) })
    }
    fn observe(&self, step: u64) -> BoxFuture<'_, Result<Vec<Observation>>>;
    /// Bound every downstream exchange. Expiration forbids a new send; an
    /// already emitted exchange must finish and be harvested, never detached.
    fn execute<'a>(
        &'a self,
        command: Command,
        services: &'a Services,
    ) -> BoxFuture<'a, Result<Issue>>;
    fn enum_label(&self, _point: &PointId, native: &str) -> String {
        native.to_owned()
    }
}

type Factory = Box<dyn Fn(&Module, &Services) -> Result<Box<dyn Adapter>> + Send + Sync>;
#[derive(Default)]
pub struct Registry {
    factories: BTreeMap<String, Factory>,
}
impl Registry {
    pub fn register(
        &mut self,
        kind: &str,
        factory: impl Fn(&Module, &Services) -> Result<Box<dyn Adapter>> + Send + Sync + 'static,
    ) -> Result<()> {
        ensure!(
            moli_courtier::identifier(kind) && !self.factories.contains_key(kind),
            "invalid/duplicate module type"
        );
        self.factories.insert(kind.to_owned(), Box::new(factory));
        Ok(())
    }
    pub fn create(
        &self,
        spec: Module,
        generation: String,
        services: Services,
    ) -> Result<ModuleContext> {
        let factory = self
            .factories
            .get(&spec.kind)
            .ok_or_else(|| anyhow::anyhow!("unregistered module type"))?;
        let adapter = factory(&spec, &services)?;
        ModuleContext::with_adapter(spec, generation, adapter, services)
    }
}

impl std::fmt::Debug for Registry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Registry")
            .field("types", &self.factories.keys())
            .finish()
    }
}
