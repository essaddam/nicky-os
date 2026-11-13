//! Private ownership of a speech request and its transport boundary.
use crate::door::Doors;
use moli_runtime::orders::{MIN_LEFT, REPLY_MARGIN};
use moli_runtime::{CommandRequest, MediaPublisher, SendPermit};
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};
use tokio::io::AsyncWrite;
use tokio::sync::{Notify, mpsc, watch};
use tokio::task::{Id, JoinSet};

// The existing Hub input budget, also covering work retained after its reply.
pub(crate) const CAPACITY: usize = 64;
pub(crate) const TICK: Duration = Duration::from_millis(20);
pub(crate) fn unsent() -> String {
    moli_i18n::tr!("pilotes.ordres.non_envoye")
}
pub(crate) fn uncertain() -> String {
    moli_i18n::tr!("pilotes.tuya.sans_accuse")
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Prepare,
    Business,
    Audio,
    Cleanup,
}
#[derive(Clone, Copy, Debug)]
pub(crate) enum Event {
    Handed(u64),
    AudioDone(u64),
}

pub(crate) struct Control {
    permit: SendPermit,
    until: Instant,
    bytes: AtomicUsize,
    audio: Mutex<Option<Instant>>,
    notified: AtomicBool,
    audio_complete: AtomicBool,
    cancelled: AtomicBool,
    wake: Notify,
    key: u64,
    channel: u64,
    door: String,
    events: mpsc::Sender<Event>,
}
impl Control {
    fn new(
        request: &CommandRequest,
        key: u64,
        channel: u64,
        door: String,
        events: mpsc::Sender<Event>,
    ) -> Arc<Self> {
        let until = request
            .deadline
            .checked_sub(REPLY_MARGIN)
            .unwrap_or(request.deadline);
        Arc::new(Self {
            permit: request.send_permit(until),
            until,
            bytes: AtomicUsize::new(0),
            audio: Mutex::new(None),
            notified: AtomicBool::new(false),
            audio_complete: AtomicBool::new(false),
            cancelled: AtomicBool::new(false),
            wake: Notify::new(),
            key,
            channel,
            door,
            events,
        })
    }
    pub(crate) fn first(&self) -> Option<Instant> {
        *self.audio.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn wanted(&self) -> bool {
        !self.cancelled.load(Ordering::Acquire)
            && self.permit.wanted()
            && Instant::now() + MIN_LEFT < self.until
    }
    fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.wake.notify_waiters();
    }
    fn record_handed(&self, at: Instant) {
        let mut slot = self.audio.lock().unwrap_or_else(PoisonError::into_inner);
        slot.get_or_insert(at);
    }
    pub(crate) async fn handed(&self) {
        self.record_handed(Instant::now());
        if !self.notified.swap(true, Ordering::AcqRel) {
            let _ = self.events.send(Event::Handed(self.key)).await;
        }
    }
    pub(crate) async fn audio_done(&self, complete: bool) {
        self.audio_complete.store(complete, Ordering::Release);
        let _ = self.events.send(Event::AudioDone(self.key)).await;
    }
}

#[derive(Clone)]
pub(crate) struct Lease {
    stopping: watch::Receiver<bool>,
    pub(crate) command: Option<Arc<Control>>,
}
impl Lease {
    pub(crate) fn new(stopping: watch::Receiver<bool>, command: Option<Arc<Control>>) -> Self {
        Self { stopping, command }
    }
    pub(crate) fn stopped(&self) -> bool {
        *self.stopping.borrow()
    }
    pub(crate) fn allowed(&self) -> bool {
        !self.stopped()
            && self
                .command
                .as_ref()
                .is_none_or(|c| c.first().is_some() || c.wanted())
    }
    pub(crate) async fn stopped_wait(&self) {
        let mut stop = self.stopping.clone();
        loop {
            if *stop.borrow()
                || self
                    .command
                    .as_ref()
                    .is_some_and(|c| c.first().is_none() && c.cancelled.load(Ordering::Acquire))
            {
                return;
            }
            let notified = async {
                if let Some(control) = &self.command {
                    control.wake.notified().await;
                } else {
                    std::future::pending::<()>().await;
                }
            };
            tokio::select! {changed=stop.changed()=>if changed.is_err(){return;},()=notified=>{},()=tokio::time::sleep(TICK)=>{}}
        }
    }
    pub(crate) async fn prepare<T>(&self, work: impl Future<Output = T>) -> anyhow::Result<T> {
        tokio::pin!(work);
        loop {
            anyhow::ensure!(self.allowed(), "speech preparation is no longer wanted");
            tokio::select! {value=&mut work=>return Ok(value),()=self.stopped_wait()=>anyhow::bail!("driver stopping"),()=tokio::time::sleep(TICK)=>{}}
        }
    }
}
#[derive(Clone)]
pub(crate) struct Flow {
    pub(crate) lease: Lease,
    pub(crate) until: Option<Instant>,
}
impl Flow {
    pub(crate) fn bound(&self) -> Option<Instant> {
        self.until
            .into_iter()
            .chain(
                self.lease
                    .command
                    .as_ref()
                    .filter(|c| c.first().is_none())
                    .map(|c| c.until),
            )
            .min()
    }
    pub(crate) fn allowed(&self) -> bool {
        self.bound().is_none_or(|at| Instant::now() < at) && self.lease.allowed()
    }
}

/// Borrowed by one write_all, never a detached writer. Zero is rechecked after Pending.
pub(crate) struct Writer<'a, W> {
    pub(crate) inner: &'a mut W,
    pub(crate) flow: Option<Flow>,
    pub(crate) step: Step,
    pub(crate) progress: Arc<AtomicUsize>,
    pub(crate) until: Instant,
    pub(crate) total: usize,
}
impl<W: AsyncWrite + Unpin> AsyncWrite for Writer<'_, W> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let zero = self.progress.load(Ordering::Acquire) == 0;
        let allowed = Instant::now() < self.until
            && self.flow.as_ref().is_none_or(|flow| {
                if self.step == Step::Cleanup {
                    return true;
                }
                if flow.lease.stopped() {
                    return false;
                }
                if !zero {
                    return true;
                }
                if !flow.allowed() {
                    return false;
                }
                if self.step == Step::Prepare {
                    return true;
                }
                flow.lease.command.as_ref().is_none_or(|c| {
                    c.first().is_some()
                        || (c.permit.begin_send() && Instant::now() + MIN_LEFT < c.until)
                })
            });
        if !allowed || Instant::now() >= self.until {
            return Poll::Ready(Err(io::ErrorKind::Interrupted.into()));
        }
        match Pin::new(&mut *self.inner).poll_write(cx, bytes) {
            Poll::Ready(Ok(n)) => {
                let written = self.progress.fetch_add(n, Ordering::AcqRel) + n;
                if matches!(self.step, Step::Business | Step::Audio)
                    && let Some(command) = self.flow.as_ref().and_then(|f| f.lease.command.as_ref())
                {
                    command.bytes.fetch_add(n, Ordering::AcqRel);
                    if self.step == Step::Audio && written == self.total {
                        command.record_handed(Instant::now());
                    }
                }
                Poll::Ready(Ok(n))
            }
            other => other,
        }
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut *self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut *self.inner).poll_shutdown(cx)
    }
}

pub(crate) struct Alignment<'a> {
    pub(crate) aligned: &'a mut bool,
    pub(crate) progress: Arc<AtomicUsize>,
    pub(crate) total: usize,
}
impl Drop for Alignment<'_> {
    fn drop(&mut self) {
        let n = self.progress.load(Ordering::Acquire);
        *self.aligned = n == 0 || n == self.total;
    }
}

pub(crate) struct Speech {
    pub(crate) brain: Arc<dyn moli_runtime::voice::VoiceBrain>,
    pub(crate) channel: u64,
    pub(crate) door: String,
    pub(crate) text: String,
}
struct Waiting {
    request: CommandRequest,
    speech: Speech,
    control: Arc<Control>,
}
enum Owner {
    Speech {
        request: Option<Box<CommandRequest>>,
        control: Arc<Control>,
    },
    Visit,
}
struct Running {
    key: u64,
    owner: Owner,
}
pub(crate) struct Tasks<T: Send + 'static> {
    inner: Option<JoinSet<T>>,
    label: &'static str,
    #[cfg(test)]
    wire: Arc<crate::order_tests::Wire>,
}
impl<T: Send + 'static> Tasks<T> {
    pub(crate) fn new(label: &'static str, doors: &Doors) -> Self {
        #[cfg(not(test))]
        let _ = doors;
        Self {
            inner: Some(JoinSet::new()),
            label,
            #[cfg(test)]
            wire: doors
                .station()
                .wire
                .clone()
                .expect("fixture before task ownership"),
        }
    }
}
impl<T: Send + 'static> std::ops::Deref for Tasks<T> {
    type Target = JoinSet<T>;
    fn deref(&self) -> &Self::Target {
        self.inner.as_ref().expect("task set owned")
    }
}
impl<T: Send + 'static> std::ops::DerefMut for Tasks<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.inner.as_mut().expect("task set owned")
    }
}
impl<T: Send + 'static> Drop for Tasks<T> {
    fn drop(&mut self) {
        if let Some(mut set) = self.inner.take() {
            set.abort_all();
            #[cfg(test)]
            self.wire.adopt_set(self.label, set);
            #[cfg(not(test))]
            {
                let _ = self.label;
                drop(set);
            }
        }
    }
}
type Output = (u64, Result<(), String>);
type Completion = Option<Result<(Id, Output), tokio::task::JoinError>>;
pub(crate) struct Work {
    waiting: VecDeque<Waiting>,
    pub(crate) jobs: Tasks<Output>,
    running: HashMap<Id, Running>,
    busy: Option<u64>,
    next: u64,
    sender: mpsc::Sender<Event>,
    pub(crate) receiver: mpsc::Receiver<Event>,
    doors: Arc<Doors>,
    publisher: MediaPublisher,
}
impl Work {
    pub(crate) fn new(doors: Arc<Doors>, publisher: MediaPublisher) -> Self {
        let (sender, receiver) = mpsc::channel(CAPACITY * 2);
        Self {
            waiting: VecDeque::new(),
            jobs: Tasks::new("media", &doors),
            running: HashMap::new(),
            busy: None,
            next: 0,
            sender,
            receiver,
            doors,
            publisher,
        }
    }
    fn used(&self) -> usize {
        self.waiting.len() + self.running.len()
    }
    pub(crate) fn empty(&self) -> bool {
        self.waiting.is_empty() && self.running.is_empty()
    }
    pub(crate) fn has_jobs(&self) -> bool {
        !self.jobs.is_empty()
    }
    pub(crate) fn push(&mut self, request: CommandRequest, speech: Speech) {
        self.tick();
        if self.used() >= CAPACITY {
            request.reply(Err(moli_i18n::tr!("pilotes.ordres.trop")));
            return;
        }
        self.next = self.next.wrapping_add(1);
        let control = Control::new(
            &request,
            self.next,
            speech.channel,
            speech.door.clone(),
            self.sender.clone(),
        );
        if !control.wanted() {
            request.reply(Err(unsent()));
            return;
        }
        self.waiting.push_back(Waiting {
            request,
            speech,
            control,
        });
    }
    pub(crate) fn invalidate(&mut self, channel: u64, door: &str) {
        for entry in &self.waiting {
            if entry.control.channel == channel && entry.control.door == door {
                entry.control.cancel();
            }
        }
        for running in self.running.values() {
            if let Owner::Speech { control, .. } = &running.owner
                && control.channel == channel
                && control.door == door
                && control.first().is_none()
            {
                control.cancel();
            }
        }
        self.tick();
    }
    pub(crate) fn tick(&mut self) {
        let waiting = std::mem::take(&mut self.waiting);
        for entry in waiting {
            if entry.control.wanted() {
                self.waiting.push_back(entry);
            } else {
                entry.request.reply(Err(unsent()));
            }
        }
        for running in self.running.values_mut() {
            if let Owner::Speech { request, control } = &mut running.owner {
                if let Some(at) = control.first() {
                    if let Some(request) = request.take() {
                        request.reply(if at <= control.until {
                            Ok(())
                        } else {
                            Err(uncertain())
                        });
                    }
                } else if !control.wanted() {
                    control.cancel();
                    if Instant::now() >= control.until
                        && control.bytes.load(Ordering::Acquire) > 0
                        && let Some(request) = request.take()
                    {
                        request.reply(Err(uncertain()));
                    }
                }
            }
        }
    }
    pub(crate) fn schedule(&mut self) {
        self.tick();
        if self.busy.is_some() {
            return;
        }
        let Some(Waiting {
            request,
            speech,
            control,
        }) = self.waiting.pop_front()
        else {
            return;
        };
        let key = control.key;
        let doors = Arc::clone(&self.doors);
        let active = Arc::clone(&control);
        #[cfg(test)]
        let wire = doors
            .station()
            .wire
            .clone()
            .expect("fixture before owned speech");
        let handle = self.jobs.spawn(async move {
            #[cfg(test)]
            let _job = wire.job();
            let result = doors
                .house_says_owned(
                    &speech.brain,
                    &speech.door,
                    speech.channel,
                    &speech.text,
                    Arc::clone(&active),
                )
                .await;
            (key, result.map_err(|e| format!("{e:#}")))
        });
        self.busy = Some(key);
        self.running.insert(
            handle.id(),
            Running {
                key,
                owner: Owner::Speech {
                    request: Some(Box::new(request)),
                    control,
                },
            },
        );
    }
    pub(crate) fn visit(
        &mut self,
        brain: Arc<dyn moli_runtime::voice::VoiceBrain>,
        door: String,
        channel: u64,
        rang: bool,
    ) {
        if self.used() >= CAPACITY {
            self.publisher
                .tell("reolink", moli_i18n::tr!("pilotes.ordres.trop"));
            return;
        }
        self.next = self.next.wrapping_add(1);
        let key = self.next;
        let doors = Arc::clone(&self.doors);
        #[cfg(test)]
        let wire = doors
            .station()
            .wire
            .clone()
            .expect("fixture before owned visit");
        let handle = self.jobs.spawn(async move {
            #[cfg(test)]
            let _job = wire.job();
            let result = if rang {
                doors.rang(&brain, &door, channel).await
            } else {
                doors.seen(&brain, &door, channel).await
            };
            (key, result.map_err(|e| format!("{e:#}")))
        });
        self.running.insert(
            handle.id(),
            Running {
                key,
                owner: Owner::Visit,
            },
        );
    }
    pub(crate) fn event(&mut self, event: Event) {
        match event {
            Event::Handed(key) => {
                if self.running.values().any(|r| r.key == key) {
                    self.tick();
                }
            }
            Event::AudioDone(key) => {
                if self.busy == Some(key) {
                    self.busy = None;
                }
            }
        }
    }
    pub(crate) fn completed(&mut self, joined: Completion) {
        let Some(joined) = joined else {
            return;
        };
        #[cfg(test)]
        self.doors
            .station()
            .wire
            .as_ref()
            .expect("fixture media join")
            .collected("media", joined.as_ref().err(), false);
        let (id, result) = match joined {
            Ok((id, (_, result))) => (id, result),
            Err(error) => (error.id(), Err(format!("owned work join: {error}"))),
        };
        if let Err(error) = &result {
            tracing::warn!(%error,"owned Reolink work failed");
        }
        let Some(running) = self.running.remove(&id) else {
            return;
        };
        if self.busy == Some(running.key) {
            self.busy = None;
        }
        if let Owner::Speech { request, control } = running.owner {
            if let Some(request) = request {
                let answer = if control.first().is_some_and(|at| at <= control.until) {
                    Ok(())
                } else {
                    Err(if control.bytes.load(Ordering::Acquire) == 0 {
                        unsent()
                    } else {
                        uncertain()
                    })
                };
                request.reply(answer);
            }
            if result.is_err()
                && control.bytes.load(Ordering::Acquire) > 0
                && !control.audio_complete.load(Ordering::Acquire)
            {
                self.publisher.tell("reolink", uncertain());
            }
        } else if let Err(error) = result {
            tracing::warn!(%error,"owned interphone work failed");
        }
    }
    pub(crate) fn stop(&mut self) {
        self.doors.stop();
        for entry in self.waiting.drain(..) {
            entry.request.reply(Err(unsent()));
        }
        for running in self.running.values() {
            if let Owner::Speech { control, .. } = &running.owner
                && control.first().is_none()
            {
                control.cancel();
            }
        }
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        self.doors.stop();
    }
}
