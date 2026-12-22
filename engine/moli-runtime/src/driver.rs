//! The contract between the core and a driver.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use moli_core::{Device, DeviceId, DriverStatus, InstanceId, Origin, PointId, RequestId, Value};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::Hub;

pub(crate) mod detail;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Trusted transport context, assigned by the hub rather than the caller's body.
#[derive(Clone, Debug)]
pub struct CommandMetadata {
    pub origin: Origin,
    pub actor: Option<String>,
    pub request_id: Option<RequestId>,
    pub correlation: Option<String>,
}

/// A driver connects one external system to the hub.
///
/// `run` is expected to run forever. Returning — with `Ok` or `Err` — or
/// panicking makes the supervisor restart it with backoff, reusing the same
/// [`DriverCtx`] so queued commands survive restarts.
pub trait Driver: Send + Sync + 'static {
    fn kind(&self) -> &'static str;
    /// The catalogue package it runs (`plugins/<id>/`): a native
    /// driver's own kind; the generic profile driver says which profile.
    fn integration(&self) -> Arc<str> {
        Arc::from(self.kind())
    }
    /// Opt into retaining the same run future on final cancellation. The budget
    /// diagnoses incomplete cleanup; it never authorizes dropping owned work.
    /// Other drivers retain their existing immediate-cancellation behaviour.
    fn shutdown_grace(&self) -> Option<Duration> {
        None
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>>;
}

#[derive(Debug, Default)]
struct ShutdownProgress {
    deadline: Option<Instant>,
    incomplete: bool,
    work: Option<(usize, usize)>,
    collected: bool,
}

/// Read-only access to the real final cancellation and its shared stop budget.
/// Cloning this handle confers no right to cancel another driver or the server.
#[derive(Clone, Debug)]
pub struct DriverShutdown {
    cancel: CancellationToken,
    grace: Option<Duration>,
    progress: Arc<Mutex<ShutdownProgress>>,
}
impl DriverShutdown {
    #[must_use]
    pub fn requested(&self) -> bool {
        let requested = self.cancel.is_cancelled();
        if requested && let Some(grace) = self.grace {
            let mut progress = self.progress.lock().unwrap_or_else(PoisonError::into_inner);
            progress
                .deadline
                .get_or_insert_with(|| Instant::now() + grace);
        }
        requested
    }

    /// Fixed once at the first contractual observation of final cancellation.
    /// Readers never refresh or extend an already established deadline.
    #[must_use]
    pub fn deadline(&self) -> Option<Instant> {
        if !self.requested() {
            return None;
        }
        self.progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .deadline
    }
    #[must_use]
    pub fn incomplete(&self) -> bool {
        self.progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .incomplete
    }
    /// Owned jobs and the separately retained account/persistence credit.
    /// None means that the cooperative owner has not reported yet, not zero.
    #[must_use]
    pub fn owned_work(&self) -> Option<(usize, usize)> {
        self.progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .work
    }
    #[must_use]
    pub fn collected(&self) -> bool {
        self.progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .collected
    }
    pub(crate) fn mark_incomplete(&self, instance: &InstanceId, run_pending: bool) {
        let deadline = self.deadline();
        let mut progress = self.progress.lock().unwrap_or_else(PoisonError::into_inner);
        if progress.incomplete {
            return;
        }
        progress.incomplete = true;
        let work = progress.work;
        drop(progress);
        let owned = work.map(|(owned, _)| owned);
        let auth_credit = work.map(|(_, credit)| credit);
        tracing::warn!(%instance, ?deadline, owned_work=?owned, ?auth_credit, run_pending,
            phase="StopIncomplete", "driver shutdown remains owned");
    }
}

type CommandReply = Arc<CommandResponse>;
type ResponseSender = Option<oneshot::Sender<Result<(), crate::CommandError>>>;
#[derive(Debug)]
pub(crate) struct CommandResponse {
    sender: Mutex<ResponseSender>,
    issue: Option<Arc<NativeIssue>>,
    until: Option<Instant>,
}
impl CommandResponse {
    pub(crate) fn plain(sender: oneshot::Sender<Result<(), crate::CommandError>>) -> Arc<Self> {
        Arc::new(Self {
            sender: Mutex::new(Some(sender)),
            issue: None,
            until: None,
        })
    }
    pub(crate) fn tracked(
        sender: oneshot::Sender<Result<(), crate::CommandError>>,
        issue: Arc<NativeIssue>,
        until: Instant,
    ) -> Arc<Self> {
        Arc::new(Self {
            sender: Mutex::new(Some(sender)),
            issue: Some(issue),
            until: Some(until),
        })
    }
    fn lock(&self) -> std::sync::LockResult<std::sync::MutexGuard<'_, ResponseSender>> {
        self.sender.lock()
    }
}

#[derive(Debug, Default)]
pub(crate) struct NativeIssue {
    value: Mutex<Option<moli_modules::wire::Issue>>,
    emitted: Arc<AtomicBool>,
    /// Error-text bound of a facade command (§ 7.3); `None` keeps it whole.
    detail: Option<detail::Detail>,
    /// R10 of the facade's admission model: what preparing the command
    /// holds, released with the issue's last holder (staging, the request's
    /// reply, the facade's work task), never before.
    _charge: Option<crate::mqtt::legacy::budget::Charge>,
}
impl NativeIssue {
    pub(crate) fn bounded(detail: detail::Detail) -> Self {
        Self {
            detail: Some(detail),
            ..Self::default()
        }
    }
    pub(crate) fn with_charge(self, charge: crate::mqtt::legacy::budget::Charge) -> Self {
        Self {
            _charge: Some(charge),
            ..self
        }
    }
    pub(crate) fn collected(&self) -> bool {
        Arc::strong_count(&self.emitted) == 1
    }
    pub(crate) fn get(&self) -> Option<moli_modules::wire::Issue> {
        self.value.lock().ok().and_then(|v| *v)
    }
    fn record(&self, issue: moli_modules::wire::Issue) -> moli_modules::wire::Issue {
        use moli_modules::wire::Issue;
        let emitted = self.emitted.load(Ordering::Acquire);
        let issue = match (emitted, issue) {
            (
                false,
                Issue::Confirmed | Issue::Executed | Issue::Accepted | Issue::Sent | Issue::Failed,
            ) => Issue::NotSent,
            (true, Issue::NotSent | Issue::Simulation | Issue::Refused | Issue::Held) => {
                Issue::Uncertain
            }
            _ => issue,
        };
        if let Ok(mut value) = self.value.lock() {
            *value = Some(issue);
        }
        issue
    }
}

/// A live authorization checked again until the transport sends an order.
#[derive(Clone)]
pub struct CommandPermit(Arc<dyn Fn(&PointId) -> bool + Send + Sync>);

impl std::fmt::Debug for CommandPermit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommandPermit").finish_non_exhaustive()
    }
}

impl CommandPermit {
    pub fn new(check: impl Fn(&PointId) -> bool + Send + Sync + 'static) -> Self {
        Self(Arc::new(check))
    }
    pub(crate) fn allows(&self, point: &PointId) -> bool {
        (self.0)(point)
    }
}

/// A validated write addressed to a driver. The driver must answer through
/// [`CommandRequest::reply`] once the order has been handed to the device
/// (state confirmation arrives later as a regular state update).
pub struct CommandRequest {
    pub point: PointId,
    pub device: Arc<Device>,
    pub key: Arc<str>,
    /// Canonical value, already validated against the point spec.
    pub value: Value,
    /// When the hub stopped waiting: an order past it must never run (a
    /// lamp switched on hours after « failed » is worse than a refusal).
    pub deadline: Instant,
    pub metadata: CommandMetadata,
    pub(crate) permit: Option<CommandPermit>,
    pub(crate) reply: CommandReply,
    /// Who has the order: still queued, taken by the driver, or given up by
    /// its caller. Decided once, atomically (see [`Claim`]).
    pub(crate) claim: Arc<AtomicU8>,
}

impl std::fmt::Debug for CommandRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut view = f.debug_struct("CommandRequest");
        view.field("point", &self.point)
            .field("key", &self.key)
            .field("deadline", &self.deadline);
        if moli_core::privacy::private_command_point(self.point.as_str()) {
            view.field("value", &Value::Null).finish_non_exhaustive()
        } else {
            view.field("device", &self.device)
                .field("value", &self.value)
                .field("metadata", &self.metadata)
                .field("permit", &self.permit)
                .field("reply", &self.reply)
                .field("claim", &self.claim)
                .finish()
        }
    }
}

/// The states of [`CommandRequest::claim`]. An order is either taken by its
/// driver or given up while queued, never both: a caller that leaves while
/// its order waits cancels it. One that leaves after the driver took it
/// marks it `LEFT`: a driver that has not sent it yet sees it abandoned
/// (checked right before sending), and the outcome is still journaled.
pub(crate) struct Claim;

impl Claim {
    pub(crate) const QUEUED: u8 = 0;
    pub(crate) const TAKEN: u8 = 1;
    pub(crate) const GIVEN_UP: u8 = 2;
    pub(crate) const LEFT: u8 = 3;

    /// Moves a queued order to `to`; false if it was already decided.
    pub(crate) fn settle(claim: &AtomicU8, to: u8) -> bool {
        claim
            .compare_exchange(Self::QUEUED, to, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    /// The caller of a taken order left.
    pub(crate) fn leave(claim: &AtomicU8) {
        let _ =
            claim.compare_exchange(Self::TAKEN, Self::LEFT, Ordering::AcqRel, Ordering::Acquire);
    }
}

/// A command's live authorization, retained by its network task until emission.
#[derive(Clone, Debug)]
pub struct SendPermit {
    point: PointId,
    permit: Option<CommandPermit>,
    reply: CommandReply,
    claim: Arc<AtomicU8>,
    deadline: Instant,
    emitted: Arc<AtomicBool>,
}

impl SendPermit {
    #[must_use]
    pub fn wanted(&self) -> bool {
        command_wanted(
            &self.reply,
            &self.claim,
            self.deadline,
            &self.point,
            self.permit.as_ref(),
        )
    }

    /// Continue only the same request; retain its policy and cumulative effect.
    /// Expiration/abandonment are not identity failures and remain classifiable.
    pub(crate) fn continued(&self, command: &CommandRequest, deadline: Instant) -> Option<Self> {
        if self.point != command.point
            || !Arc::ptr_eq(&self.reply, &command.reply)
            || !Arc::ptr_eq(&self.claim, &command.claim)
        {
            return None;
        }
        Some(Self {
            deadline: self.deadline.min(command.deadline).min(deadline),
            ..self.clone()
        })
    }

    /// Conservative emission boundary: no await may separate this from
    /// handing the request to the transport. After it, retain the outcome.
    #[must_use]
    pub fn begin_send(&self) -> bool {
        if !self.wanted() {
            return false;
        }
        self.emitted.store(true, Ordering::Release);
        true
    }

    #[must_use]
    pub fn emitted(&self) -> bool {
        self.emitted.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn deadline(&self) -> Instant {
        self.deadline
    }
}

// Both the driver's request and its detached transport enforce the same
// live policy, caller lifetime and deadline without an extra allocation.
fn command_wanted(
    reply: &CommandReply,
    claim: &AtomicU8,
    deadline: Instant,
    point: &PointId,
    permit: Option<&CommandPermit>,
) -> bool {
    let deadline = reply.until.map_or(deadline, |until| deadline.min(until));
    Instant::now() < deadline
        && claim.load(Ordering::Acquire) != Claim::LEFT
        && permit.is_none_or(|permit| permit.allows(point))
        && reply
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .is_some_and(|reply| !reply.is_closed())
        // Policy evaluation or response-lock contention may cross the deadline.
        && Instant::now() < deadline
}

impl CommandRequest {
    pub(crate) fn reply_delivery(self, reason: String, emitted: bool) {
        if let Some(slot) = &self.reply.issue {
            slot.record(if emitted {
                moli_modules::wire::Issue::Uncertain
            } else {
                moli_modules::wire::Issue::NotSent
            });
        }
        self.reply(Err(reason));
    }
    /// Explicit generic outcome, preserved by the MQTT facade. Historical
    /// callers keep their Result API without claiming state confirmation.
    pub fn reply_issue(self, issue: moli_modules::wire::Issue) {
        let issue = self
            .reply
            .issue
            .as_ref()
            .map_or(issue, |slot| slot.record(issue));
        let result = match issue {
            moli_modules::wire::Issue::Confirmed
            | moli_modules::wire::Issue::Executed
            | moli_modules::wire::Issue::Accepted
            | moli_modules::wire::Issue::Sent => Ok(()),
            moli_modules::wire::Issue::Refused => Err(crate::CommandError::AccessDenied),
            moli_modules::wire::Issue::Simulation => Err(crate::CommandError::Driver(
                moli_i18n::tr!("modules.simulation_error"),
            )),
            moli_modules::wire::Issue::NotSent => Err(crate::CommandError::Driver(moli_i18n::tr!(
                "modules.not_sent_error"
            ))),
            moli_modules::wire::Issue::Failed => Err(crate::CommandError::Driver(moli_i18n::tr!(
                "modules.failed_error"
            ))),
            moli_modules::wire::Issue::Held => Err(crate::CommandError::Driver(moli_i18n::tr!(
                "modules.held_error"
            ))),
            moli_modules::wire::Issue::Uncertain => Err(crate::CommandError::Driver(
                moli_i18n::tr!("modules.uncertain_error"),
            )),
        };
        self.reply_result(result);
    }
    /// Nobody waits for the answer any more: the hub timed out, or the
    /// caller gave up. A driver checks it right before each step that sends
    /// the order (connecting, writing): an order its caller renounced before
    /// it left must not leave.
    #[must_use]
    pub fn abandoned(&self) -> bool {
        !command_wanted(
            &self.reply,
            &self.claim,
            self.deadline,
            &self.point,
            self.permit.as_ref(),
        )
    }

    /// Authorization bounded by an earlier deadline chosen by the driver.
    #[must_use]
    pub fn send_permit(&self, deadline: Instant) -> SendPermit {
        SendPermit {
            point: self.point.clone(),
            permit: self.permit.clone(),
            reply: Arc::clone(&self.reply),
            claim: Arc::clone(&self.claim),
            deadline: deadline
                .min(self.deadline)
                .min(self.reply.until.unwrap_or(self.deadline)),
            emitted: self.reply.issue.as_ref().map_or_else(
                || Arc::new(AtomicBool::new(false)),
                |slot| slot.emitted.clone(),
            ),
        }
    }

    /// Delegates live authorization to this composite's declared members.
    /// The policy still evaluates the parent's point: a roomless physical
    /// bulb is controlled through its fixture, not by a new guest grant.
    /// This lease can outlive the parent's reply for a bounded follow-up.
    #[must_use]
    pub fn member_permit(&self) -> Option<CommandPermit> {
        let permit = self.permit.clone()?;
        let parent = self.point.clone();
        let members = self.device.members.clone();
        Some(CommandPermit::new(move |child| {
            child
                .split()
                .is_some_and(|(device, _)| members.contains(&device))
                && permit.allows(&parent)
        }))
    }

    /// Reports the outcome. Dropping the request without replying is
    /// reported to the caller as a driver failure.
    pub fn reply(self, result: Result<(), String>) {
        self.reply_result(result.map_err(crate::CommandError::Driver));
    }

    /// Returns a structured business-command error without losing its HTTP class.
    ///
    /// A facade command keeps a bounded error text (§ 7.3 of the admission
    /// model): redact and cut first, send, release the lock, then log the
    /// full text, so the verdict never waits for the log.
    pub fn reply_result(self, mut result: Result<(), crate::CommandError>) {
        let bound = self
            .reply
            .issue
            .as_deref()
            .and_then(|issue| issue.detail.as_ref());
        let full = match (&mut result, bound) {
            (Err(error), Some(bound)) => detail::bound(error, bound, &self.point, &self.value),
            _ => None,
        };
        let sender = self
            .reply
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        let Some(sender) = sender else { return };
        // Counted only with a sender present: exactly the texts the Hub
        // receives cut.
        if let (Some(_), Some(bound)) = (&full, bound) {
            bound.count_cut();
        }
        let _ = sender.send(result);
        if let (Some(full), Some(bound)) = (full, bound) {
            detail::journal(&full, bound);
        }
    }
}

/// Lever 3 of the facade's admission model (§ 9.6): a facade source's single
/// command slot instead of `mpsc(64)`. A new command replaces an occupant
/// nobody wants any more (`abandoned`, exactly `command_wanted`), which is
/// answered "expired" as `next_command` would have; a wanted occupant keeps
/// its place and the newcomer is refused, as with a full channel. The
/// replacements are counted here, for `next_command` to log them (M7).
#[derive(Debug, Default)]
pub(crate) struct NativeSlot {
    cell: Mutex<Option<CommandRequest>>,
    ready: tokio::sync::Notify,
    replaced: AtomicU64,
    closed: AtomicBool,
}
impl NativeSlot {
    /// Gives the command back when an occupant is still wanted, or when
    /// the driver closed its commands.
    pub(crate) fn try_send(&self, command: CommandRequest) -> Result<(), Box<CommandRequest>> {
        if self.closed.load(Ordering::Acquire) {
            return Err(Box::new(command));
        }
        let stale = {
            let mut cell = self.cell.lock().unwrap_or_else(PoisonError::into_inner);
            if cell.as_ref().is_some_and(|occupant| !occupant.abandoned()) {
                return Err(Box::new(command));
            }
            cell.replace(command)
        };
        if let Some(stale) = stale {
            self.replaced.fetch_add(1, Ordering::Relaxed);
            stale.reply_delivery("expired".into(), false);
        }
        self.ready.notify_one();
        Ok(())
    }
    fn take(&self) -> Option<CommandRequest> {
        self.cell
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

/// The commands a driver receives: its own channel, or a facade slot.
#[derive(Debug)]
pub(crate) enum Commands {
    Channel(mpsc::Receiver<CommandRequest>),
    Slot(Arc<NativeSlot>),
}
impl From<mpsc::Receiver<CommandRequest>> for Commands {
    fn from(receiver: mpsc::Receiver<CommandRequest>) -> Self {
        Self::Channel(receiver)
    }
}
impl Commands {
    /// `None` once closed and empty (a slot: once its facade is gone).
    pub(crate) async fn recv(&mut self) -> Option<CommandRequest> {
        match self {
            Self::Channel(receiver) => receiver.recv().await,
            Self::Slot(slot) => loop {
                if let Some(command) = slot.take() {
                    return Some(command);
                }
                if slot.closed.load(Ordering::Acquire) || Arc::strong_count(slot) == 1 {
                    return None;
                }
                slot.ready.notified().await;
            },
        }
    }
    pub(crate) fn try_recv(&mut self) -> Result<CommandRequest, mpsc::error::TryRecvError> {
        match self {
            Self::Channel(receiver) => receiver.try_recv(),
            Self::Slot(slot) => slot.take().ok_or(mpsc::error::TryRecvError::Empty),
        }
    }
    pub(crate) fn close(&mut self) {
        match self {
            Self::Channel(receiver) => receiver.close(),
            Self::Slot(slot) => slot.closed.store(true, Ordering::Release),
        }
    }
    /// Occupants replaced since the last call (always 0 for a channel).
    fn replaced(&self) -> u64 {
        match self {
            Self::Channel(_) => 0,
            Self::Slot(slot) => slot.replaced.swap(0, Ordering::Relaxed),
        }
    }
}

/// A driver's view of the hub, scoped to its own instance: a driver can only
/// publish and modify the devices it owns.
#[derive(Debug)]
pub struct DriverCtx {
    hub: Hub,
    instance: InstanceId,
    commands: Commands,
    cancel: CancellationToken,
    shutdown: DriverShutdown,
}

impl DriverCtx {
    pub(crate) fn new(
        hub: Hub,
        instance: InstanceId,
        commands: impl Into<Commands>,
        cancel: CancellationToken,
    ) -> Self {
        Self {
            hub,
            instance,
            commands: commands.into(),
            shutdown: DriverShutdown {
                cancel: cancel.clone(),
                grace: None,
                progress: Arc::new(Mutex::new(ShutdownProgress::default())),
            },
            cancel,
        }
    }

    pub(crate) fn configure_shutdown(&mut self, grace: Option<Duration>) {
        self.shutdown.grace = grace;
    }
    pub(crate) fn reset_shutdown_progress(&self) {
        let mut progress = self
            .shutdown
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !self.shutdown.cancel.is_cancelled() {
            *progress = ShutdownProgress::default();
        }
    }
    #[must_use]
    pub fn shutdown_signal(&self) -> DriverShutdown {
        self.shutdown.clone()
    }

    /// Close only this instance's receiver on FINAL cancellation. An ordinary
    /// run failure must keep it open for the supervisor's existing restart.
    pub fn close_commands_on_shutdown(&mut self) -> bool {
        if !self.shutdown.requested() {
            return false;
        }
        let _ = self.shutdown.deadline();
        self.commands.close();
        self.drain("driver stopped");
        self.hub.mark_instance_offline(&self.instance);
        true
    }
    /// Report counts without surrendering tasks, credits, results or handles.
    pub fn record_shutdown_work(&self, owned: usize, auth_credit: usize) {
        let mut progress = self
            .shutdown
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let changed = progress.work != Some((owned, auth_credit));
        progress.work = Some((owned, auth_credit));
        let incomplete = progress.incomplete;
        drop(progress);
        if changed && incomplete {
            tracing::info!(instance=%self.instance, deadline=?self.shutdown.deadline(), owned_work=owned,
                auth_credit, phase="StopIncomplete", "driver shutdown progress");
        }
        if owned > 0
            && !incomplete
            && self
                .shutdown
                .deadline()
                .is_some_and(|by| Instant::now() >= by)
        {
            self.shutdown.mark_incomplete(&self.instance, true);
        }
    }
    /// Call only after all owned children have actually been joined.
    pub fn shutdown_collected(&self) {
        let mut progress = self
            .shutdown
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        progress.work = Some((0, 0));
        progress.collected = true;
    }

    #[must_use]
    pub fn instance(&self) -> &InstanceId {
        &self.instance
    }

    /// Replaces this calendar's ephemeral access windows. Invalid input closes them.
    pub fn replace_reservations(
        &self,
        windows: Vec<(String, moli_core::AccessWindow)>,
        expires: u64,
    ) -> bool {
        self.hub
            .replace_reservations(&self.instance, windows, expires)
    }

    /// Builds a device id owned by this instance.
    #[must_use]
    pub fn device_id(&self, native: &str) -> DeviceId {
        DeviceId::new(&self.instance, native)
    }

    /// Signals that the driver is connected and operational.
    pub fn ready(&self) {
        self.hub
            .set_driver_status(&self.instance, DriverStatus::Running);
    }

    /// Signals that the driver is blocked on a human action (shown on every
    /// surface, so an agent can relay it). `ready()` clears it.
    pub fn wait_for(&self, reason: impl Into<String>) {
        self.hub.set_driver_status(
            &self.instance,
            DriverStatus::Waiting {
                reason: reason.into(),
            },
        );
    }

    /// Whether credentials obtained at runtime can be persisted.
    #[must_use]
    pub fn can_store_secrets(&self) -> bool {
        self.hub.has_secret_store()
    }

    /// A secret previously stored by this instance.
    #[must_use]
    pub fn secret(&self, name: &str) -> Option<String> {
        self.hub.secret(&self.instance, name)
    }

    /// Persists a secret for this instance (encrypted at rest).
    pub async fn store_secret(&self, name: &str, value: &str) -> std::io::Result<()> {
        self.hub.store_secret(&self.instance, name, value).await
    }

    /// A capability for owned background work, scoped to this driver instance.
    #[must_use]
    pub fn scoped_secrets(&self) -> ScopedSecrets {
        ScopedSecrets {
            hub: self.hub.clone(),
            instance: self.instance.clone(),
        }
    }

    /// Deletes a secret of this instance (revoked key…).
    pub async fn forget_secret(&self, name: &str) -> std::io::Result<bool> {
        self.hub.forget_secret(&self.instance, name).await
    }

    /// Why secrets cannot be stored, if they cannot (human-readable).
    #[must_use]
    pub fn secrets_problem(&self) -> Option<&str> {
        self.hub.secrets_problem()
    }

    /// Records an occurrence (button press…): broadcast even when the value
    /// equals the previous one, because each one is a new event.
    pub fn pulse_state(&self, device: &DeviceId, key: &str, value: Value) {
        if self.owns(device) {
            #[cfg(any(test, feature = "facade-contract-test"))]
            let _call = crate::mqtt::probe::native_call(&self.hub, device, key, &value, true);
            self.hub.pulse_state(device, key, value);
        }
    }

    async fn wait_for_catalogue(&self, device: &DeviceId) -> bool {
        if self.hub.driver_facade(&self.instance).is_none() {
            return true;
        }
        let limit = Instant::now() + Duration::from_secs(3);
        while self.hub.describe(device).is_none() {
            if self.cancel.is_cancelled() || Instant::now() >= limit {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        true
    }

    /// Loads a timer from its authoritative business state.
    pub async fn initialize_timer(
        &self,
        device: &DeviceId,
        seconds: u32,
    ) -> Result<(), crate::TimerError> {
        if !self.owns(device) || !self.wait_for_catalogue(device).await {
            return Err(crate::TimerError::Definition);
        }
        self.hub.initialize_timer(device, seconds).await
    }

    pub async fn timer_command(&self, command: CommandRequest) {
        if self.owns(&command.device.id) {
            self.hub.timer_command(command, self.cancel.clone()).await;
        } else {
            command.reply_result(Err(crate::TimerError::Definition.into()));
        }
    }

    pub async fn initialize_temporal(
        &self,
        device: &DeviceId,
        spec: moli_core::TemporalSpec,
        initial: Value,
    ) -> Result<(), crate::TemporalError> {
        if !self.owns(device) || !self.wait_for_catalogue(device).await {
            return Err(crate::TemporalError::Definition);
        }
        self.hub.initialize_temporal(device, spec, initial).await
    }
    pub async fn temporal_command(&self, command: CommandRequest) {
        if !self.owns(&command.device.id) {
            command.reply_result(Err(crate::TemporalError::Definition.into()));
            return;
        }
        self.hub
            .temporal_command(command, self.cancel.clone())
            .await;
    }

    /// Loads the validated definition and initializes a calculated projection.
    pub async fn initialize_computed(
        &self,
        device: &DeviceId,
        spec: moli_core::AggregateSpec,
    ) -> Result<(), crate::DependencyError> {
        if !self.owns(device) || !self.wait_for_catalogue(device).await {
            return Err(crate::DependencyError::Definition);
        }
        self.hub.initialize_computed(device, spec).await
    }

    pub async fn initialize_duration(
        &self,
        device: &DeviceId,
        spec: moli_core::DurationSpec,
    ) -> Result<(), crate::DependencyError> {
        if !self.owns(device) || !self.wait_for_catalogue(device).await {
            return Err(crate::DependencyError::Definition);
        }
        self.hub.initialize_duration(device, spec).await
    }

    /// Loads a schedule's draft/current heads from their authoritative file.
    pub async fn initialize_schedule(
        &self,
        device: &DeviceId,
        plan: moli_core::WeeklySchedule,
    ) -> Result<(), crate::DependencyError> {
        if !self.owns(device) || !self.wait_for_catalogue(device).await {
            return Err(crate::DependencyError::Definition);
        }
        self.hub.initialize_schedule(device, plan).await
    }

    /// Loads and publishes a counter from its authoritative business state.
    pub async fn initialize_counter(
        &self,
        device: &DeviceId,
        spec: moli_core::CounterSpec,
    ) -> Result<(), crate::CounterError> {
        if !self.owns(device) || !self.wait_for_catalogue(device).await {
            return Err(crate::CounterError::Definition);
        }
        self.hub.initialize_counter(device, spec).await
    }

    /// Hands an explicit counter operation to the shared, cancellation-safe owner.
    pub async fn counter_command(&self, command: CommandRequest) {
        if !self.owns(&command.device.id) {
            command.reply_result(Err(crate::CounterError::Definition.into()));
            return;
        }
        self.hub.counter_command(command, self.cancel.clone()).await;
    }

    /// Publishes a virtual button command once, after its business-state commit.
    pub async fn press_button(&self, command: &CommandRequest) -> Result<(), crate::CommandError> {
        if !self.owns(&command.device.id) {
            return Err(crate::OccurrenceError::Source.into());
        }
        self.hub.press_button(command).await
    }

    /// Publishes or replaces a device. Devices of other instances are refused.
    pub fn upsert_device(&self, device: Device) {
        if self.owns(&device.id) && device.instance == self.instance {
            self.hub.upsert_device(device);
        } else {
            tracing::warn!(instance = %self.instance, device = %device.id, "refused foreign device");
        }
    }

    /// Something that publishes media for devices to fetch, usable from a
    /// task the driver spawns (the context itself stays in its loop).
    #[must_use]
    pub fn media_publisher(&self) -> MediaPublisher {
        MediaPublisher(self.hub.clone())
    }

    /// The home's assistant, for a voice satellite (once the binary set it).
    #[must_use]
    pub fn voice_brain(&self) -> Option<std::sync::Arc<dyn crate::voice::VoiceBrain>> {
        self.hub.voice_brain()
    }

    /// Declares that `device` (one of ours) can produce images on demand.
    pub fn provide_snapshots(
        &self,
        device: &DeviceId,
        source: Arc<dyn crate::media::SnapshotSource>,
    ) {
        if self.owns(device) {
            self.hub.provide_snapshots(device, source);
        }
    }

    /// Declares that `device` (one of ours) prints documents.
    pub fn provide_printing(&self, device: &DeviceId, sink: Arc<dyn crate::media::PrintSink>) {
        if self.owns(device) {
            self.hub.provide_printing(device, sink);
        }
    }

    pub fn remove_device(&self, id: &DeviceId) {
        if self.owns(id) {
            self.hub.remove_device(id);
        }
    }

    /// Ids of the devices currently published by this instance.
    #[must_use]
    pub fn devices(&self) -> Vec<DeviceId> {
        if let Some(source) = self.hub.driver_facade(&self.instance) {
            return source.devices();
        }
        self.hub.device_ids_of(&self.instance)
    }

    /// Ids of the devices this instance published, now or before a restart
    /// (who to look for before the device answered once in this run).
    #[must_use]
    pub fn known_devices(&self) -> Vec<DeviceId> {
        if let Some(source) = self.hub.driver_facade(&self.instance) {
            return self
                .hub
                .known_device_ids_of(&self.instance)
                .into_iter()
                .chain(source.devices())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
        }
        self.hub.known_device_ids_of(&self.instance)
    }

    /// Keys declared or cached for one of this instance's devices.
    #[must_use]
    pub fn known_point_keys(&self, device: &DeviceId) -> Vec<Arc<str>> {
        if self.owns(device) {
            if let Some(source) = self.hub.driver_facade(&self.instance) {
                return source
                    .native_keys(device)
                    .into_iter()
                    .chain(self.hub.saved_point_keys(device))
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .collect();
            }
            self.hub.known_point_keys(device)
        } else {
            Vec::new()
        }
    }

    /// Where this instance last reached its device.
    #[must_use]
    pub fn known_address(&self) -> Option<crate::KnownAddress> {
        self.hub.known_address(&self.instance)
    }

    /// Remembers where the device answered (written only when it changed).
    pub async fn remember_address(&self, address: crate::KnownAddress) {
        if let Err(e) = self.hub.remember_address(&self.instance, address).await {
            tracing::warn!(instance = %self.instance, error = %e, "address not saved");
        }
    }

    /// The device answers at another address now: journaled for the people
    /// of the house, remembered for the next start.
    pub async fn moved(&self, device: Option<DeviceId>, from: &str, address: crate::KnownAddress) {
        let device = device.filter(|d| self.owns(d));
        self.hub
            .record_address(&self.instance, device, from, &address.host);
        self.remember_address(address).await;
    }

    /// The current value of one of this instance's points (restored from
    /// the state cache after a restart), if any.
    #[must_use]
    pub fn current(&self, device: &DeviceId, key: &str) -> Option<Value> {
        if !self.owns(device) {
            return None;
        }
        if let Some(source) = self.hub.driver_facade(&self.instance) {
            let point = source.point(device, key)?;
            let (_, encoded) = point.split()?;
            return self
                .hub
                .cached_driver_sample(device, key, encoded)
                .map(|sample| sample.value);
        }
        self.hub
            .state(&PointId::new(device, key))
            .map(|sample| sample.value)
    }

    /// Hands a keypad input directly to the sole internal consumer, never the bus.
    pub fn submit_keypad_input(&self, input: crate::KeypadInput) -> bool {
        if !self.owns(&input.device) {
            self.hub.reject_keypad_input();
            return false;
        }
        self.hub.submit_keypad_input(input)
    }
    pub fn reject_keypad_input(&self) {
        self.hub.reject_keypad_input();
    }

    /// Records a value for a point of one of this instance's devices.
    pub fn set_state(&self, device: &DeviceId, key: &str, value: Value) {
        if self.owns(device) {
            #[cfg(any(test, feature = "facade-contract-test"))]
            let _call = crate::mqtt::probe::native_call(&self.hub, device, key, &value, false);
            self.hub.set_state(device, key, value);
        }
    }

    pub fn set_availability(&self, device: &DeviceId, online: bool) {
        if self.owns(device) {
            self.hub.set_availability(device, online);
        }
    }

    /// Next command for this driver. Cancel-safe; `None` once shut down.
    /// Orders nobody waits for any more (past their deadline) are refused
    /// here and never reach the driver.
    pub async fn next_command(&mut self) -> Option<CommandRequest> {
        loop {
            let command = tokio::select! {
                () = self.cancel.cancelled() => None,
                cmd = self.commands.recv() => cmd,
            }?;
            let replaced = self.commands.replaced();
            if replaced > 0 {
                tracing::warn!(instance = %self.instance, replaced, "stale order dropped");
            }
            let claimed = if command.reply.issue.is_some() {
                // The MQTT endpoint already took this original claim; this
                // scoped native queue is still consumed exactly once.
                command.claim.load(Ordering::Acquire) == Claim::TAKEN
            } else {
                Claim::settle(&command.claim, Claim::TAKEN)
            };
            if !command.abandoned() && claimed {
                return Some(command);
            }
            tracing::warn!(instance = %self.instance, point = %command.point, "stale order dropped");
            command.reply_delivery("expired".into(), false);
        }
    }

    /// Refuses every queued order: the driver is restarting, and nothing
    /// queued now may run later by surprise.
    pub(crate) fn drain(&mut self, why: &str) {
        while let Ok(command) = self.commands.try_recv() {
            command.reply_delivery(why.to_owned(), false);
        }
    }

    /// Resolves when the system is shutting down.
    pub async fn cancelled(&self) {
        self.cancel.cancelled().await;
    }

    fn owns(&self, id: &DeviceId) -> bool {
        id.instance() == self.instance
    }
}

/// The same secret namespace as a `DriverCtx`, usable without blocking its loop.
#[derive(Clone)]
pub struct ScopedSecrets {
    hub: Hub,
    instance: InstanceId,
}

impl std::fmt::Debug for ScopedSecrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScopedSecrets")
            .field("instance", &self.instance)
            .finish_non_exhaustive()
    }
}

impl ScopedSecrets {
    #[must_use]
    pub fn available(&self) -> bool {
        self.hub.has_secret_store()
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<String> {
        self.hub.secret(&self.instance, name)
    }

    /// # Errors
    /// An unavailable or failing vault never becomes a successful write.
    pub async fn store(&self, name: &str, value: &str) -> std::io::Result<()> {
        self.hub.store_secret(&self.instance, name, value).await
    }

    /// Remove only this instance's secret, preserving the storage result.
    /// # Errors
    /// Forwards the same storage errors as DriverCtx::forget_secret.
    pub async fn forget(&self, name: &str) -> std::io::Result<bool> {
        self.hub.forget_secret(&self.instance, name).await
    }
}

#[cfg(test)]
mod scoped_secret_tests {
    use super::*;
    use crate::{HubOptions, MasterKey};

    #[tokio::test]
    async fn scoped_secret_writer_persists_only_its_own_namespace_after_context_drop() {
        let dir = std::env::temp_dir().join(format!("moli-scoped-secrets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("secrets.enc");
        let options = HubOptions {
            secrets: Some((path.clone(), MasterKey::new("42".repeat(32)))),
            ..HubOptions::default()
        };
        let hub = Hub::new(options.clone()).unwrap();
        hub.store_secret(&InstanceId::from("beta"), "identity", "test-beta")
            .await
            .unwrap();
        let (_, commands) = mpsc::channel(1);
        let ctx = DriverCtx::new(
            hub.clone(),
            InstanceId::from("alpha"),
            commands,
            CancellationToken::new(),
        );
        let writer = ctx.scoped_secrets();
        drop(ctx);
        assert!(writer.available());
        tokio::spawn(async move { writer.store("identity", "test-alpha").await })
            .await
            .unwrap()
            .unwrap();
        let reopened = Hub::new(options).unwrap();
        assert_eq!(
            reopened
                .secret(&InstanceId::from("alpha"), "identity")
                .as_deref(),
            Some("test-alpha")
        );
        assert_eq!(
            reopened
                .secret(&InstanceId::from("beta"), "identity")
                .as_deref(),
            Some("test-beta")
        );
        assert!(
            !std::fs::read(&path)
                .unwrap()
                .windows(b"test-alpha".len())
                .any(|bytes| bytes == b"test-alpha")
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Publishes short-lived media (see [`Hub::publish_media`]).
#[derive(Clone, Debug)]
pub struct MediaPublisher(Hub);

impl MediaPublisher {
    /// The name under which `/api/media/<name>` serves it for a few minutes.
    #[must_use]
    /// `None` only if the system could not draw a random name.
    pub fn publish(&self, extension: &str, image: crate::media::Image) -> Option<String> {
        self.0.publish_media(extension, image)
    }

    /// Tells the people at home that something the driver did in the
    /// background did not happen (the command itself already answered).
    pub fn tell(&self, from: &str, message: String) {
        self.0.notice(moli_core::Notice {
            title: None,
            message,
            from: Some(from.to_owned()),
            ts: moli_core::now_ms(),
        });
    }
}

#[cfg(test)]
mod reconciliation_tests {
    use super::*;
    use crate::HubOptions;
    use moli_core::{Access, Kind, PointSpec, Semantic};
    #[test]
    fn point_keys_cover_definition_cache_and_state_but_never_another_instance() {
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "moli-owned-keys-{}-{suffix}.json",
            std::process::id()
        ));
        std::fs::write(&path,br#"{"own:cached":{"cached":{"value":12,"ts":1}},"foreign:cached":{"foreign":{"value":20,"ts":1}}}"#).unwrap();
        let hub = Hub::new(HubOptions {
            state_path: Some(path.clone()),
            ..HubOptions::default()
        })
        .unwrap();
        let (_, commands) = mpsc::channel(1);
        let ctx = DriverCtx::new(
            hub.clone(),
            InstanceId::from("own"),
            commands,
            CancellationToken::new(),
        );
        let id = ctx.device_id("cached");
        assert_eq!(ctx.known_point_keys(&id), vec![Arc::<str>::from("cached")]);
        assert!(
            ctx.known_point_keys(&DeviceId::from("foreign:cached"))
                .is_empty()
        );
        ctx.upsert_device(Device {
            id: id.clone(),
            instance: ctx.instance().clone(),
            native_name: "synthetic".into(),
            manufacturer: None,
            model: None,
            description: None,
            native_room: None,
            members: vec![],
            points: vec![PointSpec {
                key: "declared".into(),
                label: "synthetic".into(),
                kind: Kind::Numeric {
                    min: None,
                    max: None,
                    step: None,
                },
                unit: None,
                access: Access {
                    read: true,
                    write: false,
                },
                semantic: Semantic::Other,
            }],
        });
        assert_eq!(
            ctx.known_point_keys(&id),
            vec![Arc::<str>::from("cached"), Arc::<str>::from("declared")]
        );
        ctx.set_state(&id, "declared", Value::Int(7));
        assert_eq!(ctx.known_point_keys(&id).len(), 2);
        assert!(
            ctx.known_point_keys(&DeviceId::from("foreign:cached"))
                .is_empty()
        );
        std::fs::remove_file(path).unwrap();
    }
}

#[cfg(test)]
mod member_permission_tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    #[test]
    fn delegated_policy_remains_parent_bound_member_scoped_and_live_after_reply() {
        let point = PointId::from("fixtures:light/on");
        let allowed = Arc::new(AtomicBool::new(true));
        let check = allowed.clone();
        let parent = point.clone();
        let permit =
            CommandPermit::new(move |target| target == &parent && check.load(Ordering::Acquire));
        let (reply, _answer) = oneshot::channel();
        let command = CommandRequest {
            point,
            device: Arc::new(Device {
                id: "fixtures:light".into(),
                instance: "fixtures".into(),
                native_name: "Synthetic composite".into(),
                manufacturer: None,
                model: None,
                description: None,
                native_room: None,
                members: vec!["physical:member".into()],
                points: Vec::new(),
            }),
            key: "on".into(),
            value: Value::Bool(true),
            deadline: Instant::now() + std::time::Duration::from_secs(5),
            metadata: CommandMetadata {
                origin: Origin::Ui,
                actor: None,
                request_id: None,
                correlation: None,
            },
            permit: Some(permit),
            reply: crate::driver::CommandResponse::plain(reply),
            claim: Arc::new(AtomicU8::new(Claim::TAKEN)),
        };
        let child = command.member_permit().unwrap();
        assert!(child.allows(&"physical:member/on".into()));
        assert!(!child.allows(&"physical:unrelated/on".into()));
        command.reply(Ok(()));
        assert!(child.allows(&"physical:member/on".into()));
        allowed.store(false, Ordering::Release);
        assert!(!child.allows(&"physical:member/on".into()));
    }
}

#[cfg(test)]
#[path = "driver/send_permission_tests.rs"]
mod send_permission_tests;
