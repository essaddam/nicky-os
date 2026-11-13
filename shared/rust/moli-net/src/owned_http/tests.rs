//! Prepared only. Real Hyper framing over private IO, never an endpoint or TLS.
use super::*;
use std::io as sysio;
use std::pin::Pin;
use std::sync::{Mutex, atomic::AtomicUsize};
use std::task::{Context, Poll, Waker};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, DuplexStream, ReadBuf};
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;
const WAIT: Duration = Duration::from_secs(2);
#[derive(Clone, Copy)]
enum Mode {
    Open,
    Pending,
    Partial,
    Flush,
}
struct Gate {
    mode: Mode,
    open: AtomicBool,
    entered: Semaphore,
    seen: AtomicBool,
    waker: Mutex<Option<Waker>>,
    written: AtomicUsize,
    dropped: AtomicBool,
}
impl Gate {
    fn new(mode: Mode) -> Arc<Self> {
        Arc::new(Self {
            mode,
            open: AtomicBool::new(false),
            entered: Semaphore::new(0),
            seen: AtomicBool::new(false),
            waker: Mutex::new(None),
            written: AtomicUsize::new(0),
            dropped: AtomicBool::new(false),
        })
    }
    fn hold(&self, cx: &Context<'_>) {
        *self.waker.lock().unwrap() = Some(cx.waker().clone());
        if !self.seen.swap(true, Ordering::AcqRel) {
            self.entered.add_permits(1);
        }
    }
    fn release(&self) {
        self.open.store(true, Ordering::Release);
        if let Some(w) = self.waker.lock().unwrap().take() {
            w.wake();
        }
    }
}
struct Channel {
    stream: DuplexStream,
    gate: Arc<Gate>,
}
impl Drop for Channel {
    fn drop(&mut self) {
        self.gate.dropped.store(true, Ordering::Release);
    }
}
impl AsyncRead for Channel {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        b: &mut ReadBuf<'_>,
    ) -> Poll<sysio::Result<()>> {
        Pin::new(&mut self.stream).poll_read(cx, b)
    }
}
impl AsyncWrite for Channel {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<sysio::Result<usize>> {
        let this = self.get_mut();
        let held = !this.gate.open.load(Ordering::Acquire);
        if held
            && (matches!(this.gate.mode, Mode::Pending)
                || (matches!(this.gate.mode, Mode::Partial)
                    && this.gate.written.load(Ordering::Acquire) > 0))
        {
            this.gate.hold(cx);
            return Poll::Pending;
        }
        let bytes = if held && matches!(this.gate.mode, Mode::Partial) {
            &bytes[..1]
        } else {
            bytes
        };
        let result = Pin::new(&mut this.stream).poll_write(cx, bytes);
        if let Poll::Ready(Ok(n)) = result {
            this.gate.written.fetch_add(n, Ordering::AcqRel);
        }
        result
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<sysio::Result<()>> {
        let this = self.get_mut();
        if matches!(this.gate.mode, Mode::Flush) && !this.gate.open.load(Ordering::Acquire) {
            this.gate.hold(cx);
            return Poll::Pending;
        }
        Pin::new(&mut this.stream).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<sysio::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}
async fn seen(s: &Semaphore) -> bool {
    if let Ok(Ok(p)) = tokio::time::timeout(WAIT, s.acquire()).await {
        p.forget();
        true
    } else {
        false
    }
}
struct Case {
    task: Option<JoinHandle<Result<Reply, Error>>>,
    peer: Option<JoinHandle<sysio::Result<Vec<u8>>>>,
    control: Arc<Control>,
    gate: Arc<Gate>,
    reply: Arc<Semaphore>,
    received: Arc<Semaphore>,
}
impl Case {
    fn start(mode: Mode, live: Arc<AtomicBool>) -> Self {
        let (io, server) = tokio::io::duplex(4096);
        let gate = Gate::new(mode);
        let channel = Channel {
            stream: io,
            gate: Arc::clone(&gate),
        };
        let wanted = Arc::clone(&live);
        let native = live;
        let control = Control::new(
            Instant::now() + Duration::from_secs(5),
            Permission {
                wanted: Arc::new(move || wanted.load(Ordering::Acquire)),
                begin_send: Arc::new(move || native.load(Ordering::Acquire)),
                continuing: Arc::new(|| true),
            },
        );
        let scope = Arc::clone(&control);
        let request = Request::builder()
            .method("POST")
            .uri("/fixture")
            .header("cookie", "fixture-cookie")
            .body(Full::new(Bytes::from_static(b"fixture")))
            .unwrap();
        let task = tokio::spawn(async move {
            exchange_on_io(
                channel,
                "fixture.invalid",
                request,
                scope,
                Duration::from_secs(5),
                1024,
            )
            .await
        });
        let reply = Arc::new(Semaphore::new(0));
        let release = Arc::clone(&reply);
        let received = Arc::new(Semaphore::new(0));
        let received_peer = Arc::clone(&received);
        let peer = tokio::spawn(async move {
            let mut stream = server;
            let mut bytes = Vec::new();
            let mut complete = false;
            loop {
                let mut buf = [0; 512];
                let n = stream.read(&mut buf).await?;
                if n == 0 {
                    break;
                }
                bytes.extend_from_slice(&buf[..n]);
                if bytes.len() > 4096 {
                    return Err(sysio::Error::from(sysio::ErrorKind::InvalidData));
                }
                if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n")
                    && bytes.len() >= end + 4 + 7
                {
                    complete = true;
                    break;
                }
            }
            if complete {
                received_peer.add_permits(1);
                if let Ok(p) = release.acquire().await {
                    p.forget();
                }
                // Deliberately keep the socket alive after the response: a pending
                // flush must not be confused with an early HTTP response/EOF.
                if stream
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                    .await
                    .is_ok()
                {
                    let mut buf = [0; 512];
                    while stream.read(&mut buf).await.unwrap_or(0) > 0 {}
                }
            }
            Ok(bytes)
        });
        Self {
            task: Some(task),
            peer: Some(peer),
            control,
            gate,
            reply,
            received,
        }
    }
    async fn collect(&mut self) -> (Option<Result<Reply, Error>>, bool) {
        let Some(mut task) = self.task.take() else {
            return (None, false);
        };
        match tokio::time::timeout(WAIT, &mut task).await {
            Ok(Ok(r)) => (Some(r), true),
            Ok(Err(_)) => (None, false),
            Err(_) => {
                task.abort();
                let _ = task.await;
                self.control.after_join();
                (None, false)
            }
        }
    }
    async fn clean(mut self) -> (bool, Vec<u8>) {
        self.control.retire();
        self.gate.release();
        self.reply.add_permits(1);
        let mut clean = true;
        if self.task.is_some() {
            let (_, joined) = self.collect().await;
            clean &= joined;
        }
        let mut bytes = Vec::new();
        if let Some(mut peer) = self.peer.take() {
            match tokio::time::timeout(WAIT, &mut peer).await {
                Ok(Ok(Ok(b))) => bytes = b,
                Ok(_) => clean = false,
                Err(_) => {
                    peer.abort();
                    let _ = peer.await;
                    clean = false;
                }
            }
        }
        (clean && self.gate.dropped.load(Ordering::Acquire), bytes)
    }
}
fn live() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(true))
}

#[tokio::test]
async fn owned_http_zero_before_native_is_terminal() {
    let mut case = Case::start(Mode::Open, Arc::new(AtomicBool::new(false)));
    let (result, joined) = case.collect().await;
    let snapshot = case.control.snapshot();
    let (clean, bytes) = case.clean().await;
    assert!(
        joined && clean && snapshot.terminal && !snapshot.native_entered && !snapshot.frame_full
    );
    assert!(matches!(result, Some(Err(Error::BeforeSend))));
    assert!(bytes.is_empty());
}
#[tokio::test]
async fn owned_http_pending_then_revoke_is_uncertain_not_zero() {
    let allowed = live();
    let mut case = Case::start(Mode::Pending, Arc::clone(&allowed));
    let entered = seen(&case.gate.entered).await;
    allowed.store(false, Ordering::Release);
    let (result, joined) = case.collect().await;
    let snapshot = case.control.snapshot();
    let (clean, bytes) = case.clean().await;
    assert!(
        entered
            && joined
            && clean
            && snapshot.terminal
            && snapshot.native_entered
            && !snapshot.frame_full
    );
    assert!(matches!(result, Some(Err(Error::Uncertain))));
    assert!(bytes.is_empty());
}
#[tokio::test]
async fn owned_http_partial_retirement_has_no_tail() {
    let mut case = Case::start(Mode::Partial, live());
    let entered = seen(&case.gate.entered).await;
    case.control.retire();
    let (result, joined) = case.collect().await;
    let snapshot = case.control.snapshot();
    let (clean, bytes) = case.clean().await;
    assert!(
        entered
            && joined
            && clean
            && snapshot.native_entered
            && !snapshot.frame_full
            && snapshot.terminal
    );
    assert!(matches!(result, Some(Err(Error::Uncertain))));
    assert_eq!(bytes.len(), 1);
}
#[tokio::test]
async fn owned_http_full_keeps_response_after_caller_left() {
    let allowed = live();
    let mut case = Case::start(Mode::Open, Arc::clone(&allowed));
    let received = seen(&case.received).await;
    let full = tokio::time::timeout(WAIT, async {
        while !case.control.snapshot().frame_full {
            tokio::task::yield_now().await;
        }
    })
    .await
    .is_ok();
    allowed.store(false, Ordering::Release);
    case.reply.add_permits(1);
    let (result, joined) = case.collect().await;
    let snapshot = case.control.snapshot();
    let (clean, _) = case.clean().await;
    assert!(
        received
            && full
            && joined
            && clean
            && snapshot.frame_full
            && snapshot.terminal
            && snapshot.response_status == Some(StatusCode::OK)
    );
    assert!(
        matches!(result,Some(Ok(reply)) if reply.status==StatusCode::OK&&reply.body.as_ref()==b"{}")
    );
}
#[tokio::test]
async fn owned_http_body_received_does_not_prove_flush_full() {
    let mut case = Case::start(Mode::Flush, live());
    let entered = seen(&case.gate.entered).await;
    let received = seen(&case.received).await;
    case.reply.add_permits(1);
    tokio::time::sleep(Duration::from_millis(20)).await;
    let early = case.control.snapshot();
    let premature = case.task.as_ref().unwrap().is_finished();
    case.gate.release();
    let (result, joined) = case.collect().await;
    let final_snapshot = case.control.snapshot();
    let (clean, _) = case.clean().await;
    assert!(
        entered
            && received
            && joined
            && clean
            && !early.frame_full
            && !premature
            && final_snapshot.frame_full
    );
    assert!(matches!(result, Some(Ok(_))));
}
#[tokio::test]
async fn owned_http_headers_and_fixed_body_are_preserved() {
    let mut case = Case::start(Mode::Open, live());
    let received = seen(&case.received).await;
    case.reply.add_permits(1);
    let (result, joined) = case.collect().await;
    let (clean, bytes) = case.clean().await;
    assert!(received && joined && clean && matches!(result, Some(Ok(_))));
    assert!(bytes.ends_with(b"fixture"));
    assert!(
        bytes
            .windows(b"fixture-cookie".len())
            .any(|w| w == b"fixture-cookie")
    );
}

struct CountWrites(Arc<AtomicUsize>);
impl AsyncWrite for CountWrites {
    fn poll_write(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        b: &[u8],
    ) -> Poll<sysio::Result<usize>> {
        self.0.fetch_add(1, Ordering::AcqRel);
        Poll::Ready(Ok(b.len()))
    }
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<sysio::Result<()>> {
        Poll::Ready(Ok(()))
    }
    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<sysio::Result<()>> {
        Poll::Ready(Ok(()))
    }
}
struct ReadThatWrites(io::Native<CountWrites>);
impl AsyncRead for ReadThatWrites {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        _: &mut ReadBuf<'_>,
    ) -> Poll<sysio::Result<()>> {
        match Pin::new(&mut self.0).poll_write(cx, b"simulated-TLS-protocol-write") {
            Poll::Ready(Ok(_)) => Poll::Ready(Ok(())),
            Poll::Ready(Err(e)) => Poll::Ready(Err(e)),
            Poll::Pending => Poll::Pending,
        }
    }
}
#[tokio::test]
async fn owned_http_native_guard_also_covers_simulated_read_writes() {
    let control = Control::new(
        Instant::now() + WAIT,
        Permission {
            wanted: Arc::new(|| false),
            begin_send: Arc::new(|| false),
            continuing: Arc::new(|| true),
        },
    );
    control.http_started.store(true, Ordering::Release);
    let writes = Arc::new(AtomicUsize::new(0));
    let mut model = ReadThatWrites(io::Native {
        inner: CountWrites(Arc::clone(&writes)),
        control,
    });
    let mut one = [0];
    let result = model.read(&mut one).await;
    drop(model);
    assert!(result.is_err());
    assert_eq!(writes.load(Ordering::Acquire), 0);
}

#[tokio::test]
async fn owned_http_streaming_header_is_rejected_without_emission() {
    let (stream, mut peer) = tokio::io::duplex(1024);
    let control = Control::new(
        Instant::now() + WAIT,
        Permission {
            wanted: Arc::new(|| true),
            begin_send: Arc::new(|| true),
            continuing: Arc::new(|| true),
        },
    );
    let request = Request::builder()
        .method("POST")
        .uri("/fixture")
        .header("transfer-encoding", "chunked")
        .body(Full::new(Bytes::from_static(b"fixture")))
        .unwrap();
    let result = exchange_on_io(
        stream,
        "fixture.invalid",
        request,
        Arc::clone(&control),
        WAIT,
        1024,
    )
    .await;
    let mut byte = [0];
    let read = tokio::time::timeout(WAIT, peer.read(&mut byte)).await;
    let snapshot = control.snapshot();
    drop(peer);
    assert!(
        matches!(result, Err(Error::BeforeSend))
            && matches!(read, Ok(Ok(0)))
            && snapshot.terminal
            && !snapshot.native_entered
    );
}
