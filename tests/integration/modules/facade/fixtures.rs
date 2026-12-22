use super::{Demo, evidence::Expected};
use anyhow::{Context as _, Result, ensure};
use moli_core::{Device, DeviceId, InstanceId, Value};
use moli_modules::{Module, health::Cadence, wire::nonce};
use moli_runtime::mqtt::legacy::Spec;
use std::{collections::BTreeMap, fmt::Write as _, sync::Arc};

pub fn load() -> Result<(Vec<Demo>, Expected)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/villa");
    let config: toml::Value = toml::from_str(&std::fs::read_to_string(root.join("moli.toml"))?)?;
    let mut expected = Expected {
        declared: BTreeMap::new(),
        initial: BTreeMap::new(),
        native_to_wire: BTreeMap::new(),
    };
    let case = nonce()?;
    let mut drivers = Vec::new();
    for entry in config["driver"]
        .as_array()
        .context("demo driver list")?
        .iter()
        .filter(|d| d["kind"].as_str() == Some("demo"))
    {
        let id = entry["id"].as_str().context("demo instance")?;
        let instance = InstanceId::from(id);
        let mut options: moli_demo::Config = entry["options"].clone().try_into()?;
        options.fixture = root.join(&options.fixture);
        let data: serde_json::Value = serde_json::from_slice(&std::fs::read(&options.fixture)?)?;
        for row in data["devices"].as_array().context("fixture device list")? {
            register(row, &instance, &mut expected)?;
        }
        drivers.push(Demo {
            spec: Spec {
                module: Module {
                    id: id.into(),
                    kind: "demo".into(),
                    source_ref: format!("p{case}_{id}"),
                    enabled: true,
                },
                cadence: Cadence::default(),
                devices: BTreeMap::new(),
            },
            driver: Arc::new(moli_demo::Demo::new(options)?),
        });
    }
    ensure!(
        drivers.len() == 20,
        "expected exactly twenty unchanged Demo drivers"
    );
    ensure!(
        expected.initial.len() == 489,
        "expected exactly 489 non-null fixture keys"
    );
    Ok((drivers, expected))
}

fn register(row: &serde_json::Value, instance: &InstanceId, expected: &mut Expected) -> Result<()> {
    let device: Device = serde_json::from_value(row.clone())?;
    let original = device.id.as_str();
    let native = original
        .split_once(':')
        .map_or(original, |(_, suffix)| suffix);
    let id = DeviceId::new(instance, native);
    for point in &device.points {
        if moli_core::privacy::code_property(&point.key) {
            continue;
        }
        let key = wire_key(&point.key);
        let wire = format!("{id}/{key}");
        let mut public = point.clone();
        public.key = key.into();
        ensure!(
            expected.declared.insert(wire.clone(), public).is_none(),
            "fixture key collision"
        );
        ensure!(
            expected
                .native_to_wire
                .insert((id.to_string(), point.key.to_string()), wire)
                .is_none(),
            "duplicate native fixture key"
        );
    }
    for (key, json) in row["state"].as_object().context("fixture state")? {
        let Some(point) = device.point(key) else {
            continue;
        };
        let value = if json.is_object() {
            json.get("value").map_or(Value::Null, Value::from_json)
        } else {
            Value::from_json(json)
        };
        if value == Value::Null
            || !point.access.read
            || point.kind.is_occurrence()
            || moli_core::privacy::code_property(key)
        {
            continue;
        }
        let value = moli_core::validate(&point.kind, &value)?;
        let wire = &expected.native_to_wire[&(id.to_string(), key.clone())];
        ensure!(
            expected.initial.insert(wire.clone(), value).is_none(),
            "duplicate initial fixture value"
        );
    }
    Ok(())
}

/// Independent implementation of the contract alphabet and reserved prefix.
fn wire_key(key: &str) -> String {
    let valid = (1..=64).contains(&key.len())
        && !key.starts_with('.')
        && !key.ends_with('.')
        && !key.contains("..")
        && key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'-'));
    if valid && !key.starts_with("_v7_") {
        return key.into();
    }
    let digest = ring::digest::digest(&ring::digest::SHA256, key.as_bytes());
    let mut hex = String::with_capacity(64);
    for byte in digest.as_ref() {
        write!(hex, "{byte:02x}").expect("String formatting cannot fail");
    }
    format!("_v7_{}", &hex[..60])
}
