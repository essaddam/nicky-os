//! Private command ownership and transport boundaries for the Tuya actor.
use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicUsize, Ordering},
};
use std::task::{Context, Poll};
use std::time::Instant;

use moli_runtime::{
    CommandRequest, MediaPublisher, SendPermit,
    orders::{MIN_LEFT, REPLY_MARGIN},
};
use serde_json::{Map, Value};
use tokio::io::AsyncWrite;
use tokio::sync::{OwnedMutexGuard, OwnedSemaphorePermit, Semaphore, watch};
use tokio::task::{JoinError, JoinHandle};

pub const CAPACITY: usize = 8;

pub fn unsent() -> String {
    moli_i18n::tr!("pilotes.ordres.non_envoye")
}
pub fn unknown() -> String {
    moli_i18n::tr!("pilotes.tuya.sans_accuse")
}

/// The credit follows transfer, queue, active I/O and the retained terminal.
pub struct Order {
    pub request: CommandRequest,
    pub dps: Map<String, Value>,
    pub permit: SendPermit,
    pub until: Instant,
    pub generation: u64,
    pub incarnation: u64,
    pub progress: Arc<AtomicUsize>,
    _credit: OwnedSemaphorePermit,
    #[cfg(test)]
    observer: Option<crate::order_tests::Bridge>,
}
impl std::fmt::Debug for Order {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Order")
            .field("point", &self.request.point)
            .field("until", &self.until)
            .field("generation", &self.generation)
            .finish_non_exhaustive()
    }
}
impl Order {
    pub fn new(
        request: CommandRequest,
        dps: Map<String, Value>,
        credit: OwnedSemaphorePermit,
        generation: u64,
        incarnation: u64,
    ) -> Self {
        let until = request
            .deadline
            .checked_sub(REPLY_MARGIN)
            .unwrap_or(request.deadline);
        let permit = request.send_permit(until);
        Self {
            request,
            dps,
            permit,
            until,
            generation,
            incarnation,
            progress: Arc::new(AtomicUsize::new(0)),
            _credit: credit,
            #[cfg(test)]
            observer: None,
        }
    }
    #[cfg(test)]
    pub fn observed(mut self, observer: crate::order_tests::Bridge) -> Self {
        self.observer = Some(observer);
        self
    }
    pub fn ready(&self) -> bool {
        self.permit.wanted() && Instant::now() + MIN_LEFT < self.until
    }
    pub fn bytes(&self) -> usize {
        self.progress.load(Ordering::Acquire)
    }
    pub fn finish(self, result: Result<(), String>, publisher: &MediaPublisher) {
        if self.bytes() > 0
            && self.request.abandoned()
            && let Err(error) = &result
        {
            publisher.tell("tuya", error.clone());
        }
        // No generic due()/sent() can steal the caller or free the credit early.
        self.request.reply(result);
        #[cfg(test)]
        drop(self.observer);
    }
    pub fn refuse(self, publisher: &MediaPublisher) {
        self.finish(Err(unsent()), publisher);
    }
}

pub fn prune(queue: &mut VecDeque<Order>, publisher: &MediaPublisher) {
    let waiting = std::mem::take(queue);
    for order in waiting {
        if order.ready() {
            queue.push_back(order);
        } else {
            order.refuse(publisher);
        }
    }
}
pub fn refuse_all(queue: &mut VecDeque<Order>, publisher: &MediaPublisher) {
    for order in queue.drain(..) {
        order.refuse(publisher);
    }
}
pub fn credits() -> Arc<Semaphore> {
    Arc::new(Semaphore::new(CAPACITY))
}

#[derive(Default, Debug)]
pub struct Endpoints {
    gates: Mutex<HashMap<SocketAddr, Weak<Endpoint>>>,
}
#[derive(Debug)]
struct Endpoint {
    lock: Arc<tokio::sync::Mutex<()>>,
    cancel_probe: watch::Sender<u64>,
}
#[derive(Debug)]
pub struct Lease {
    _guard: OwnedMutexGuard<()>,
    _endpoint: Arc<Endpoint>,
}
impl Endpoints {
    fn endpoint(&self, address: SocketAddr) -> Arc<Endpoint> {
        let mut gates = self
            .gates
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        gates.retain(|_, weak| weak.strong_count() > 0);
        if let Some(endpoint) = gates.get(&address).and_then(Weak::upgrade) {
            return endpoint;
        }
        let (cancel_probe, _) = watch::channel(0);
        let endpoint = Arc::new(Endpoint {
            lock: Arc::new(tokio::sync::Mutex::new(())),
            cancel_probe,
        });
        gates.insert(address, Arc::downgrade(&endpoint));
        endpoint
    }
    /// A Link fences an already running probe, then owns the entire socket life.
    pub async fn link(&self, address: SocketAddr) -> Lease {
        let endpoint = self.endpoint(address);
        endpoint
            .cancel_probe
            .send_modify(|generation| *generation = generation.wrapping_add(1));
        let guard = Arc::clone(&endpoint.lock).lock_owned().await;
        Lease {
            _guard: guard,
            _endpoint: endpoint,
        }
    }
    pub async fn probe(&self, address: SocketAddr) -> Option<(Lease, watch::Receiver<u64>)> {
        let endpoint = self.endpoint(address);
        let mut cancel = endpoint.cancel_probe.subscribe();
        let guard = tokio::select! {
            result = Arc::clone(&endpoint.lock).lock_owned() => result,
            _ = cancel.changed() => return None,
        };
        Some((
            Lease {
                _guard: guard,
                _endpoint: endpoint,
            },
            cancel,
        ))
    }
    #[cfg(test)]
    pub fn retained(&self) -> usize {
        let mut gates = self
            .gates
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        gates.retain(|_, weak| weak.strong_count() > 0);
        gates.len()
    }
}

/// Owned I/O: normal paths await it; forced Drop aborts but makes no join claim.
pub struct Task<T: Send + 'static> {
    handle: Option<JoinHandle<T>>,
    #[cfg(test)]
    cancelling: bool,
    #[cfg(test)]
    observer: Option<Arc<crate::order_tests::Wire>>,
}
impl<T: Send + 'static> Task<T> {
    pub fn spawn(future: impl std::future::Future<Output = T> + Send + 'static) -> Self {
        Self {
            handle: Some(tokio::spawn(future)),
            #[cfg(test)]
            cancelling: false,
            #[cfg(test)]
            observer: None,
        }
    }
    #[cfg(test)]
    pub fn observed(mut self, observer: Option<Arc<crate::order_tests::Wire>>) -> Self {
        self.observer = observer;
        self
    }
    pub async fn join(&mut self) -> Result<T, JoinError> {
        let answer = self.handle.as_mut().expect("I/O task still owned").await;
        #[cfg(test)]
        if let Some(observer) = &self.observer {
            observer.io_collected(&answer, self.cancelling);
        }
        self.handle.take();
        answer
    }
    pub async fn cancel(&mut self) -> Result<T, JoinError> {
        #[cfg(test)]
        {
            self.cancelling = true;
        }
        self.handle.as_ref().expect("I/O task still owned").abort();
        self.join().await
    }
}
impl<T: Send + 'static> Drop for Task<T> {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.abort();
            #[cfg(test)]
            if let Some(observer) = &self.observer {
                observer.own_io(handle);
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Gate {
    pub permit: SendPermit,
    pub address: watch::Receiver<crate::device::Address>,
    pub generation: u64,
    pub incarnation: Arc<std::sync::atomic::AtomicU64>,
    pub expected_incarnation: u64,
    pub stopping: watch::Receiver<bool>,
}

/// The permit is checked on every poll while Zero, including after Pending.
pub struct Guarded<W> {
    pub inner: W,
    pub gate: Option<Gate>,
    pub progress: Arc<AtomicUsize>,
    pub until: Instant,
}
impl<W: AsyncWrite + Unpin> AsyncWrite for Guarded<W> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let zero = self.progress.load(Ordering::Acquire) == 0;
        let now = Instant::now();
        let valid = now < self.until
            && self.gate.as_ref().is_none_or(|gate| {
                gate.address.borrow().generation == gate.generation
                    && gate.incarnation.load(Ordering::Acquire) == gate.expected_incarnation
                    && (!zero
                        || (!*gate.stopping.borrow()
                            && now + MIN_LEFT < self.until
                            && gate.permit.begin_send()
                            && Instant::now() + MIN_LEFT < self.until))
            });
        if !valid || Instant::now() >= self.until {
            return Poll::Ready(Err(io::ErrorKind::Interrupted.into()));
        }
        match Pin::new(&mut self.inner).poll_write(cx, bytes) {
            Poll::Ready(Ok(written)) => {
                self.progress.fetch_add(written, Ordering::AcqRel);
                Poll::Ready(Ok(written))
            }
            other => other,
        }
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
