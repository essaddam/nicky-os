//! The syscall I/O backend completes its work while polled.

use std::future::Future;
use std::marker::PhantomData;
use std::pin::pin;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{self, Thread};

struct Unpark(Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// Called only on a blocking thread or during startup, before consumers.
pub(crate) fn run<F: Future>(future: F) -> F::Output {
    Executor::default().run(future)
}

/// Reuse one caller-thread waker across the futures of a synchronous cursor.
#[derive(Debug)]
pub(crate) struct Executor {
    waker: Waker,
    // The captured thread must remain the polling thread; no global or TLS state.
    _local: PhantomData<Rc<()>>,
}

impl Default for Executor {
    fn default() -> Self {
        Self {
            waker: Waker::from(Arc::new(Unpark(thread::current()))),
            _local: PhantomData,
        }
    }
}

impl Executor {
    pub(crate) fn run<F: Future>(&self, future: F) -> F::Output {
        let mut future = pin!(future);
        let mut context = Context::from_waker(&self.waker);
        let mut pending = 0_u32;
        loop {
            if let Poll::Ready(value) = future.as_mut().poll(&mut context) {
                return value;
            }
            pending = pending.wrapping_add(1);
            if pending.is_multiple_of(64) {
                thread::yield_now();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::{poll_fn, ready};
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn reentrant_futures_preserve_values_and_pending_progress() {
        let mut polls = 0;
        let value = run(poll_fn(|cx| {
            polls += 1;
            assert_eq!(run(ready(7)), 7);
            if polls < 70 {
                cx.waker().wake_by_ref();
                Poll::Pending
            } else {
                Poll::Ready(42)
            }
        }));
        assert_eq!((value, polls), (42, 70));
    }

    #[test]
    fn a_waker_retained_by_another_thread_survives_until_completion() {
        let ready = Arc::new(AtomicBool::new(false));
        let observed = Arc::clone(&ready);
        let (send, receive) = std::sync::mpsc::sync_channel::<Waker>(1);
        let worker = thread::spawn(move || {
            let waker = receive.recv().unwrap();
            observed.store(true, Ordering::Release);
            waker.wake();
        });
        let mut registered = false;
        let value = run(poll_fn(|cx| {
            if !registered {
                send.send(cx.waker().clone()).unwrap();
                registered = true;
            }
            if ready.load(Ordering::Acquire) {
                Poll::Ready(17)
            } else {
                Poll::Pending
            }
        }));
        worker.join().unwrap();
        assert_eq!(value, 17);
    }
}
