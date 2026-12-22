//! Read compatibility regressions, using the existing local/TCP facade Rig.
use super::*;
use moli_core::{Device, Kind, Unit};
use std::{future::Future, pin::Pin};

type CaseFuture<'a> = Pin<Box<dyn Future<Output = Result<()>> + 'a>>;
type Scenario = for<'a> fn(&'a mut Case) -> CaseFuture<'a>;

#[derive(Clone, Debug, PartialEq)]
struct SampleRef {
    value: Value,
    source_ms: u64,
    contact: u64,
}

struct Case {
    rig: Rig,
    capture: Capture,
    traces: mpsc::Receiver<ProbeEvent>,
    device: Device,
    native: String,
    target: Option<PointId>,
    evidence: Vec<ProbeEvent>,
}

impl Case {
    async fn start(mode: Mode, native: &str) -> Result<Self> {
        let source = format!("cr_{}", nonce()?);
        let (capture, traces) = Capture::start(
            std::slice::from_ref(&source),
            moli_modules::wire::MAX_POINTS,
        )?;
        let rig = Rig::start(mode, &source).await?;
        let mut device = Synthetic::new("one").device("device");
        let original = if native == "color.x" { "color.x" } else { "on" };
        let mut neighbor = device.point("on").unwrap().clone();
        let point = device
            .points
            .iter_mut()
            .find(|p| p.key.as_ref() == original)
            .unwrap();
        point.key = native.into();
        point.label = "Tracked synthetic point".into();
        neighbor.key = "neighbor".into();
        neighbor.label = "Synthetic neighbor".into();
        neighbor.kind = Kind::Binary;
        neighbor.unit = None;
        neighbor.access.read = true;
        device.points.push(neighbor);
        Ok(Self {
            rig,
            capture,
            traces,
            device,
            native: native.into(),
            target: None,
            evidence: Vec::new(),
        })
    }

    fn point(&self) -> PointId {
        self.target.clone().unwrap()
    }

    fn neighbor(&self) -> PointId {
        PointId::new(&self.device.id, "neighbor")
    }

    async fn publish(&mut self, frames: &[Frame]) -> Result<()> {
        for frame in frames {
            if let Frame::Observe { point, .. } = frame {
                let (id, key) = point.split().unwrap();
                let owner = &self.rig.fixture.actor.owners["one"];
                let readable = owner
                    .description
                    .as_ref()
                    .and_then(|d| d.devices.iter().find(|d| d.id == id))
                    .and_then(|d| d.point(key))
                    .is_some_and(|p| p.access.read);
                anyhow::ensure!(
                    readable,
                    "cached-read invariant: an unreadable Observe was prepared"
                );
            }
            let bytes = frame.encode()?;
            anyhow::ensure!(
                self.rig.publisher.admit(&topic("in", "one"), &bytes)
                    == moli_courtier::Publication::Admitted,
                "native publication refused"
            );
            tokio::time::timeout(Duration::from_secs(2), async {
                loop {
                    let packet = self.rig.fixture.actor.link.recv().await?;
                    let exact = packet.topic == topic("in", "one") && packet.body == bytes;
                    self.rig.fixture.actor.packet(packet);
                    if exact {
                        return Ok::<_, anyhow::Error>(());
                    }
                }
            })
            .await??;
        }
        Ok(())
    }

    fn frames(&mut self) -> Result<Vec<Frame>> {
        self.rig.facade.frames_for_contract_test("one")
    }

    async fn install(&mut self) -> Result<()> {
        let frames = self.frames()?;
        self.publish(&frames).await?;
        while self.rig.fixture.actor.next_metadata().is_some() {
            self.rig.fixture.actor.step_metadata()?;
        }
        let owner = &self.rig.fixture.actor.owners["one"];
        anyhow::ensure!(
            owner.metadata_ready.load(Ordering::Acquire) && owner.candidate.is_none(),
            "inventory not committed/exported"
        );
        anyhow::ensure!(
            self.rig.facade.cache_read_test_ready("one"),
            "exact source schema not ready"
        );
        if let Some(point) = owner
            .description
            .as_ref()
            .and_then(|d| d.devices.iter().find(|d| d.id == self.device.id))
            .and_then(|d| {
                d.points
                    .iter()
                    .find(|p| p.label.as_ref() == "Tracked synthetic point")
            })
        {
            self.target = Some(PointId::new(&self.device.id, &point.key));
        }
        Ok(())
    }

    async fn initialize(
        &mut self,
        value: Option<Value>,
        neighbor: bool,
        pulse: bool,
        availability: bool,
    ) -> Result<Vec<Frame>> {
        self.rig.context.upsert_device(self.device.clone());
        if let Some(value) = value {
            self.rig
                .context
                .set_state(&self.device.id, &self.native, value);
        }
        if neighbor {
            self.rig
                .context
                .set_state(&self.device.id, "neighbor", Value::Bool(true));
        }
        if pulse {
            self.rig
                .context
                .pulse_state(&self.device.id, "press", Value::Null);
        }
        if availability {
            self.rig.context.set_availability(&self.device.id, true);
        }
        self.rig.context.ready();
        self.install().await?;
        let frames = self.frames()?;
        self.publish(&frames).await?;
        anyhow::ensure!(
            self.rig.fixture.actor.owners["one"].resync.is_none(),
            "initial repair unexpectedly armed"
        );
        Ok(frames)
    }

    async fn update(&mut self) -> Result<Vec<Frame>> {
        self.rig.context.upsert_device(self.device.clone());
        self.install().await?;
        let frames = self.frames()?;
        self.publish(&frames).await?;
        no_actions(&frames)?;
        anyhow::ensure!(
            self.rig.fixture.actor.owners["one"].resync.is_none(),
            "inventory replay induced a repair"
        );
        Ok(frames)
    }

    async fn measure(&mut self, value: Value) -> Result<SampleRef> {
        self.rig
            .context
            .set_state(&self.device.id, &self.native, value.clone());
        let mut expected = None;
        while let Ok(event) = self.traces.try_recv() {
            if let ProbeEvent::Presented(p) = &event
                && p.device == self.device.id
                && p.key == self.native
                && p.value == value
                && !p.cached
            {
                anyhow::ensure!(
                    p.schema.access.read && !p.pulse,
                    "unexpected presentation policy"
                );
                expected = Some(SampleRef {
                    value: p.value.clone(),
                    source_ms: p.source_ms,
                    contact: p.contact,
                });
            }
            self.evidence.push(event);
        }
        let expected =
            expected.ok_or_else(|| anyhow::anyhow!("missing independent native presentation"))?;
        let frames = self.frames()?;
        expect_sample(&frames, &self.point(), &expected, false)?;
        self.publish(&frames).await?;
        anyhow::ensure!(
            self.rig
                .fixture
                .actor
                .hub
                .state(&self.point())
                .is_some_and(|s| s.value == value),
            "new native value was not admitted"
        );
        Ok(expected)
    }

    async fn repair(&mut self) -> Result<Vec<Frame>> {
        let attempts = self.rig.fixture.actor.owners["one"].resync_attempts;
        let actor = &mut self.rig.fixture.actor;
        crate::mqtt::recovery::request(
            &actor.hub,
            actor.owners.get_mut("one").unwrap(),
            false,
            &actor.publisher,
            &actor.rank,
        );
        let request = actor.owners["one"].resync.as_ref().unwrap().id.clone();
        crate::mqtt::health::probe_snapshot(&actor.owners["one"], &request, "before");
        let control = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                tokio::select! {
                    packet = self.rig.controls.recv() => {
                        let packet = packet.ok_or_else(|| anyhow::anyhow!("native reader closed"))?;
                        anyhow::ensure!(!packet.topic.starts_with("moli/v1/cmd/"), "repair replayed a command");
                        let frame = Frame::decode(&packet.body)?;
                        if let Frame::Resync { id, .. } = &frame {
                            anyhow::ensure!(*id == request, "unexpected repair identity");
                            return Ok::<_, anyhow::Error>(frame);
                        }
                    }
                    packet = self.rig.fixture.actor.link.recv() => self.rig.fixture.actor.packet(packet?),
                }
            }
        }).await??;
        let before = self.rig.fixture.actor.owners["one"].sequence;
        let frames = self.rig.facade.cache_read_test_resync(control)?;
        no_actions(&frames)?;
        let (first, last) = frames
            .iter()
            .find_map(|frame| match frame {
                Frame::Synced { first, last, .. } => Some((*first, *last)),
                _ => None,
            })
            .ok_or_else(|| anyhow::anyhow!("missing Synced"))?;
        let numbered = frames
            .iter()
            .filter(|frame| matches!(frame, Frame::Observe { .. } | Frame::Availability { .. }))
            .count() as u64;
        anyhow::ensure!(
            first == before + 1 && last == before + numbered,
            "incoherent Synced range"
        );
        self.publish(&frames).await?;
        let owner = &self.rig.fixture.actor.owners["one"];
        anyhow::ensure!(
            owner.resync.is_none()
                && owner.sequence == last
                && owner.active.load(Ordering::Acquire),
            "Synced did not finish the actual repair"
        );
        anyhow::ensure!(
            owner.resync_attempts == attempts + 1,
            "repair retried unexpectedly"
        );
        crate::mqtt::health::probe_snapshot(owner, &request, "after");
        Ok(frames)
    }

    async fn close(mut self) -> Result<()> {
        let frozen = self.capture.try_freeze();
        eprintln!("CACHE_READ_CLOSE_BEGIN");
        let mut events = self.evidence;
        if frozen {
            while let Some(event) = self.traces.recv().await {
                events.push(event);
            }
        } else {
            self.traces.close();
        }
        let losses = self.capture.losses();
        let mut unexpected_command = false;
        while let Ok(packet) = self.rig.controls.try_recv() {
            unexpected_command |= packet.topic.starts_with("moli/v1/cmd/");
        }
        let collected = self.rig.close().await;
        anyhow::ensure!(frozen, "capture still busy");
        anyhow::ensure!(!unexpected_command, "unexpected native command");
        collected?;
        anyhow::ensure!(losses == 0, "capture lost evidence");
        for before in events.iter().filter_map(|e| match e {
            ProbeEvent::Health(h) if h.phase == "before" => Some(h),
            _ => None,
        }) {
            let after = events
                .iter()
                .find_map(|e| match e {
                    ProbeEvent::Health(h) if h.phase == "after" && h.request == before.request => {
                        Some(h)
                    }
                    _ => None,
                })
                .ok_or_else(|| anyhow::anyhow!("missing health checkpoint"))?;
            anyhow::ensure!(
                before.contacts == after.contacts && before.devices == after.devices,
                "cached repair rejuvenated contact"
            );
        }
        Ok(())
    }
}

fn no_actions(frames: &[Frame]) -> Result<()> {
    anyhow::ensure!(
        !frames
            .iter()
            .any(|f| matches!(f, Frame::Occur { .. } | Frame::Command { .. })),
        "cached replay produced an occurrence or order"
    );
    Ok(())
}

fn samples(frames: &[Frame], point: &PointId) -> Vec<SampleRef> {
    frames
        .iter()
        .filter_map(|frame| match frame {
            Frame::Observe {
                point: p,
                value,
                source_ms,
                contact,
                ..
            } if p == point => Some(SampleRef {
                value: value.clone(),
                source_ms: *source_ms,
                contact: *contact,
            }),
            _ => None,
        })
        .collect()
}

fn expect_sample(
    frames: &[Frame],
    point: &PointId,
    expected: &SampleRef,
    cached: bool,
) -> Result<()> {
    anyhow::ensure!(
        samples(frames, point) == [expected.clone()],
        "sample date/contact/value changed"
    );
    anyhow::ensure!(frames.iter().any(|f| matches!(f, Frame::Observe { point: p, cached: c, pulse: false, .. } if p == point && *c == cached)), "unexpected sample provenance");
    Ok(())
}

async fn run_case(name: &str, modes: &[Mode], native: &str, scenario: Scenario) {
    for &mode in modes {
        eprintln!("CACHE_READ_CASE_BEGIN name={name} mode={mode:?}");
        let mut case = Case::start(mode, native).await.unwrap();
        let result = scenario(&mut case).await;
        let closed = case.close().await;
        eprintln!(
            "CACHE_READ_CASE name={name} mode={mode:?} result={result:?} collected={closed:?}"
        );
        result.unwrap();
        closed.unwrap();
    }
}

fn allowed(case: &mut Case) -> CaseFuture<'_> {
    Box::pin(async move {
        let frames = case
            .initialize(Some(Value::Bool(false)), true, true, false)
            .await?;
        let point = case.point();
        let neighbor = case.neighbor();
        let tracked = samples(&frames, &point).pop().unwrap();
        let peer = samples(&frames, &neighbor).pop().unwrap();
        case.device.native_name = "Allowed synthetic replacement".into();
        let frames = case.update().await?;
        expect_sample(&frames, &point, &tracked, true)?;
        expect_sample(&frames, &neighbor, &peer, true)?;
        let fresh = case.measure(Value::Bool(true)).await?;
        anyhow::ensure!(
            fresh.contact > tracked.contact,
            "new measurement reused old contact"
        );
        let replay = case.repair().await?;
        expect_sample(&replay, &point, &fresh, true)?;
        expect_sample(&replay, &neighbor, &peer, true)
    })
}

fn withdraw_and_return(case: &mut Case) -> CaseFuture<'_> {
    Box::pin(async move {
        let frames = case
            .initialize(Some(Value::Bool(false)), true, true, false)
            .await?;
        let point = case.point();
        let neighbor = case.neighbor();
        let tracked = samples(&frames, &point).pop().unwrap();
        let peer = samples(&frames, &neighbor).pop().unwrap();
        let official = case.rig.fixture.actor.hub.state(&point).unwrap();
        let stamp =
            serde_json::to_value(case.rig.fixture.actor.hub.module_present(&point).unwrap().1)?;
        case.device
            .points
            .iter_mut()
            .find(|p| p.key.as_ref() == case.native)
            .unwrap()
            .access
            .read = false;
        let frames = case.update().await?;
        anyhow::ensure!(
            samples(&frames, &point).is_empty(),
            "revoked cache replayed"
        );
        expect_sample(&frames, &neighbor, &peer, true)?;
        anyhow::ensure!(
            case.rig.fixture.actor.hub.state(&point).unwrap() == official,
            "Hub present was rewritten"
        );
        anyhow::ensure!(
            serde_json::to_value(case.rig.fixture.actor.hub.module_present(&point).unwrap().1)?
                == stamp,
            "Hub stamp was rewritten"
        );
        case.device
            .points
            .iter_mut()
            .find(|p| p.key.as_ref() == case.native)
            .unwrap()
            .access
            .read = true;
        let frames = case.update().await?;
        anyhow::ensure!(
            samples(&frames, &point).is_empty(),
            "read return resurrected old Source cache"
        );
        expect_sample(&frames, &neighbor, &peer, true)?;
        anyhow::ensure!(
            serde_json::to_value(case.rig.fixture.actor.hub.module_present(&point).unwrap().1)?
                == stamp,
            "return without measurement changed Hub stamp"
        );
        anyhow::ensure!(
            case.rig.fixture.actor.hub.state(&point).unwrap() == official,
            "return without measurement changed Hub sample"
        );
        let fresh = case.measure(Value::Bool(true)).await?;
        anyhow::ensure!(
            fresh.contact > tracked.contact,
            "new measurement reused contact"
        );
        let replay = case.repair().await?;
        expect_sample(&replay, &point, &fresh, true)?;
        expect_sample(&replay, &neighbor, &peer, true)
    })
}

fn queued_old_state(case: &mut Case) -> CaseFuture<'_> {
    Box::pin(async move {
        case.initialize(None, true, false, false).await?;
        let point = case.point();
        anyhow::ensure!(
            case.rig.fixture.actor.hub.state(&point).is_none(),
            "target cache must start empty"
        );
        case.rig
            .context
            .set_state(&case.device.id, &case.native, Value::Bool(true));
        case.device
            .points
            .iter_mut()
            .find(|p| p.key.as_ref() == case.native)
            .unwrap()
            .access
            .read = false;
        let frames = case.update().await?;
        anyhow::ensure!(
            samples(&frames, &point).is_empty(),
            "old queued state bypassed current read guard"
        );
        case.device
            .points
            .iter_mut()
            .find(|p| p.key.as_ref() == case.native)
            .unwrap()
            .access
            .read = true;
        let frames = case.update().await?;
        anyhow::ensure!(
            samples(&frames, &point).is_empty(),
            "old state was merely postponed"
        );
        anyhow::ensure!(
            case.rig.fixture.actor.hub.state(&point).is_none(),
            "old queued state entered Hub"
        );
        let frames = case.repair().await?;
        anyhow::ensure!(
            samples(&frames, &point).is_empty(),
            "old state refilled the cache"
        );
        Ok(())
    })
}

fn empty_cache(case: &mut Case) -> CaseFuture<'_> {
    Box::pin(async move {
        case.initialize(None, false, false, false).await?;
        let frames = case.repair().await?;
        anyhow::ensure!(
            frames.len() == 1
                && matches!(
                    frames[0],
                    Frame::Synced {
                        first: 1,
                        last: 0,
                        ..
                    }
                ),
            "empty cache needs a coherent empty range"
        );
        case.rig.context.set_availability(&case.device.id, true);
        let frames = case.frames()?;
        case.publish(&frames).await?;
        let contact = frames
            .iter()
            .find_map(|f| match f {
                Frame::Availability { contact, .. } => Some(*contact),
                _ => None,
            })
            .unwrap();
        let replay = case.repair().await?;
        anyhow::ensure!(
            !replay.iter().any(|f| matches!(f, Frame::Observe { .. })),
            "empty state cache invented value"
        );
        anyhow::ensure!(replay.iter().any(|f| matches!(f, Frame::Availability { contact: c, cached: true, .. } if *c == contact)), "availability reference changed");
        Ok(())
    })
}

fn changed_shape(case: &mut Case) -> CaseFuture<'_> {
    Box::pin(async move {
        let initial = if case.native == "color.x" {
            Value::Float(0.5)
        } else {
            Value::Bool(false)
        };
        case.initialize(Some(initial), true, false, false).await?;
        let old = case.point();
        let original_native = case.native.clone();
        let original_spec = case.device.point(&case.native).unwrap().clone();
        if case.native == "color.x" {
            case.device
                .points
                .iter_mut()
                .find(|p| p.key.as_ref() == case.native)
                .unwrap()
                .unit = Some(Unit::Percent);
        } else {
            case.device
                .points
                .iter_mut()
                .find(|p| p.key.as_ref() == case.native)
                .unwrap()
                .kind = Kind::Enum {
                values: vec!["off".into(), "on".into()],
            };
        }
        let frames = case.update().await?;
        anyhow::ensure!(
            samples(&frames, &old).is_empty(),
            "incompatible shape retained cache"
        );
        case.device.points.retain(|p| p.key.as_ref() != case.native);
        let frames = case.update().await?;
        anyhow::ensure!(samples(&frames, &old).is_empty(), "removed point replayed");
        anyhow::ensure!(
            case.rig.fixture.actor.hub.state(&old).is_none(),
            "existing point removal semantics changed"
        );
        let mut returned = original_spec;
        returned.key = "renamed".into();
        case.device.points.push(returned);
        case.native = "renamed".into();
        let frames = case.update().await?;
        anyhow::ensure!(
            samples(&frames, &case.point()).is_empty() && samples(&frames, &old).is_empty(),
            "renamed key inherited an old sample"
        );
        case.device
            .points
            .iter_mut()
            .find(|p| p.key.as_ref() == "renamed")
            .unwrap()
            .key = original_native.as_str().into();
        case.native = original_native;
        let frames = case.update().await?;
        anyhow::ensure!(
            case.point() == old && samples(&frames, &old).is_empty(),
            "key rollback resurrected old cache"
        );
        Ok(())
    })
}

fn removed_device(case: &mut Case) -> CaseFuture<'_> {
    Box::pin(async move {
        let frames = case
            .initialize(Some(Value::Bool(false)), true, false, false)
            .await?;
        let point = case.point();
        let tracked = samples(&frames, &point).pop().unwrap();
        let sample = case.rig.fixture.actor.hub.state(&point).unwrap();
        let wire = point.split().unwrap().1.to_owned();
        case.rig.context.remove_device(&case.device.id);
        case.install().await?;
        let frames = case.frames()?;
        case.publish(&frames).await?;
        anyhow::ensure!(
            samples(&frames, &point).is_empty(),
            "absent device replayed"
        );
        let source = case
            .rig
            .fixture
            .actor
            .hub
            .driver_facade(&"one".into())
            .unwrap();
        anyhow::ensure!(
            source.native_key(&case.device.id, &wire).as_ref() == case.native,
            "historical key mapping was purged"
        );
        anyhow::ensure!(
            case.rig.fixture.actor.hub.state(&point).unwrap().ts == sample.ts,
            "missing device present was purged"
        );
        let frames = case.update().await?;
        let restored = samples(&frames, &point).pop().unwrap();
        anyhow::ensure!(
            restored.value == tracked.value
                && restored.source_ms == sample.ts
                && restored.contact > tracked.contact,
            "device restoration contract changed"
        );
        expect_sample(&frames, &point, &restored, true)?;
        anyhow::ensure!(case.point() == point, "key mapping changed after return");
        Ok(())
    })
}

const MODES: &[Mode] = &[Mode::Merged, Mode::Grouped, Mode::Isolated];

#[tokio::test]
async fn cache_read_guard_allowed_and_repair_keep_reference() {
    run_case("allowed", MODES, "on", allowed).await;
}
#[tokio::test]
async fn cache_read_guard_withdraw_return_and_new_measurement() {
    run_case("withdraw-return", MODES, "on", withdraw_and_return).await;
}
#[tokio::test]
async fn cache_read_guard_queued_state_uses_current_permission() {
    run_case("queued", MODES, "on", queued_old_state).await;
}
#[tokio::test]
async fn cache_read_guard_empty_synced_and_availability() {
    run_case("empty", MODES, "on", empty_cache).await;
}
#[tokio::test]
async fn cache_read_guard_shape_and_point_removal() {
    run_case("type", MODES, "on", changed_shape).await;
    run_case("unit", MODES, "color.x", changed_shape).await;
}
#[tokio::test]
async fn cache_read_guard_device_return_preserves_native_key() {
    run_case("device-return", MODES, "legacy/key", removed_device).await;
}
