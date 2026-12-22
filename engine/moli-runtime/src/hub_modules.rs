//! Atomic installation of a module inventory. Missing equipment is absent, not retired.
use super::{Arc, Device, Event, Hub, InstanceId, Ordering};
impl Hub {
    pub(crate) fn module_install(
        &self,
        instance: &InstanceId,
        devices: &[Device],
    ) -> anyhow::Result<()> {
        let events = {
            let mut model = self.write();
            let owned: Vec<_> = model
                .devices
                .values()
                .filter(|device| &device.instance == instance)
                .map(|d| d.id.clone())
                .collect();
            let mut retained =
                std::collections::BTreeMap::<_, std::collections::BTreeSet<_>>::new();
            for device in model
                .devices
                .values()
                .filter(|device| &device.instance == instance)
                .map(AsRef::as_ref)
                .chain(devices.iter())
            {
                let points = retained.entry(device.id.clone()).or_default();
                points.extend(device.points.iter().map(|point| point.key.clone()));
            }
            anyhow::ensure!(
                retained.len() <= moli_modules::wire::MAX_DEVICES
                    && retained
                        .values()
                        .map(std::collections::BTreeSet::len)
                        .sum::<usize>()
                        <= moli_modules::wire::MAX_POINTS,
                "retained module inventory bound"
            );
            let mut events = Vec::new();
            for id in owned {
                self.scene_changed(&id);
                self.0.durations.invalidate(&id);
                model.held_offline.remove(&id);
                if model.availability.insert(id.clone(), false) != Some(false) {
                    events.push(Event::Availability {
                        device: id,
                        online: false,
                    });
                }
            }
            for device in devices {
                let before = model.devices.get(&device.id).cloned();
                let states = model.states.entry(device.id.clone()).or_default();
                states.retain(|key, _| {
                    device.point(key).is_some_and(|point| {
                        (point.kind.uses_state_cache()
                            || point.kind == moli_core::Kind::Computed
                            || self.driver_facade(instance).is_some()
                                && matches!(point.kind, moli_core::Kind::Counter { .. }))
                            && before
                                .as_ref()
                                .and_then(|d| d.point(key))
                                .is_none_or(|old| old.kind == point.kind && old.unit == point.unit)
                    })
                });
                // Cached values carry no generation proof and cannot establish
                // freshness. Keep unclaimed cache for the ordinary legacy path.
                model.availability.insert(device.id.clone(), false);
                let device = Arc::new(device.clone());
                model.devices.insert(device.id.clone(), device.clone());
                if before.as_deref() != Some(device.as_ref()) {
                    events.push(Event::DeviceUpserted { device });
                }
            }
            self.0.state_dirty.store(true, Ordering::Release);
            events
        };
        for event in events {
            self.emit(event);
        }
        Ok(())
    }
}
