//! NOT_RUN. Real Hub + the unwired owner and native wrapper, no Alexa API.
use super::*;
use moli_core::{InstanceId, Origin, PointId, Value};
use moli_runtime::{
    BoxFuture, CommandError, CommandPermit, Driver, DriverCtx, Hub, HubOptions, spawn_driver,
};
use std::sync::{Mutex, atomic::AtomicUsize};
use std::task::Waker;
use std::time::Duration;
use tokio::io::AsyncWriteExt as _;
use tokio::sync::{Notify, Semaphore};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};
const WAIT: Duration = Duration::from_secs(2);

struct Wire {
    hold: AtomicBool,
    partial: bool,
    entered: Semaphore,
    seen: AtomicBool,
    full: Semaphore,
    answer: Semaphore,
    admitted: Semaphore,
    stopped: Semaphore,
    stop: Notify,
    waker: Mutex<Option<Waker>>,
    bytes: AtomicUsize,
    results: Mutex<Vec<Outcome>>,
    started: Mutex<Vec<Value>>,
    reply: Rpc,
}
impl Wire {
    fn new(hold: bool, partial: bool, answer: usize, reply: Rpc) -> Arc<Self> {
        Arc::new(Self {
            hold: AtomicBool::new(hold),
            partial,
            entered: Semaphore::new(0),
            seen: AtomicBool::new(false),
            full: Semaphore::new(0),
            answer: Semaphore::new(answer),
            admitted: Semaphore::new(0),
            stopped: Semaphore::new(0),
            stop: Notify::new(),
            waker: Mutex::new(None),
            bytes: AtomicUsize::new(0),
            results: Mutex::new(Vec::new()),
            started: Mutex::new(Vec::new()),
            reply,
        })
    }
    fn open(&self) {
        self.hold.store(false, Ordering::Release);
        if let Some(waker) = self.waker.lock().unwrap().take() {
            waker.wake();
        }
    }
    async fn observed(semaphore: &Semaphore) -> bool {
        if let Ok(Ok(permit)) = timeout(WAIT, semaphore.acquire()).await {
            permit.forget();
            true
        } else {
            false
        }
    }
}
struct Probe(Arc<Wire>);
impl AsyncWrite for Probe {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let wire = &self.0;
        if wire.hold.load(Ordering::Acquire) {
            if wire.partial && wire.bytes.load(Ordering::Acquire) == 0 {
                wire.bytes.fetch_add(1, Ordering::AcqRel);
                return Poll::Ready(Ok(1));
            }
            *wire.waker.lock().unwrap() = Some(cx.waker().clone());
            if !wire.seen.swap(true, Ordering::AcqRel) {
                wire.entered.add_permits(1);
            }
            return Poll::Pending;
        }
        wire.bytes.fetch_add(bytes.len(), Ordering::AcqRel);
        Poll::Ready(Ok(bytes.len()))
    }
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}
async fn exchange(wire: Arc<Wire>, control: Arc<Control>, order: Value) -> Rpc {
    if !control.begin_business() {
        return Rpc::Lost;
    }
    wire.started.lock().unwrap().push(order);
    let mut socket = Native {
        inner: Probe(Arc::clone(&wire)),
        control: Arc::clone(&control),
        final_flush: false,
    };
    if socket.write_all(b"fixture-order").await.is_err() {
        return Rpc::Lost;
    }
    socket.final_flush = true; // Simulated complete frame only, NOT an HTTP codec proof.
    if socket.flush().await.is_err() || !control.is_full() {
        return Rpc::Lost;
    }
    wire.full.add_permits(1);
    if let Ok(permit) = wire.answer.acquire().await {
        permit.forget();
    } else {
        return Rpc::Lost;
    }
    match wire.reply {
        Rpc::Accepted => Rpc::Accepted,
        Rpc::Refused => Rpc::Refused,
        Rpc::Expired => Rpc::Expired,
        Rpc::Lost => Rpc::Lost,
    }
}
fn respond(wire: &Wire, done: Completion) {
    let success = done.outcome == Outcome::Accepted;
    let label = format!("{:?}", done.outcome);
    wire.results.lock().unwrap().push(done.outcome);
    // Test-only labels, never a new product translation or Alexa response parser.
    done.request
        .reply(if success { Ok(()) } else { Err(label) });
}
struct Synthetic(Arc<Wire>);
impl Driver for Synthetic {
    fn kind(&self) -> &'static str {
        "alexa"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let echo = crate::echo::Echo {
                serial: "fixture-speaker".into(),
                device_type: "fixture-type".into(),
                name: "Fixture".into(),
                family: "ECHO".into(),
                group: false,
                members: Vec::new(),
                online: true,
            };
            ctx.upsert_device(crate::echo::device(
                ctx,
                &ctx.device_id(&echo.serial),
                &echo,
            ));
            ctx.ready();
            let mut queue = Queue::new();
            let mut tick = tokio::time::interval(Duration::from_millis(20));
            loop {
                for done in queue.tick() {
                    respond(&self.0, done);
                }
                let wire = Arc::clone(&self.0);
                queue.dispatch(move |order, control| exchange(wire, control, order));
                tokio::select! {
                    command = ctx.next_command() => {
                        let Some(command) = command else { break; };
                        let order = command.value.clone();
                        if let Some(done) = queue.admit(command, order) { respond(&self.0, done); }
                        self.0.admitted.add_permits(1);
                    }
                    result = queue.tasks.join_next(), if !queue.tasks.is_empty() => {
                        if let Some(result) = result && let Some(done) = queue.finish(result) {
                            let expired = done.outcome==Outcome::Expired;
                            respond(&self.0, done);
                            if expired { for pending in queue.close() { respond(&self.0, pending); } }
                        }
                    }
                    () = self.0.stop.notified() => break,
                    _ = tick.tick() => {}
                }
            }
            for done in queue.close() {
                respond(&self.0, done);
            }
            while let Some(result) = queue.tasks.join_next().await {
                if let Some(done) = queue.finish(result) {
                    respond(&self.0, done);
                }
            }
            self.0.stopped.add_permits(1);
            ctx.cancelled().await; // Supervisor is cancelled only after normal collection.
            Ok(())
        })
    }
}
type Call = JoinHandle<Result<(), CommandError>>;
struct Fixture {
    hub: Hub,
    wire: Arc<Wire>,
    driver: JoinHandle<()>,
    cancel: Box<dyn FnOnce() + Send>,
}
impl Fixture {
    async fn new(wire: Arc<Wire>) -> Self {
        let hub = Hub::new(HubOptions::default()).unwrap();
        let token = <_>::default();
        let driver = spawn_driver(
            &hub,
            InstanceId::from("fixture"),
            Arc::new(Synthetic(Arc::clone(&wire))),
            Clone::clone(&token),
        );
        let _ = timeout(WAIT, async {
            while hub.snapshot().devices.is_empty() {
                sleep(Duration::from_millis(2)).await;
            }
        })
        .await;
        Self {
            hub,
            wire,
            driver,
            cancel: Box::new(move || token.cancel()),
        }
    }
    async fn call(&self, allowed: Arc<AtomicBool>) -> (Call, bool) {
        self.call_value(25, allowed).await
    }
    async fn call_value(&self, value: i64, allowed: Arc<AtomicBool>) -> (Call, bool) {
        let hub = self.hub.clone();
        let call = tokio::spawn(async move {
            hub.command_with_permit(
                &PointId::from("fixture:fixture-speaker/volume"),
                Value::Int(value),
                Origin::Ui,
                None,
                None,
                CommandPermit::new(move |_| allowed.load(Ordering::Acquire)),
            )
            .await
        });
        let admitted = Wire::observed(&self.wire.admitted).await;
        (call, admitted)
    }
    async fn clean(mut self) -> bool {
        self.wire.stop.notify_one();
        let stopped = Wire::observed(&self.wire.stopped).await;
        (self.cancel)();
        let joined = match timeout(WAIT, &mut self.driver).await {
            Ok(r) => r.is_ok(),
            Err(_) => {
                self.driver.abort();
                let _ = self.driver.await;
                false
            }
        };
        stopped && joined
    }
}
fn live() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(true))
}
fn uncertain(
    result: &Result<
        Result<Result<(), CommandError>, tokio::task::JoinError>,
        tokio::time::error::Elapsed,
    >,
) -> bool {
    matches!(result,Ok(Ok(Err(error))) if error.to_string().contains("Uncertain"))
}

#[tokio::test]
async fn alexa_model_revoke_pending_retires_before_uncertain() {
    let wire = Wire::new(true, false, 1, Rpc::Accepted);
    let f = Fixture::new(Arc::clone(&wire)).await;
    let allowed = live();
    let (mut call, admitted) = f.call(Arc::clone(&allowed)).await;
    let entered = Wire::observed(&wire.entered).await;
    allowed.store(false, Ordering::Release);
    let result = timeout(WAIT, &mut call).await;
    if result.is_err() {
        call.abort();
        let _ = call.await;
    }
    let before = wire.bytes.load(Ordering::Acquire);
    wire.open();
    let clean = f.clean().await;
    assert!(admitted && entered && clean && uncertain(&result));
    assert_eq!(before, wire.bytes.load(Ordering::Acquire));
    assert_eq!(before, 0);
}
#[tokio::test]
async fn alexa_model_partial_stop_never_becomes_zero() {
    let wire = Wire::new(true, true, 1, Rpc::Accepted);
    let f = Fixture::new(Arc::clone(&wire)).await;
    let (mut call, admitted) = f.call(live()).await;
    let entered = Wire::observed(&wire.entered).await;
    wire.stop.notify_one();
    let result = timeout(WAIT, &mut call).await;
    if result.is_err() {
        call.abort();
        let _ = call.await;
    }
    let clean = f.clean().await;
    assert!(admitted && entered && clean && uncertain(&result));
    assert_eq!(wire.bytes.load(Ordering::Acquire), 1);
}
#[tokio::test]
async fn alexa_model_full_response_survives_caller_departure() {
    let wire = Wire::new(false, false, 0, Rpc::Accepted);
    let f = Fixture::new(Arc::clone(&wire)).await;
    let (call, admitted) = f.call(live()).await;
    let full = Wire::observed(&wire.full).await;
    call.abort();
    let caller = call.await;
    wire.answer.add_permits(1);
    let acquired = timeout(WAIT, async {
        loop {
            if wire.results.lock().unwrap().contains(&Outcome::Accepted) {
                break;
            }
            sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .is_ok();
    let clean = f.clean().await;
    assert!(admitted && full && acquired && clean && caller.is_err_and(|e| e.is_cancelled()));
}
#[tokio::test]
async fn alexa_model_expiry_pending_is_bounded_and_terminal() {
    let wire = Wire::new(true, false, 1, Rpc::Accepted);
    let f = Fixture::new(Arc::clone(&wire)).await;
    let (mut call, admitted) = f.call(live()).await;
    let entered = Wire::observed(&wire.entered).await;
    let result = timeout(Duration::from_secs(6), &mut call).await;
    if result.is_err() {
        call.abort();
        let _ = call.await;
    }
    let clean = f.clean().await;
    assert!(admitted && entered && clean && uncertain(&result));
    assert_eq!(wire.bytes.load(Ordering::Acquire), 0);
}
#[tokio::test]
async fn alexa_model_active_result_counts_in_capacity() {
    let wire = Wire::new(true, false, 1, Rpc::Accepted);
    let f = Fixture::new(Arc::clone(&wire)).await;
    let mut calls = Vec::new();
    let mut admissions = true;
    for _ in 0..=CAPACITY {
        let (call, admitted) = f.call(live()).await;
        calls.push(call);
        admissions &= admitted;
    }
    let busy = wire
        .results
        .lock()
        .unwrap()
        .iter()
        .filter(|r| **r == Outcome::Busy)
        .count();
    for call in calls {
        call.abort();
        let _ = call.await;
    }
    let clean = f.clean().await;
    assert!(admissions && clean);
    assert_eq!(busy, 1);
}
#[tokio::test]
async fn alexa_model_expired_rpc_retires_queue_without_retry() {
    let wire = Wire::new(false, false, 1, Rpc::Expired);
    let f = Fixture::new(Arc::clone(&wire)).await;
    let (mut a, admitted) = f.call(live()).await;
    let result = timeout(WAIT, &mut a).await;
    if result.is_err() {
        a.abort();
        let _ = a.await;
    }
    let bytes = wire.bytes.load(Ordering::Acquire);
    let (mut b, second) = f.call(live()).await;
    let refused = timeout(WAIT, &mut b).await;
    if refused.is_err() {
        b.abort();
        let _ = b.await;
    }
    let clean = f.clean().await;
    assert!(
        admitted
            && second
            && clean
            && matches!(result, Ok(Ok(Err(_))))
            && matches!(refused, Ok(Ok(Err(_))))
    );
    assert_eq!(bytes, wire.bytes.load(Ordering::Acquire));
}

#[tokio::test]
async fn alexa_model_fifo_skips_abandoned_waiter_before_native_start() {
    let wire = Wire::new(true, false, 4, Rpc::Accepted);
    let f = Fixture::new(Arc::clone(&wire)).await;
    let (mut a, first) = f.call_value(25, live()).await;
    let entered = Wire::observed(&wire.entered).await;
    let (b, second) = f.call_value(75, live()).await;
    b.abort();
    let cancelled = b.await;
    let (mut c, third) = f.call_value(50, live()).await;
    wire.open();
    let ar = timeout(WAIT, &mut a).await;
    let cr = timeout(WAIT, &mut c).await;
    if ar.is_err() {
        a.abort();
        let _ = a.await;
    }
    if cr.is_err() {
        c.abort();
        let _ = c.await;
    }
    let started: Vec<_> = wire
        .started
        .lock()
        .unwrap()
        .iter()
        .map(Value::as_f64)
        .collect();
    let zero = wire.results.lock().unwrap().contains(&Outcome::Zero);
    let clean = f.clean().await;
    assert!(
        first
            && second
            && third
            && entered
            && clean
            && zero
            && cancelled.is_err_and(|e| e.is_cancelled())
    );
    assert!(matches!(ar, Ok(Ok(Ok(())))) && matches!(cr, Ok(Ok(Ok(())))));
    assert_eq!(started, vec![Some(25.0), Some(50.0)]);
}
#[tokio::test]
async fn alexa_model_refused_response_remains_a_refusal() {
    let wire = Wire::new(false, false, 1, Rpc::Refused);
    let f = Fixture::new(Arc::clone(&wire)).await;
    let (mut call, admitted) = f.call(live()).await;
    let result = timeout(WAIT, &mut call).await;
    if result.is_err() {
        call.abort();
        let _ = call.await;
    }
    let refused = wire.results.lock().unwrap().contains(&Outcome::Refused);
    let clean = f.clean().await;
    assert!(admitted && refused && clean && matches!(result, Ok(Ok(Err(_)))));
}
