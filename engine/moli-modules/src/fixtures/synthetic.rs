//! Second fixture, using only the public module API. No runtime internals.
use crate::{
    Adapter, BoxFuture, Command, Observation,
    services::{Request, Response, Services},
    wire::Issue,
};
use anyhow::{Result, ensure};
use moli_core::{Access, Device, DeviceId, InstanceId, Kind, PointId, PointSpec, Semantic, Value};
use std::sync::atomic::{AtomicBool, Ordering};
#[derive(Debug)]
pub struct Synthetic {
    instance: InstanceId,
    on: AtomicBool,
}
impl Synthetic {
    pub fn new(module: &str) -> Self {
        Self {
            instance: InstanceId::from(module),
            on: AtomicBool::new(false),
        }
    }
    pub fn device(&self, native: &str) -> Device {
        Device {
            id: DeviceId::new(&self.instance, native),
            instance: self.instance.clone(),
            native_name: "Synthetic".into(),
            manufacturer: None,
            model: None,
            description: None,
            native_room: None,
            members: vec![],
            points: vec![
                PointSpec {
                    key: "on".into(),
                    label: "Synthetic".into(),
                    kind: Kind::Binary,
                    access: Access {
                        read: true,
                        write: true,
                    },
                    unit: None,
                    semantic: Semantic::Other,
                },
                PointSpec {
                    key: "color.x".into(),
                    label: "Synthetic".into(),
                    kind: Kind::Numeric {
                        min: Some(0.0),
                        max: Some(1.0),
                        step: None,
                    },
                    access: Access {
                        read: true,
                        write: false,
                    },
                    unit: None,
                    semantic: Semantic::Other,
                },
                PointSpec {
                    key: "press".into(),
                    label: "Synthetic".into(),
                    kind: Kind::Button,
                    access: Access {
                        read: true,
                        write: false,
                    },
                    unit: None,
                    semantic: Semantic::Other,
                },
            ],
        }
    }
}
impl Adapter for Synthetic {
    fn take_description(&mut self) -> Vec<Device> {
        vec![self.device("device")]
    }
    fn observe(&self, _step: u64) -> BoxFuture<'_, Result<Vec<Observation>>> {
        Box::pin(async move {
            tokio::task::yield_now().await;
            let device = DeviceId::new(&self.instance, "device");
            Ok(vec![
                Observation {
                    revision: None,
                    point: PointId::new(&device, "on"),
                    value: Value::Bool(self.on.load(Ordering::Acquire)),
                },
                Observation {
                    revision: None,
                    point: PointId::new(&device, "color.x"),
                    value: Value::Float(0.5),
                },
                Observation {
                    revision: None,
                    point: PointId::new(&device, "press"),
                    value: Value::Null,
                },
            ])
        })
    }
    fn execute<'a>(
        &'a self,
        command: Command,
        services: &'a Services,
    ) -> BoxFuture<'a, Result<Issue>> {
        Box::pin(async move {
            // Exercised over both service transports. No credential on MQTT.
            ensure!(
                matches!(services.call(Request::Ready).await?, Response::Ack),
                "service unavailable"
            );
            if !command.begin_send() {
                return Ok(Issue::NotSent);
            }
            self.on
                .store(command.value == Value::Bool(true), Ordering::Release);
            Ok(Issue::Confirmed)
        })
    }
}
