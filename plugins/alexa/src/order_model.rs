//! Unwired #93 preparation: ownership and a native guard, not an HTTP backend.
//! The future adapter must drive its entire connection inside the owned task;
//! no detached Hyper child, no retry, no cookie/parsing implementation here.
use moli_runtime::orders::{MIN_LEFT, REPLY_MARGIN};
use moli_runtime::{CommandRequest, SendPermit};
use std::collections::VecDeque;
use std::io;
use std::pin::Pin;
use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, Ordering},
};
use std::task::{Context, Poll};
use std::time::Instant;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::task::JoinSet;

// Existing Hub input budget; this includes the retained active result.
pub(super) const CAPACITY: usize = 64;
#[derive(Default)]
struct Progress {
    entered: bool,
    full: bool,
}
pub(super) struct Control {
    permit: SendPermit,
    until: Instant,
    business: AtomicBool,
    progress: Mutex<Progress>,
    cancelled: AtomicBool,
}
impl Control {
    fn new(request: &CommandRequest) -> Arc<Self> {
        let until = request
            .deadline
            .checked_sub(REPLY_MARGIN)
            .unwrap_or(request.deadline);
        Arc::new(Self {
            permit: request.send_permit(until),
            until,
            business: AtomicBool::new(false),
            progress: Mutex::new(Progress::default()),
            cancelled: AtomicBool::new(false),
        })
    }
    pub(super) fn wanted(&self) -> bool {
        !self.cancelled.load(Ordering::Acquire) && self.permit.wanted()
    }
    /// Arm only after technical TCP/TLS/auth setup, before HTTP request handoff.
    pub(super) fn begin_business(&self) -> bool {
        if !self.wanted() {
            return false;
        }
        self.business.store(true, Ordering::Release);
        true
    }
    fn enter_native(&self, progress: &mut Progress) -> io::Result<()> {
        if self.cancelled.load(Ordering::Acquire) || Instant::now() >= self.until {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        if self.business.load(Ordering::Acquire) {
            if !self.permit.begin_send() {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
            // Pending is conservatively possibly handed, never evidence of zero.
            progress.entered = true;
        }
        Ok(())
    }
    pub(super) fn is_full(&self) -> bool {
        self.progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .full
    }
}

/// This belongs BELOW TLS in the future backend, so reads cannot bypass it.
/// No TLS connector or HTTP stack is duplicated by this preparatory module.
pub(super) struct Native<T> {
    pub(super) inner: T,
    pub(super) control: Arc<Control>,
    // May be armed only when the complete request has drained through its codec.
    // This signal is MISSING from the current production HTTP APIs.
    pub(super) final_flush: bool,
}
impl<T: AsyncRead + Unpin> AsyncRead for Native<T> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}
impl<T: AsyncWrite + Unpin> AsyncWrite for Native<T> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        let control = Arc::clone(&this.control);
        let mut progress = control
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Err(error) = control.enter_native(&mut progress) {
            return Poll::Ready(Err(error));
        }
        Pin::new(&mut this.inner).poll_write(cx, bytes)
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let control = Arc::clone(&this.control);
        let mut progress = control
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Err(error) = control.enter_native(&mut progress) {
            return Poll::Ready(Err(error));
        }
        let result = Pin::new(&mut this.inner).poll_flush(cx);
        if this.final_flush
            && matches!(&result, Poll::Ready(Ok(())))
            && Instant::now() < control.until
        {
            // Native outcome publication and retirement share this synchronous lock.
            // No post-await publication gap can erase a timely Full from the snapshot.
            progress.full = true;
        }
        result
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rpc {
    Accepted,
    Refused,
    Expired,
    Lost,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Accepted,
    Refused,
    Expired,
    Zero,
    Uncertain,
    Busy,
}
pub(super) struct Completion {
    pub(super) request: CommandRequest,
    pub(super) outcome: Outcome,
}
struct Waiting<O> {
    request: CommandRequest,
    order: O,
    control: Arc<Control>,
}
struct Active {
    request: CommandRequest,
    control: Arc<Control>,
}
pub(super) struct Queue<O> {
    waiting: VecDeque<Waiting<O>>,
    active: Option<Active>,
    pub(super) tasks: JoinSet<Rpc>,
    closed: bool,
}
impl<O: Send + 'static> Queue<O> {
    pub(super) fn new() -> Self {
        Self {
            waiting: VecDeque::new(),
            active: None,
            tasks: JoinSet::new(),
            closed: false,
        }
    }
    pub(super) fn len(&self) -> usize {
        self.waiting.len() + usize::from(self.active.is_some())
    }
    pub(super) fn admit(&mut self, request: CommandRequest, order: O) -> Option<Completion> {
        let control = Control::new(&request);
        let refusal = if self.closed {
            Some(Outcome::Zero)
        } else if self.len() >= CAPACITY {
            Some(Outcome::Busy)
        } else if !control.wanted() || Instant::now() + MIN_LEFT >= control.until {
            Some(Outcome::Zero)
        } else {
            None
        };
        if let Some(outcome) = refusal {
            return Some(Completion { request, outcome });
        }
        self.waiting.push_back(Waiting {
            request,
            order,
            control,
        });
        None
    }
    pub(super) fn tick(&mut self) -> Vec<Completion> {
        let mut done = Vec::new();
        let mut kept = VecDeque::new();
        for waiting in self.waiting.drain(..) {
            if waiting.control.wanted() && Instant::now() + MIN_LEFT < waiting.control.until {
                kept.push_back(waiting);
            } else {
                done.push(Completion {
                    request: waiting.request,
                    outcome: Outcome::Zero,
                });
            }
        }
        self.waiting = kept;
        if let Some(active) = &self.active {
            // An acquired Full request keeps its bounded response acquisition
            // after caller departure. It grants no further business writes.
            let progress = active
                .control
                .progress
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if Instant::now() >= active.control.until
                || (!progress.full && !active.control.wanted())
            {
                active.control.cancelled.store(true, Ordering::Release);
                self.tasks.abort_all();
            }
        }
        done
    }
    pub(super) fn dispatch<F>(&mut self, start: impl FnOnce(O, Arc<Control>) -> F + Send + 'static)
    where
        F: std::future::Future<Output = Rpc> + Send + 'static,
    {
        if self.closed || self.active.is_some() {
            return;
        }
        let Some(waiting) = self.waiting.pop_front() else {
            return;
        };
        let control = Arc::clone(&waiting.control);
        self.active = Some(Active {
            request: waiting.request,
            control: Arc::clone(&control),
        });
        self.tasks.spawn(async move {
            tokio::time::timeout_at(control.until.into(), start(waiting.order, control))
                .await
                .unwrap_or(Rpc::Lost)
        });
    }
    /// Only after join_next has delivered the actual terminal result.
    pub(super) fn finish(
        &mut self,
        result: &Result<Rpc, tokio::task::JoinError>,
    ) -> Option<Completion> {
        let active = self.active.take()?;
        let outcome = match result {
            Ok(Rpc::Accepted) => Outcome::Accepted,
            Ok(Rpc::Refused) => Outcome::Refused,
            Ok(Rpc::Expired) => Outcome::Expired,
            _ if active
                .control
                .progress
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entered =>
            {
                Outcome::Uncertain
            }
            _ => Outcome::Zero,
        };
        Some(Completion {
            request: active.request,
            outcome,
        })
    }
    /// Retire this session's queue; callers still collect tasks and finish them.
    pub(super) fn close(&mut self) -> Vec<Completion> {
        self.closed = true;
        if let Some(active) = &self.active {
            active.control.cancelled.store(true, Ordering::Release);
        }
        self.tasks.abort_all();
        self.waiting
            .drain(..)
            .map(|w| Completion {
                request: w.request,
                outcome: Outcome::Zero,
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "order_model_tests.rs"]
mod tests;
