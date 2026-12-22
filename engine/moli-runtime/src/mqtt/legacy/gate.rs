//! Private level notification; never a second value ingress or packet queue.
use super::budget::{BudgetBook, Charge, Payer, Refusal};
use super::{Event, QUEUE};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

#[derive(Debug)]
struct Queue {
    closed: bool,
    events: VecDeque<Event>,
    /// H6: capacity × `size_of::<Event>()`, kept while the capacity is kept (§ 4).
    backing: Charge,
    /// H2, H5, H16: what the queued events hold (`cost::event`).
    contents: Charge,
}

/// Events moved out of the Inbox (T1): their charge travels with them, the
/// `Vec`'s own charge is released when this is dropped.
#[derive(Debug)]
pub(super) struct Moved {
    pub events: Vec<Event>,
    pub contents: Charge,
    _vec: Charge,
}

#[derive(Debug)]
pub(super) struct Inbox(Mutex<Queue>);
impl Inbox {
    /// An Inbox charged to `payer`.
    pub fn charged(book: &Arc<BudgetBook>, payer: Payer) -> Result<Self, Refusal> {
        let backing = book.reserve(payer, 0)?;
        let contents = backing.sibling(0)?;
        Ok(Self(Mutex::new(Queue {
            closed: false,
            events: VecDeque::new(),
            backing,
            contents,
        })))
    }
    /// Queues `event`, whose content `paid` already covers (`cost::event`).
    /// `paid` may bound it from above (a copy is never larger than its
    /// original); the excess is released at once.
    pub fn push(&self, event: Event, mut paid: Charge) -> bool {
        let cost = super::cost::event(&event);
        debug_assert!(paid.amount() >= cost);
        paid.shrink(paid.amount().saturating_sub(cost));
        let Ok(mut queue) = self.0.lock() else {
            return false;
        };
        let Queue {
            closed,
            events,
            backing,
            contents,
        } = &mut *queue;
        if *closed || events.len() >= QUEUE {
            return false;
        }
        if events.len() == events.capacity() {
            // R3 (B1 of review 5d36be3e): the whole new capacity is reserved
            // before the reallocation, while the old backing still exists,
            // with the growth `push_back` would choose (max(4, next power
            // of 2)); the old backing is released after its real drop.
            let old = backing_cost(events.capacity());
            let grown = (events.capacity() + 1).next_power_of_two().max(4);
            if backing.grow(backing_cost(grown)).is_err() {
                return false;
            }
            events.reserve_exact(grown - events.len());
            debug_assert_eq!(events.capacity(), grown);
            backing.shrink(old);
        }
        events.push_back(event);
        contents.absorb(paid);
        true
    }
    pub fn close(&self) {
        if let Ok(mut queue) = self.0.lock() {
            queue.closed = true;
            queue.events.clear();
            let held = queue.contents.amount();
            queue.contents.shrink(held);
        }
    }
    #[cfg(test)]
    pub fn charge(&self) -> Option<u64> {
        Some(self.0.lock().ok()?.backing.amount())
    }
    #[cfg(test)]
    pub fn contents(&self) -> Option<u64> {
        Some(self.0.lock().ok()?.contents.amount())
    }
    /// T1 (C1): counts the `n` events to move without allocating, reserves
    /// `n × size_of::<Event>()`, then allocates once. A refusal moves nothing.
    fn moved(queue: &mut Queue, n: usize) -> Result<Moved, Refusal> {
        let vec = queue
            .contents
            .sibling(super::cost::bytes(n * std::mem::size_of::<Event>()))?;
        Ok(Moved {
            events: Vec::with_capacity(n),
            contents: queue.contents.split(0),
            _vec: vec,
        })
    }
    fn carry(queue: &mut Queue, moved: &mut Moved, event: &mut Event) {
        let event = std::mem::replace(event, Event::Taken);
        moved
            .contents
            .absorb(queue.contents.split(super::cost::event(&event)));
        moved.events.push(event);
    }
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
    pub fn inventory(&self, cancel_previous: bool) -> Result<(Moved, usize), Refusal> {
        let inventory = |e: &Event| matches!(e, Event::Upsert(_) | Event::Remove(_));
        let mut guard = self.queue();
        let queue = &mut *guard;
        let n = queue.events.iter().filter(|e| inventory(e)).count();
        let mut moved = Self::moved(queue, n)?;
        let boundary = queue.events.iter().rposition(inventory);
        let mut events = std::mem::take(&mut queue.events);
        let (mut cancelled, mut freed) = (0, 0_u64);
        let mut index = 0;
        events.retain_mut(|event| {
            let previous = cancel_previous && boundary.is_some_and(|last| index < last);
            index += 1;
            if inventory(event) {
                Self::carry(queue, &mut moved, event);
                false
            } else if let Event::State { pulse, cached, .. } = event {
                if previous && *pulse {
                    cancelled += 1;
                    freed = freed.saturating_add(super::cost::event(event));
                    false
                } else {
                    if previous {
                        *cached = true;
                    }
                    true
                }
            } else {
                true
            }
        });
        queue.events = events;
        // Released after the real drop of the cancelled pulses (§ 4).
        queue.contents.shrink(freed);
        Ok((moved, cancelled))
    }
    /// Moves the eligible events out (T1).
    pub fn take(&self, mut eligible: impl FnMut(&Event) -> bool) -> Result<Moved, Refusal> {
        let mut guard = self.queue();
        let queue = &mut *guard;
        let n = queue.events.iter().filter(|e| eligible(e)).count();
        let mut moved = Self::moved(queue, n)?;
        let mut events = std::mem::take(&mut queue.events);
        events.retain_mut(|event| {
            if eligible(event) {
                Self::carry(queue, &mut moved, event);
                false
            } else {
                true
            }
        });
        queue.events = events;
        Ok(moved)
    }
    /// Drops the matching events: a pure release path, never reserves (P4).
    pub fn discard(&self, mut matching: impl FnMut(&Event) -> bool) -> usize {
        let mut guard = self.queue();
        let queue = &mut *guard;
        let mut events = std::mem::take(&mut queue.events);
        let (before, mut freed) = (events.len(), 0_u64);
        events.retain(|event| {
            let drop = matching(event);
            if drop {
                freed = freed.saturating_add(super::cost::event(event));
            }
            !drop
        });
        queue.events = events;
        queue.contents.shrink(freed);
        before - queue.events.len()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SchemaIdentity {
    pub epoch: String,
    pub module: String,
    pub source: String,
    pub generation: String,
    pub catalogue: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SchemaState {
    Waiting,
    Ready,
    Incomplete,
    Terminal,
}

#[derive(Debug, Default)]
pub(super) struct Schema {
    origin: Option<(String, String)>,
    wanted: Option<(String, u32)>,
    anchor: Option<(String, String, String)>,
    level: Option<(SchemaIdentity, SchemaState)>,
}
impl Schema {
    #[cfg(any(test, feature = "facade-contract-test"))]
    pub fn probe_source(&self) -> Option<String> {
        self.origin.as_ref().map(|(_, source)| source.clone())
    }
    pub fn new(module: &str, source: &str) -> Self {
        Self {
            origin: Some((module.into(), source.into())),
            ..Self::default()
        }
    }
    pub fn expect(&mut self, generation: &str, catalogue: u32) {
        if self
            .wanted
            .as_ref()
            .is_none_or(|(expected_generation, cat)| {
                expected_generation != generation || *cat != catalogue
            })
        {
            self.wanted = Some((generation.into(), catalogue));
            self.level = None;
        }
    }
    pub fn bind(&mut self, epoch: &str, module: &str, source: &str) -> anyhow::Result<()> {
        anyhow::ensure!(self.anchor.is_none(), "facade schema already bound");
        anyhow::ensure!(
            self.origin
                .as_ref()
                .is_none_or(
                    |(expected_module, expected_source)| expected_module == module
                        && expected_source == source
                ),
            "facade source definition changed"
        );
        self.anchor = Some((epoch.into(), module.into(), source.into()));
        Ok(())
    }
    pub fn notify(&mut self, identity: SchemaIdentity, state: SchemaState) -> bool {
        if self.wanted.as_ref().is_some_and(|(generation, catalogue)| {
            *generation != identity.generation || *catalogue != identity.catalogue
        }) {
            return false;
        }
        if self.anchor.as_ref().is_none_or(|(epoch, module, source)| {
            *epoch != identity.epoch || *module != identity.module || *source != identity.source
        }) {
            return false;
        }
        if self.level.as_ref() == Some(&(identity.clone(), state)) {
            return false;
        }
        self.level = Some((identity, state));
        true
    }
    pub fn failed(&self) -> bool {
        self.level.as_ref().is_some_and(|(_, state)| {
            matches!(state, SchemaState::Incomplete | SchemaState::Terminal)
        })
    }
    pub fn state(&self, generation: &str, catalogue: u32) -> SchemaState {
        self.level
            .as_ref()
            .filter(|(id, _)| id.generation == generation && id.catalogue == catalogue)
            .map_or(SchemaState::Waiting, |(_, state)| *state)
    }
}

/// H6 (E, M2): the backing of `capacity` events.
fn backing_cost(capacity: usize) -> u64 {
    u64::try_from(capacity.saturating_mul(std::mem::size_of::<Event>())).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::super::{Arc, BTreeMap, Facade, Frame, Ingress, Spec, Value, actor};
    use super::*;
    use crate::{Hub, HubOptions};
    use moli_core::DeviceId;
    use moli_modules::{Module, fixtures::synthetic::Synthetic, health::Cadence};
    use tokio_util::sync::CancellationToken;

    fn fixture() -> (Facade, Arc<Ingress>) {
        let hub = Hub::new(HubOptions::default()).unwrap();
        let spec = Spec {
            module: Module {
                id: "one".into(),
                kind: "synthetic".into(),
                source_ref: "source".into(),
                enabled: true,
            },
            cadence: Cadence::default(),
            devices: BTreeMap::new(),
        };
        let mut facade = Facade::prepare(&hub, &[spec], CancellationToken::new()).unwrap();
        let ingress = hub.driver_facade(&"one".into()).unwrap();
        ingress.bind_schema("epoch", "one", "source").unwrap();
        ingress.upsert(Synthetic::new("one").device("device"));
        ingress.state(&DeviceId::from("one:device"), "on", Value::Bool(true), true);
        facade.sources.get_mut("one").unwrap().flush().unwrap();
        (facade, ingress)
    }
    fn identity(facade: &Facade) -> SchemaIdentity {
        let source = &facade.sources["one"];
        SchemaIdentity {
            epoch: "epoch".into(),
            module: "one".into(),
            source: "source".into(),
            generation: source.generation.clone(),
            catalogue: source.catalogue,
        }
    }
    fn sequence(facade: &Facade) -> u64 {
        let Frame::Seen { sequence, .. } = facade.sources["one"].seen() else {
            unreachable!()
        };
        sequence
    }
    #[test]
    fn schema_gate_releases_one_first_presentation_only_for_the_exact_identity() {
        let (mut facade, ingress) = fixture();
        let right = identity(&facade);
        facade.sources.get_mut("one").unwrap().outgoing.clear();
        for field in ["epoch", "module", "source", "generation", "catalogue"] {
            let mut wrong = right.clone();
            match field {
                "epoch" => wrong.epoch = "old".into(),
                "module" => wrong.module = "other".into(),
                "source" => wrong.source = "other".into(),
                "generation" => wrong.generation = "old".into(),
                _ => wrong.catalogue += 1,
            }
            ingress.schema_level(wrong, SchemaState::Ready);
            facade.sources.get_mut("one").unwrap().flush().unwrap();
            assert_eq!(sequence(&facade), 0, "an unrelated ready released input");
        }
        ingress.schema_level(right, SchemaState::Ready);
        let source = facade.sources.get_mut("one").unwrap();
        source.flush().unwrap();
        assert!(matches!(
            source
                .outgoing
                .pop_front()
                .map(super::super::source::Popped::into_frame),
            Some(Frame::Observe {
                pulse: true,
                sequence: 1,
                cached: false,
                ..
            })
        ));
        source.flush().unwrap();
        assert!(source.outgoing.is_empty());
    }
    #[test]
    fn schema_gate_old_ready_does_not_release_a_replacement() {
        let (mut facade, ingress) = fixture();
        let old = identity(&facade);
        facade.sources.get_mut("one").unwrap().outgoing.clear();
        let mut device = Synthetic::new("one").device("device");
        device.native_name = "Changed".into();
        ingress.upsert(device);
        ingress.state(
            &DeviceId::from("one:device"),
            "on",
            Value::Bool(false),
            true,
        );
        ingress.schema_level(old.clone(), SchemaState::Ready);
        facade.sources.get_mut("one").unwrap().flush().unwrap();
        let new = identity(&facade);
        assert_ne!(new, old);
        assert_eq!(sequence(&facade), 0);
        facade.sources.get_mut("one").unwrap().outgoing.clear();
        ingress.schema_level(old, SchemaState::Ready);
        facade.sources.get_mut("one").unwrap().flush().unwrap();
        assert_eq!(sequence(&facade), 0);
        ingress.schema_level(new, SchemaState::Ready);
        facade.sources.get_mut("one").unwrap().flush().unwrap();
        assert_eq!(sequence(&facade), 1);
    }
    #[test]
    fn schema_gate_incomplete_or_stop_cancels_unpresented_data_without_a_replay() {
        for state in [SchemaState::Incomplete, SchemaState::Terminal] {
            let (mut facade, ingress) = fixture();
            facade.sources.get_mut("one").unwrap().outgoing.clear();
            ingress.schema_level(identity(&facade), state);
            facade.sources.get_mut("one").unwrap().flush().unwrap();
            assert_eq!(sequence(&facade), 0);
            assert!(ingress.events.take(|_| true).unwrap().events.is_empty());
            ingress.schema_level(identity(&facade), SchemaState::Ready);
            facade.sources.get_mut("one").unwrap().flush().unwrap();
            assert_eq!(sequence(&facade), 0, "a failed wait replayed old data");
        }
        let (mut facade, ingress) = fixture();
        ingress.enqueue(Event::Result(Box::new(Frame::Result {
            v: 1,
            module: "one".into(),
            generation: identity(&facade).generation,
            id: "acquired".into(),
            status: super::super::Issue::Accepted,
        })));
        ingress.stop_observations();
        assert!(facade.stop.is_cancelled());
        let retained = ingress.events.take(|_| true).unwrap();
        assert!(matches!(retained.events.as_slice(), [Event::Result(_)]));
        facade.sources.clear();
        assert!(ingress.events.take(|_| true).unwrap().events.is_empty());
        let event = Event::Availability("one:device".into(), true, 1);
        let paid = ingress
            .fixed
            .sibling(super::super::cost::event(&event))
            .unwrap();
        assert!(!ingress.events.push(event, paid));
    }
    #[test]
    fn schema_gate_keeps_control_results_and_other_sources_progressing() {
        let (mut facade, ingress) = fixture();
        facade.sources.get_mut("one").unwrap().outgoing.clear();
        ingress.availability(&"one:device".into(), false);
        ingress.enqueue(Event::Result(Box::new(Frame::Result {
            v: 1,
            module: "one".into(),
            generation: facade.sources["one"].generation.clone(),
            id: moli_modules::wire::nonce().unwrap(),
            status: moli_modules::wire::Issue::Accepted,
        })));
        facade.sources.get_mut("one").unwrap().flush().unwrap();
        assert!(
            facade.sources["one"]
                .outgoing
                .iter()
                .any(|f| matches!(f, Frame::Availability { online: false, .. }))
        );
        assert!(
            facade.sources["one"]
                .outgoing
                .iter()
                .any(|f| matches!(f, Frame::Result { .. }))
        );
        assert_eq!(sequence(&facade), 1, "Seen must exclude the retained state");
        facade.sources.get_mut("one").unwrap().outgoing.clear();
        let other = facade.sources.remove("one").unwrap();
        let hub = Hub::new(HubOptions::default()).unwrap();
        let spec = Spec {
            module: Module {
                id: "two".into(),
                kind: "synthetic".into(),
                source_ref: "other".into(),
                enabled: true,
            },
            cadence: Cadence::default(),
            devices: BTreeMap::new(),
        };
        let mut second = Facade::prepare(&hub, &[spec], CancellationToken::new()).unwrap();
        second
            .sources
            .get_mut("two")
            .unwrap()
            .outgoing
            .push_back(Frame::Seen {
                v: 1,
                module: "two".into(),
                generation: "busy".into(),
                sequence: 0,
                points: vec![],
            })
            .unwrap();
        std::mem::swap(&mut facade.sources, &mut second.sources);
        facade.sources.insert("one".into(), other);
        let mut deferred = actor::Repairs::from([(
            "one".into(),
            "repair".into(),
            true,
            moli_core::now_ms() + 2000,
        )]);
        actor::service_deferred(&mut facade, &mut deferred).unwrap();
        assert!(deferred.is_empty());
        assert!(
            facade.sources["one"]
                .outgoing
                .iter()
                .any(|f| matches!(f,Frame::Synced{id,..} if id=="repair"))
        );
        assert!(!facade.sources["two"].outgoing.is_empty());
    }

    #[test]
    fn native_permit_is_revoked_before_a_changed_inventory_reaches_the_hub() {
        use std::{
            sync::atomic::AtomicU8,
            time::{Duration, Instant},
        };
        let (_facade, ingress) = fixture();
        ingress.set_running(true);
        let (reply, _original_answer) = tokio::sync::oneshot::channel();
        let original = crate::CommandRequest {
            point: "one:device/on".into(),
            device: Arc::new(Synthetic::new("one").device("device")),
            key: "on".into(),
            value: Value::Bool(true),
            deadline: Instant::now() + Duration::from_secs(1),
            metadata: crate::CommandMetadata {
                origin: moli_core::Origin::Mcp,
                actor: None,
                request_id: None,
                correlation: None,
            },
            permit: None,
            reply: crate::driver::CommandResponse::plain(reply),
            claim: Arc::new(AtomicU8::new(crate::driver::Claim::TAKEN)),
        };
        let _result = ingress.stage("order", &original).unwrap();
        let staged = ingress.staged.lock().unwrap().remove("order").unwrap();
        let permit = staged.command.send_permit(staged.command.deadline);
        let mut changed = Synthetic::new("one").device("device");
        changed.members.push("neutral:other_member".into());
        ingress.upsert(changed);
        assert!(
            !permit.begin_send(),
            "a stale native inventory kept a live effect permit"
        );
    }
}
