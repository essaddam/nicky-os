use std::collections::BTreeMap;
use std::sync::Arc;

use moli_core::{
    Access, Device, DeviceId, InstanceId, Kind, Label, PointSpec, Sample, Semantic, Unit, Value,
};
use moli_runtime::DeviceView;

pub fn spec(key: &str, semantic: Semantic, kind: Kind, unit: Option<Unit>) -> PointSpec {
    PointSpec {
        key: key.into(),
        label: key.into(),
        semantic,
        kind,
        unit,
        access: Access {
            read: true,
            write: false,
        },
    }
}

pub fn numeric(key: &str, semantic: Semantic, max: f64, unit: Option<Unit>) -> PointSpec {
    spec(
        key,
        semantic,
        Kind::Numeric {
            min: Some(0.0),
            max: Some(max),
            step: None,
        },
        unit,
    )
}

pub fn view(model: &str, manufacturer: &str, now: u64) -> DeviceView {
    let device = Device {
        id: DeviceId::from("synthetic:bulb"),
        instance: InstanceId::from("synthetic"),
        native_name: "Synthetic bulb".into(),
        manufacturer: Some(manufacturer.into()),
        model: Some(model.into()),
        description: None,
        native_room: None,
        members: Vec::new(),
        points: vec![
            spec("on", Semantic::OnOff, Kind::Binary, None),
            numeric(
                "brightness",
                Semantic::Brightness,
                100.0,
                Some(Unit::Percent),
            ),
            numeric("temperature", Semantic::ColorTemp, 500.0, None),
            spec("color", Semantic::Color, Kind::Text, None),
            spec("color_mode", Semantic::Other, Kind::Text, None),
        ],
    };
    let state = [
        ("on", Value::Bool(true)),
        ("brightness", Value::Float(50.0)),
        ("temperature", Value::Float(300.0)),
        ("color", Value::Text("#ff0000".into())),
        ("color_mode", Value::Text("color_temp".into())),
    ]
    .into_iter()
    .map(|(key, value)| (key.into(), Sample { value, ts: now }))
    .collect::<BTreeMap<_, _>>();
    DeviceView {
        device: Arc::new(device),
        label: Label::default(),
        online: Some(true),
        state,
        camera: false,
        printer: false,
    }
}

pub fn put(view: &mut DeviceView, key: &str, value: Value, ts: u64) {
    view.state.insert(key.into(), Sample { value, ts });
}
