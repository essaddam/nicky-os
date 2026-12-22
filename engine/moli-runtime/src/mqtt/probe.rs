//! Passive evidence for contract tests; absent from production builds.

use anyhow::{Result, ensure};
use moli_core::{DeviceId, PointId, PointSpec, Value};
use moli_modules::{link::Publication, wire::Frame};
use std::{
    cell::RefCell,
    collections::BTreeSet,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, RwLock,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::Instant,
};
use tokio::sync::mpsc;

static LEASE: Mutex<()> = Mutex::new(());
static SINK: RwLock<Option<Sink>> = RwLock::new(None);
static ACTIVE: AtomicBool = AtomicBool::new(false);
thread_local! {
    static NATIVE_CALL: RefCell<Option<(String, u64)>> = const { RefCell::new(None) };
}

#[derive(Clone, Debug)]
pub enum Event {
    Produced {
        source: String,
        call: u64,
        module: String,
        device: DeviceId,
        key: String,
        value: Value,
        pulse: bool,
    },
    Presented(Box<Presentation>),
    Enqueued {
        source: String,
        contact: u64,
        accepted: bool,
    },
    Prepared(Box<Prepared>),
    Submitted {
        source: String,
        frame: Box<Frame>,
        decision: Publication,
    },
    Business(Box<Business>),
    Export {
        module: String,
        family: String,
        bytes: Vec<u8>,
        decision: Publication,
    },
    Health(Box<HealthSnapshot>),
}

#[derive(Clone, Debug)]
pub struct Presentation {
    pub source: String,
    pub call: Option<u64>,
    pub module: String,
    pub device: DeviceId,
    pub key: String,
    pub value: Value,
    pub schema: PointSpec,
    pub revision: u64,
    pub contact: u64,
    pub source_ms: u64,
    pub cached: bool,
    pub pulse: bool,
}

#[derive(Clone, Debug)]
pub struct Prepared {
    pub source: String,
    pub frame: Frame,
    pub contact: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct Business {
    pub source: String,
    pub point: PointId,
    pub value: Value,
    pub schema: PointSpec,
    pub stamp: Option<super::Stamp>,
    pub owned: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceContact {
    pub device: DeviceId,
    pub at: Option<Instant>,
    pub status_contact: u64,
}

#[derive(Clone, Debug)]
pub struct HealthSnapshot {
    pub source: String,
    pub module: String,
    pub request: String,
    pub phase: &'static str,
    pub contacts: Vec<(PointId, u64)>,
    pub devices: Vec<DeviceContact>,
}

#[derive(Debug, Default)]
struct Stats {
    losses: AtomicUsize,
    calls: AtomicU64,
    active_calls: AtomicUsize,
}
impl Stats {
    fn next_call(&self) -> Option<u64> {
        let mut current = self.calls.load(Ordering::Acquire);
        loop {
            let Some(next) = current.checked_add(1) else {
                self.losses.fetch_add(1, Ordering::AcqRel);
                return None;
            };
            match self.calls.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Some(next),
                Err(actual) => current = actual,
            }
        }
    }
}

#[derive(Debug)]
struct Sink {
    sources: BTreeSet<String>,
    generations: Mutex<BTreeSet<String>>,
    sender: mpsc::Sender<Event>,
    stats: Arc<Stats>,
}
impl Sink {
    fn send(&self, event: Event) {
        if self.sender.try_send(event).is_err() {
            self.stats.losses.fetch_add(1, Ordering::AcqRel);
        }
    }
}

/// One diagnostic lease per test process; it never changes production admission.
#[derive(Debug)]
pub struct Capture {
    stats: Arc<Stats>,
    frozen: bool,
    _lease: MutexGuard<'static, ()>,
}
impl Capture {
    pub fn start(sources: &[String], capacity: usize) -> Result<(Self, mpsc::Receiver<Event>)> {
        ensure!(
            (1..=moli_modules::wire::MAX_POINTS).contains(&capacity),
            "diagnostic capture capacity"
        );
        let sources: BTreeSet<_> = sources.iter().cloned().collect();
        ensure!(
            !sources.is_empty() && sources.len() <= 32,
            "diagnostic sources"
        );
        let lease = LEASE.lock().unwrap_or_else(PoisonError::into_inner);
        let (sender, receiver) = mpsc::channel(capacity);
        let stats = Arc::new(Stats::default());
        *SINK.write().unwrap_or_else(PoisonError::into_inner) = Some(Sink {
            sources,
            generations: Mutex::new(BTreeSet::new()),
            sender,
            stats: stats.clone(),
        });
        ACTIVE.store(true, Ordering::Release);
        Ok((
            Self {
                stats,
                frozen: false,
                _lease: lease,
            },
            receiver,
        ))
    }
    pub fn losses(&self) -> usize {
        self.stats.losses.load(Ordering::Acquire)
    }
    /// Freeze at a native-call boundary, before Stop, without pausing a producer.
    pub fn try_freeze(&mut self) -> bool {
        if self.frozen {
            return true;
        }
        let mut sink = SINK.write().unwrap_or_else(PoisonError::into_inner);
        if self.stats.active_calls.load(Ordering::Acquire) != 0 {
            return false;
        }
        ACTIVE.store(false, Ordering::Release);
        *sink = None;
        self.frozen = true;
        true
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        ACTIVE.store(false, Ordering::Release);
        *SINK.write().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

pub(crate) fn record(source: &str, event: impl FnOnce() -> Event) {
    if !ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let sink = SINK.read().unwrap_or_else(PoisonError::into_inner);
    if let Some(sink) = sink.as_ref().filter(|sink| sink.sources.contains(source)) {
        sink.send(event());
    }
}

pub(crate) fn active() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

pub(crate) struct NativeCall {
    stats: Arc<Stats>,
    previous: Option<(String, u64)>,
    // The saved call belongs to this thread's synchronous DriverCtx invocation.
    _thread: std::marker::PhantomData<std::rc::Rc<()>>,
}

pub(crate) struct Step(Arc<Stats>);
impl Drop for Step {
    fn drop(&mut self) {
        self.0.active_calls.fetch_sub(1, Ordering::AcqRel);
    }
}
pub(crate) fn step(source: &str) -> Option<Step> {
    if !active() {
        return None;
    }
    let sink = SINK.read().unwrap_or_else(PoisonError::into_inner);
    let sink = sink.as_ref().filter(|s| s.sources.contains(source))?;
    sink.stats.active_calls.fetch_add(1, Ordering::AcqRel);
    Some(Step(sink.stats.clone()))
}
pub(crate) fn hub_step(hub: &crate::Hub, device: &DeviceId) -> Option<Step> {
    if !active() {
        return None;
    }
    step(&hub.driver_facade(&device.instance())?.probe_source()?)
}
impl Drop for NativeCall {
    fn drop(&mut self) {
        NATIVE_CALL.with(|call| call.replace(self.previous.take()));
        self.stats.active_calls.fetch_sub(1, Ordering::AcqRel);
    }
}

pub(crate) fn native_call(
    hub: &crate::Hub,
    device: &DeviceId,
    key: &str,
    value: &Value,
    pulse: bool,
) -> Option<NativeCall> {
    if !ACTIVE.load(Ordering::Acquire)
        || moli_core::privacy::code_property(key)
        || moli_core::privacy::private_value(value)
    {
        return None;
    }
    let source = hub.driver_facade(&device.instance())?.probe_source()?;
    let sink = SINK.read().unwrap_or_else(PoisonError::into_inner);
    let sink = sink.as_ref().filter(|s| s.sources.contains(&source))?;
    let call = sink.stats.next_call()?;
    sink.stats.active_calls.fetch_add(1, Ordering::AcqRel);
    let previous = NATIVE_CALL.with(|slot| slot.replace(Some((source.clone(), call))));
    sink.send(Event::Produced {
        source,
        call,
        module: device.instance().to_string(),
        device: device.clone(),
        key: key.into(),
        value: value.clone(),
        pulse,
    });
    Some(NativeCall {
        stats: sink.stats.clone(),
        previous,
        _thread: std::marker::PhantomData,
    })
}

pub(crate) fn current_call(source: &str) -> Option<u64> {
    NATIVE_CALL.with(|slot| {
        slot.borrow()
            .as_ref()
            .filter(|(s, _)| s == source)
            .map(|(_, call)| *call)
    })
}

pub(crate) fn prepared(source: &str, frame: &Frame, contact: Option<u64>) {
    if !ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let sink = SINK.read().unwrap_or_else(PoisonError::into_inner);
    let Some(sink) = sink.as_ref().filter(|s| s.sources.contains(source)) else {
        return;
    };
    if let Frame::Describe { generation, .. }
    | Frame::Observe { generation, .. }
    | Frame::Occur { generation, .. } = frame
    {
        let mut generations = sink
            .generations
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if generations.len() >= 129 * 32 && !generations.contains(generation) {
            sink.stats.losses.fetch_add(1, Ordering::AcqRel);
            return;
        }
        generations.insert(generation.clone());
    }
    sink.send(Event::Prepared(Box::new(Prepared {
        source: source.into(),
        frame: frame.clone(),
        contact,
    })));
}

pub(crate) fn submitted(source: &str, frame: &Frame, decision: Publication) {
    record(source, || Event::Submitted {
        source: source.into(),
        frame: Box::new(frame.clone()),
        decision,
    });
}

pub(crate) fn exported(module: &str, family: &str, bytes: &[u8], decision: Publication) {
    if !ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let sink = SINK.read().unwrap_or_else(PoisonError::into_inner);
    let Some(sink) = sink.as_ref() else { return };
    let Ok(frame) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return;
    };
    let Some(generation) = frame["stamp"]["generation"]
        .as_str()
        .or_else(|| frame["generation"].as_str())
    else {
        return;
    };
    if !sink
        .generations
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains(generation)
    {
        return;
    }
    sink.send(Event::Export {
        module: module.into(),
        family: family.into(),
        bytes: bytes.to_vec(),
        decision,
    });
}

#[cfg(test)]
#[path = "probe_tests.rs"]
mod tests;
