//! Public Ariston fixture decoder/encoder reused without its cloud client.
use super::ariston_model;
use crate::{Adapter, BoxFuture, Command, Observation, services::Services, wire::Issue};
use anyhow::{Context, Result, ensure};
use moli_core::{Device, DeviceId, InstanceId, PointId, Value};
use serde_json::{Value as Json, json};
const MAX_COMMAND_BYTES: usize = 256;
const ARISTON_PLANTS: &str = include_str!("../../../../plugins/ariston/fixtures/velis-plants.json");
const ARISTON_STATE: &str =
    include_str!("../../../../plugins/ariston/fixtures/med-plant-data.json");
const ARISTON_SETTINGS: &str =
    include_str!("../../../../plugins/ariston/fixtures/plant-settings.json");
const ARISTON_ERRORS: &str = include_str!("../../../../plugins/ariston/fixtures/bus-errors.json");
pub fn ariston(instance: &InstanceId) -> Result<Box<dyn Adapter>> {
    let plants: Json = serde_json::from_str(ARISTON_PLANTS).context("Ariston plants fixture")?;
    let raw_state: Json = serde_json::from_str(ARISTON_STATE).context("Ariston state fixture")?;
    let settings: Json =
        serde_json::from_str(ARISTON_SETTINGS).context("Ariston settings fixture")?;
    let errors: Json = serde_json::from_str(ARISTON_ERRORS).context("Ariston errors fixture")?;
    let heaters = ariston_model::heaters(&plants);
    ensure!(
        !heaters.is_empty(),
        "Ariston fixture has no supported heater"
    );
    let (_, ceiling_range) = ariston_model::ceiling(&settings);
    let description = heaters
        .iter()
        .map(|heater| heater.device(instance, ceiling_range))
        .collect();
    Ok(Box::new(AristonAdapter {
        instance: instance.clone(),
        description: Some(description),
        heaters,
        state: raw_state,
        settings,
        errors,
    }))
}

struct AristonAdapter {
    instance: InstanceId,
    description: Option<Vec<Device>>,
    heaters: Vec<ariston_model::Heater>,
    state: Json,
    settings: Json,
    errors: Json,
}

impl Adapter for AristonAdapter {
    fn take_description(&mut self) -> Vec<Device> {
        self.description.take().unwrap_or_default()
    }

    fn observe(&self, step: u64) -> BoxFuture<'_, Result<Vec<Observation>>> {
        Box::pin(async move {
            let mut state = self.state.clone();
            let offset = f64::from(u32::try_from(step % 7).unwrap_or_default());
            state["temp"] = json!(50.0 + offset * 0.5);
            state["reqTemp"] = json!(55.0 + offset * 0.5);
            state["procReqTemp"] = state["reqTemp"].clone();
            state["mode"] = json!(if step.is_multiple_of(2) { 1 } else { 5 });
            state["eco"] = json!(step.is_multiple_of(2));

            let mut values = ariston_model::state(&state);
            values.extend(ariston_model::settings(&self.settings));
            values.push(("errors", ariston_model::errors(&self.errors)));
            let mut observations = Vec::new();
            for heater in &self.heaters {
                let device = DeviceId::new(&self.instance, &heater.gateway);
                observations.extend(values.iter().map(|(key, value)| Observation {
                    revision: None,
                    point: PointId::new(&device, key),
                    value: value.clone(),
                }));
            }
            Ok(observations)
        })
    }

    fn execute<'a>(
        &'a self,
        command: Command,
        _services: &'a Services,
    ) -> BoxFuture<'a, Result<Issue>> {
        Box::pin(async move {
            let _body = self.simulate_command(&command.point, &command.value)?;
            Ok(Issue::Simulation)
        })
    }
}
impl AristonAdapter {
    fn simulate_command(&self, point: &PointId, value: &Value) -> Result<Json> {
        let (device, key) = point.split().context("malformed Ariston point ID")?;
        self.heaters
            .iter()
            .find(|heater| DeviceId::new(&self.instance, &heater.gateway) == device)
            .context("Ariston model refused this device")?;
        let order = ariston_model::order(key, value, &self.settings)
            .map_err(anyhow::Error::msg)
            .context("Ariston model refused this command or value")?;
        bounded(json!({
            "gateway": device.as_str().split_once(':').map(|(_, id)| id).unwrap_or_default(),
            "action": order.action,
            "body": order.body,
        }))
    }
}

fn bounded(value: Json) -> Result<Json> {
    let bytes = serde_json::to_vec(&value)?;
    ensure!(
        bytes.len() <= MAX_COMMAND_BYTES,
        "simulated command exceeds byte bound"
    );
    Ok(value)
}
