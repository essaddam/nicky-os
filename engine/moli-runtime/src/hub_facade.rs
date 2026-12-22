//! Private compatibility routing and Hub-owned output capabilities.
use super::{
    Arc, BTreeMap, Device, DeviceId, Event, Hub, InstanceId, Model, PointId, Sample, States, mpsc,
    validate,
};
impl Hub {
    #[cfg(any(test, feature = "facade-contract-test"))]
    pub(super) fn probe_recorded_state(
        &self,
        model: &Model,
        device: &DeviceId,
        key: &str,
        owned: bool,
    ) {
        if let Some(source) = self.driver_facade(&device.instance()) {
            source.probe_record(|origin| {
                crate::mqtt::probe::Event::Business(Box::new(crate::mqtt::probe::Business {
                    source: origin.into(),
                    point: PointId::new(device, key),
                    value: model.states[device][key].value.clone(),
                    schema: model.devices[device]
                        .point(key)
                        .expect("recorded point exists")
                        .clone(),
                    stamp: model.module_stamps.get(&PointId::new(device, key)).cloned(),
                    owned,
                }))
            });
        }
    }
    /// A business projection is admitted by its Hub owner, then only exported.
    pub(super) fn set_owned_state(&self, device: &DeviceId, key: &str, value: super::Value) {
        self.record_official_state_update(device, key, value, false, true, |_| {});
    }
    pub(super) fn emit_recorded_state(
        &self,
        event: Event,
        definition: Option<moli_core::PointSpec>,
    ) {
        if definition.is_some() {
            self.emit_owned(event, definition);
        } else {
            self.emit(event);
        }
    }
    /// Re-anchor the live business projection after a facade catalogue handover.
    /// This only exports the present; it never readmits a state or a contact.
    pub(crate) fn refresh_owned_counters(&self, devices: &[Device]) {
        let model = self.read();
        for device in devices {
            if self.driver_facade(&device.instance).is_none() {
                continue;
            }
            for spec in &device.points {
                if !matches!(spec.kind, moli_core::Kind::Counter { .. }) {
                    continue;
                }
                let point = PointId::new(&device.id, &spec.key);
                let Some(stamp) = model.module_stamps.get(&point) else {
                    continue;
                };
                if stamp.quality != "computed" {
                    continue;
                }
                let Some(sample) = model.states.get(&device.id).and_then(|s| s.get(&spec.key))
                else {
                    continue;
                };
                // A newer business commit still has its own pending output.
                if sample.ts != stamp.source_ms {
                    continue;
                }
                self.export_owned(
                    Event::State {
                        point,
                        value: sample.value.clone(),
                        ts: sample.ts,
                        source_ts: Some(stamp.source_ms),
                    },
                    Some(spec.clone()),
                );
            }
        }
    }
    pub(crate) fn module_ready(&self, instance: &InstanceId) {
        if self.driver_facade(instance).is_none() {
            self.set_driver_status(instance, moli_core::DriverStatus::Running);
        }
    }

    pub(crate) fn hub_output(
        &self,
        stop: tokio_util::sync::CancellationToken,
    ) -> anyhow::Result<mpsc::Receiver<crate::mqtt::OwnedOutput>> {
        let (tx, rx) = mpsc::channel(moli_modules::wire::MAX_POINTS);
        let mut output = self
            .0
            .owned_output
            .lock()
            .map_err(|_| anyhow::anyhow!("Hub output poisoned"))?;
        anyhow::ensure!(output.is_none(), "Hub output already configured");
        *output = Some((tx, stop));
        Ok(rx)
    }
    pub(super) fn emit_owned(&self, event: Event, spec: Option<moli_core::PointSpec>) {
        self.emit(event.clone());
        self.export_owned(event, spec);
    }
    fn export_owned(&self, event: Event, spec: Option<moli_core::PointSpec>) {
        if let Ok(output) = self.0.owned_output.lock()
            && let Some((tx, stop)) = output.as_ref()
            && tx
                .try_send(crate::mqtt::OwnedOutput { event, spec })
                .is_err()
        {
            stop.cancel();
        }
    }
    pub(super) fn pulse_occurrence(&self, device: &DeviceId, key: &str, value: &moli_core::Value) {
        match self.publish_occurrence(device, key, value, None, None, false) {
            Ok(occurrence) if self.driver_facade(&device.instance()).is_some() => {
                self.export_owned(Event::Occurrence { occurrence }, None);
            }
            Err(error) => tracing::warn!(%error,%device,key,"occurrence was not published"),
            _ => {}
        }
    }
    pub(crate) fn stamp_owned(
        &self,
        point: &PointId,
        value: &moli_core::Value,
        stamp: crate::mqtt::Stamp,
    ) {
        let mut model = self.write();
        if point
            .split()
            .and_then(|(d, k)| model.states.get(&d)?.get(k))
            .is_some_and(|sample| sample.value == *value)
        {
            model.module_stamps.insert(point.clone(), stamp);
        }
    }
    pub(crate) fn install_driver_facades(
        &self,
        entries: BTreeMap<InstanceId, Arc<crate::mqtt::legacy::Ingress>>,
    ) -> anyhow::Result<()> {
        self.0
            .facades
            .0
            .set(entries)
            .map_err(|_| anyhow::anyhow!("facade already configured"))
    }
    pub(crate) fn driver_facade(
        &self,
        id: &InstanceId,
    ) -> Option<Arc<crate::mqtt::legacy::Ingress>> {
        self.0.facades.0.get()?.get(id).cloned()
    }
    pub(crate) fn cached_driver_sample(
        &self,
        device: &DeviceId,
        native: &str,
        encoded: &str,
    ) -> Option<Sample> {
        let model = self.read();
        model
            .states
            .get(device)
            .and_then(|s| s.get(encoded))
            .or_else(|| model.restored.get(device).and_then(|s| s.get(native)))
            .cloned()
    }
    pub(crate) fn saved_point_keys(&self, device: &DeviceId) -> Vec<Arc<str>> {
        self.read()
            .restored
            .get(device)
            .map(|s| s.keys().cloned().collect())
            .unwrap_or_default()
    }
    pub(super) fn cache_states(&self, model: &Model) -> States {
        let mut all = model.restored.clone();
        for (device, samples) in &model.states {
            let source = self.driver_facade(&device.instance());
            let copied = samples
                .iter()
                .filter(|(key, _)| {
                    model
                        .devices
                        .get(device)
                        .and_then(|d| d.point(key))
                        .is_none_or(|p| p.kind.uses_state_cache())
                })
                .map(|(key, sample)| {
                    let mut sample = sample.clone();
                    let key = if let Some(source) = &source {
                        if let Some(stamp) = model.module_stamps.get(&PointId::new(device, key)) {
                            sample.ts = stamp.source_ms;
                        }
                        source.native_key(device, key)
                    } else {
                        key.clone()
                    };
                    (key, sample)
                })
                .collect();
            all.insert(device.clone(), copied);
        }
        all.retain(|_, samples| !samples.is_empty());
        all
    }

    pub(super) fn facade_upsert(&self, device: &Device) -> bool {
        if let Some(source) = self.driver_facade(&device.instance) {
            let new = !source.contains(&device.id);
            source.upsert(device.clone());
            if new {
                for point in &device.points {
                    if !point.kind.uses_state_cache()
                        || matches!(point.kind, moli_core::Kind::EnumCode { .. })
                        || moli_core::privacy::code_property(&point.key)
                    {
                        continue;
                    }
                    let encoded = source
                        .point(&device.id, &point.key)
                        .and_then(|p| p.split().map(|(_, k)| k.to_owned()));
                    if let Some(sample) = encoded
                        .as_ref()
                        .and_then(|key| self.cached_driver_sample(&device.id, &point.key, key))
                        && validate(&point.kind, &sample.value).is_ok()
                    {
                        source.restore(&device.id, &point.key, sample);
                    }
                }
            }
            return true;
        }
        false
    }
}
