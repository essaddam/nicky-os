use super::{Path, Shape};
use moli_core::{Access, Device, Kind, PointSpec, Semantic, Unit};
use serde_json::json;
pub(super) fn point(id: u64) -> String {
    format!("fixture:{id}/value")
}
pub(super) fn devices(root: &Path, shape: &Shape) -> anyhow::Result<()> {
    let mut devices = Vec::new();
    for replica in 0..shape.replicas {
        for series in &shape.series {
            let id = series.id + replica * shape.base_series;
            let device = Device {
                id: format!("fixture:{id}").into(),
                instance: "fixture".into(),
                native_name: format!("Fixture{id}").into(),
                manufacturer: None,
                model: Some("Synthetic".into()),
                description: None,
                native_room: None,
                members: Vec::new(),
                points: vec![PointSpec {
                    key: "value".into(),
                    label: "Reading".into(),
                    kind: if series.event {
                        Kind::Binary
                    } else {
                        Kind::Numeric {
                            min: None,
                            max: None,
                            step: None,
                        }
                    },
                    access: Access {
                        read: true,
                        write: false,
                    },
                    semantic: if series.power {
                        Semantic::Power
                    } else {
                        Semantic::Other
                    },
                    unit: series.power.then_some(Unit::Watt),
                }],
            };
            let mut value = serde_json::to_value(device)?;
            value["state"] = if series.event {
                json!({"value":false})
            } else {
                json!({"value":10.0})
            };
            devices.push(value);
        }
    }
    std::fs::write(
        root.join("devices.json"),
        serde_json::to_vec(&json!({"imitates":"z2m","devices":devices}))?,
    )?;
    Ok(())
}
pub(super) fn energy_config(meters: u64) -> anyhow::Result<moli_energy::Config> {
    let meters=(0..meters).map(|id|json!({"id":format!("meter{id}"),"name":format!("Meter{id}"),"point":format!("fixture:meter{id}/e"),"role":if id==0 {"total"}else{"circuit"},"price":0.2})).collect::<Vec<_>>();
    Ok(serde_json::from_value(
        json!({"timezone":"Europe/Paris","meter":meters}),
    )?)
}
