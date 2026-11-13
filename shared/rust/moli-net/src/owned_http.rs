//! One explicitly owned fixed-length HTTP/1 exchange; no detached driver or retry.
//! Existing web APIs do not opt in implicitly. Native permission is checked below
//! TLS; a plaintext witness observes accepted framing, never parses responses.
mod io;
#[cfg(test)]
mod tests;

use http::{HeaderMap, Request, StatusCode};
use http_body_util::{BodyExt as _, Full};
use hyper::body::Bytes;
use hyper_util::rt::TokioIo;
use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::sync::Notify;

/// An acquired reply, not proof of a Full request: inspect snapshot.frame_full.
/// Headers/body can contain credentials: Debug exposes only the status.
pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Bytes,
}
impl std::fmt::Debug for Reply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reply")
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}
/// Safe transport stage only, without hosts, credentials, paths or body text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    BeforeSend,
    Uncertain,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::BeforeSend => "HTTP request not sent",
            Self::Uncertain => "HTTP result unconfirmed",
        })
    }
}
impl std::error::Error for Error {}
/// Synchronous authorization. begin_send is invoked before every native
/// business write/flush, not merely before handing a request to Hyper.
pub struct Permission {
    pub wanted: Arc<dyn Fn() -> bool + Send + Sync>,
    pub begin_send: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Session/generation/stop fence, independent of caller lifetime after Full.
    pub continuing: Arc<dyn Fn() -> bool + Send + Sync>,
}
impl std::fmt::Debug for Permission {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Permission").finish_non_exhaustive()
    }
}
/// Credential-free, bounded observations. Read terminally after owned work joins.
#[derive(Clone, Copy, Debug)]
pub struct Snapshot {
    pub native_entered: bool,
    pub frame_full: bool,
    pub full_at: Option<Instant>,
    pub response_status: Option<StatusCode>,
    pub terminal: bool,
}
/// One request only; create a fresh control for each validation/preview step.
pub struct Control {
    permission: Permission,
    send_by: Instant,
    retired: AtomicBool,
    http_started: AtomicBool,
    native_entered: AtomicBool,
    flushed: AtomicBool,
    terminal: AtomicBool,
    frame: Mutex<io::Frame>,
    acquired: Mutex<Option<Reply>>,
    status: Mutex<Option<StatusCode>>,
    wake: Notify,
}
impl std::fmt::Debug for Control {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OwnedHttpControl").finish_non_exhaustive()
    }
}
impl Control {
    #[must_use]
    pub fn new(send_by: Instant, permission: Permission) -> Arc<Self> {
        Arc::new(Self {
            permission,
            send_by,
            retired: AtomicBool::new(false),
            http_started: AtomicBool::new(false),
            native_entered: AtomicBool::new(false),
            flushed: AtomicBool::new(false),
            terminal: AtomicBool::new(false),
            frame: Mutex::new(io::Frame::default()),
            acquired: Mutex::new(None),
            status: Mutex::new(None),
            wake: Notify::new(),
        })
    }
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        let frame = self.frame.lock().unwrap_or_else(PoisonError::into_inner);
        Snapshot {
            native_entered: self.native_entered.load(Ordering::Acquire),
            frame_full: frame.full_at.is_some(),
            full_at: frame.full_at,
            response_status: *self.status.lock().unwrap_or_else(PoisonError::into_inner),
            terminal: self.terminal.load(Ordering::Acquire),
        }
    }
    /// Synchronizes normal retirement with publication of the last TLS flush.
    pub fn retire(&self) {
        let _frame = self.frame.lock().unwrap_or_else(PoisonError::into_inner);
        self.retired.store(true, Ordering::Release);
        self.wake.notify_waiters();
    }
    /// The owner calls this only AFTER collecting an aborted owning task.
    /// No connection child exists outside that task, so its IO has been dropped.
    pub fn after_join(&self) {
        self.terminal.store(true, Ordering::Release);
    }
    fn error(&self) -> Error {
        if self.native_entered.load(Ordering::Acquire) {
            Error::Uncertain
        } else {
            Error::BeforeSend
        }
    }
    fn before_native(&self) -> std::io::Result<()> {
        let allowed = !self.retired.load(Ordering::Acquire)
            && (self.permission.continuing)()
            && if self.flushed.load(Ordering::Acquire) {
                // No further plaintext writes are permitted above TLS after Full.
                // Only TLS protocol traffic from bounded response acquisition remains.
                true
            } else if Instant::now() >= self.send_by {
                false
            } else if self.http_started.load(Ordering::Acquire) {
                (self.permission.begin_send)()
            } else {
                (self.permission.wanted)()
            };
        if !allowed {
            return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        }
        if self.http_started.load(Ordering::Acquire) && !self.flushed.load(Ordering::Acquire) {
            self.native_entered.store(true, Ordering::Release);
        }
        Ok(())
    }
    fn stop_if_unwanted(&self) -> bool {
        let frame = self.frame.lock().unwrap_or_else(PoisonError::into_inner);
        if self.retired.load(Ordering::Acquire) || !(self.permission.continuing)() {
            self.retired.store(true, Ordering::Release);
            return true;
        }
        if frame.full_at.is_none()
            && (Instant::now() >= self.send_by || !(self.permission.wanted)())
        {
            self.retired.store(true, Ordering::Release);
            return true;
        }
        false
    }
    fn publish(&self, reply: Reply) {
        *self.status.lock().unwrap_or_else(PoisonError::into_inner) = Some(reply.status);
        *self.acquired.lock().unwrap_or_else(PoisonError::into_inner) = Some(reply);
    }
}

async fn prepare(
    mut request: Request<Full<Bytes>>,
    host: &str,
    port: u16,
    tls: bool,
    control: &Control,
) -> Result<Request<Full<Bytes>>, Error> {
    if host.is_empty() || !host.is_ascii() || host.len() > 253 || port == 0 {
        return Err(Error::BeforeSend);
    }
    // This added API is for known Full bodies, never streaming/chunked or upgrades.
    if request
        .headers()
        .contains_key(http::header::TRANSFER_ENCODING)
        || request
            .headers()
            .get_all(http::header::CONTENT_LENGTH)
            .iter()
            .count()
            > 1
        || !matches!(
            request.version(),
            http::Version::HTTP_10 | http::Version::HTTP_11
        )
        || request.headers().contains_key(http::header::UPGRADE)
        || request.method() == http::Method::CONNECT
    {
        return Err(Error::BeforeSend);
    }
    if !request.headers().contains_key(http::header::HOST) {
        let authority = if (tls && port == 443) || (!tls && port == 80) {
            host.to_owned()
        } else {
            format!("{host}:{port}")
        };
        request.headers_mut().insert(
            http::header::HOST,
            authority.parse().map_err(|_| Error::BeforeSend)?,
        );
    }
    let (head, body) = request.into_parts();
    let bytes = body
        .collect()
        .await
        .map_err(|_| Error::BeforeSend)?
        .to_bytes();
    if head
        .headers
        .get(http::header::CONTENT_LENGTH)
        .is_some_and(|v| v.to_str().ok().and_then(|v| v.parse::<usize>().ok()) != Some(bytes.len()))
    {
        return Err(Error::BeforeSend);
    }
    let mut frame = control.frame.lock().unwrap_or_else(PoisonError::into_inner);
    if frame.expected_body.is_some() {
        return Err(Error::BeforeSend);
    }
    frame.expected_body = Some(bytes.len());
    drop(frame);
    Ok(Request::from_parts(head, Full::new(bytes)))
}

/// A public-CA connection with permission under TLS. One request, no retry.
/// limit caps the existing exchange bound; absolute send_by never moves or
/// gains scheduler delay. A response already acquired is retained at retirement.
/// After Full, caller departure cannot discard an already acquired response.
pub async fn request(
    host: &str,
    port: u16,
    tls: bool,
    request: Request<Full<Bytes>>,
    control: Arc<Control>,
    limit: Duration,
    max_body: usize,
) -> Result<Reply, Error> {
    let by = (tokio::time::Instant::now() + limit).min(control.send_by.into());
    let work = async {
        let request = prepare(request, host, port, tls, &control).await?;
        if control.stop_if_unwanted() {
            return Err(control.error());
        }
        let tcp = TcpStream::connect((host, port))
            .await
            .map_err(|_| control.error())?;
        let raw = io::Native {
            inner: tcp,
            control: Arc::clone(&control),
        };
        if tls {
            let name = rustls::pki_types::ServerName::try_from(host.to_owned())
                .map_err(|_| control.error())?;
            let stream = tokio_rustls::TlsConnector::from(crate::public_tls())
                .connect(name, raw)
                .await
                .map_err(|_| control.error())?;
            exchange(stream, request, Arc::clone(&control), max_body).await
        } else {
            exchange(raw, request, Arc::clone(&control), max_body).await
        }
    };
    finish(work, &control, by).await
}

/// The same owned Hyper/witness path over an explicitly supplied channel.
/// This function performs NO TLS negotiation or endpoint authentication. The
/// caller supplies an already trusted transport (or a clearly labelled fixture).
pub async fn exchange_on_io<S>(
    stream: S,
    host: &str,
    request: Request<Full<Bytes>>,
    control: Arc<Control>,
    limit: Duration,
    max_body: usize,
) -> Result<Reply, Error>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let by = (tokio::time::Instant::now() + limit).min(control.send_by.into());
    let work = async {
        let request = prepare(request, host, 443, true, &control).await?;
        if control.stop_if_unwanted() {
            return Err(control.error());
        }
        let raw = io::Native {
            inner: stream,
            control: Arc::clone(&control),
        };
        exchange(raw, request, Arc::clone(&control), max_body).await
    };
    finish(work, &control, by).await
}

async fn finish<T>(
    work: impl std::future::Future<Output = Result<T, Error>>,
    control: &Control,
    by: tokio::time::Instant,
) -> Result<Reply, Error> {
    let mut work = Box::pin(work);
    let result = tokio::select! { biased; result=&mut work=>result.map(|_|()),()=tokio::time::sleep_until(by)=>Err(control.error()) };
    // Dropping this one owned future drops BOTH the response and connection IO.
    // There is no spawned Hyper driver hidden beyond the terminal marker.
    drop(work);
    control.retire();
    control.terminal.store(true, Ordering::Release);
    if let Some(reply) = control
        .acquired
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
    {
        return Ok(reply);
    }
    Err(result.err().unwrap_or_else(|| control.error()))
}

async fn exchange<S>(
    stream: S,
    request: Request<Full<Bytes>>,
    control: Arc<Control>,
    max_body: usize,
) -> Result<(), Error>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let stream = io::Plain {
        inner: stream,
        control: Arc::clone(&control),
    };
    // Same HTTP/1 builder defaults as the existing web path; only ownership changes.
    let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
        .await
        .map_err(|_| control.error())?;
    if control.stop_if_unwanted() {
        return Err(control.error());
    }
    control.http_started.store(true, Ordering::Release);
    let received = Arc::clone(&control);
    let response = async move {
        let response = sender
            .send_request(request)
            .await
            .map_err(|_| received.error())?;
        let (head, body) = response.into_parts();
        let body = crate::read_body(body, max_body)
            .await
            .map_err(|_| received.error())?;
        received.publish(Reply {
            status: head.status,
            headers: head.headers,
            body,
        });
        Ok::<(), Error>(())
    };
    let mut response = Box::pin(response);
    let mut connection = Some(Box::pin(connection));
    let mut response_done = false;
    let mut connection_done = false;
    let mut failed = false;
    let mut tick = tokio::time::interval(Duration::from_millis(20));
    loop {
        if response_done && (control.flushed.load(Ordering::Acquire) || connection_done || failed) {
            break;
        }
        tokio::select! { biased;
            result=&mut response,if !response_done=>{response_done=true;failed=result.is_err();}
            _=async {connection.as_mut().expect("owned HTTP driver missing").as_mut().await},if !connection_done=>{connection_done=true;}
            ()=control.wake.notified()=>{if control.stop_if_unwanted(){break;}}
            _=tick.tick()=>{if control.stop_if_unwanted(){break;}}
        }
        // Release the completed driver's senders/IO before draining any already
        // buffered response; a finished future must not keep a body channel open.
        if connection_done {
            connection.take();
        }
    }
    drop(response);
    drop(connection);
    if response_done && !failed {
        Ok(())
    } else {
        Err(control.error())
    }
}
