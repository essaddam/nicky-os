pub mod adapter;
pub mod ariston;
pub mod synthetic;

/// Composition belongs to the application/fixture package, not the runtime.
pub fn registry() -> anyhow::Result<crate::Registry> {
    let mut registry = crate::Registry::default();
    registry.register("ariston", |spec, _| {
        ariston::ariston(&moli_core::InstanceId::from(spec.id.as_str()))
    })?;
    registry.register("synthetic", |spec, _| {
        Ok(Box::new(synthetic::Synthetic::new(&spec.id)))
    })?;
    Ok(registry)
}

#[path = "../../../../plugins/ariston/src/model.rs"]
pub mod ariston_model;
