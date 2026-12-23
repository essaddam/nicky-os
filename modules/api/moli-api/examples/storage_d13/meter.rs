//! Fake in-process meter; commands never address a physical integration.
use moli_core::{Access, Device, Kind, PointSpec, Semantic, Unit};
use moli_runtime::{BoxFuture, Driver, DriverCtx};

pub(super) struct Meter;
impl Driver for Meter {
    fn kind(&self) -> &'static str {
        "fixture"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            ctx.upsert_device(Device {
                id: ctx.device_id("d13"),
                instance: ctx.instance().clone(),
                native_name: "D13 fixture".into(),
                manufacturer: None,
                model: None,
                description: None,
                native_room: None,
                members: Vec::new(),
                points: vec![PointSpec {
                    key: "energy".into(),
                    label: "Energy".into(),
                    kind: Kind::Numeric {
                        min: None,
                        max: None,
                        step: None,
                    },
                    access: Access {
                        read: true,
                        write: true,
                    },
                    unit: Some(Unit::WattHour),
                    semantic: Semantic::Other,
                }],
            });
            ctx.ready();
            while let Some(command) = ctx.next_command().await {
                ctx.set_state(&command.device.id, &command.key, command.value.clone());
                command.reply(Ok(()));
            }
            Ok(())
        })
    }
}
