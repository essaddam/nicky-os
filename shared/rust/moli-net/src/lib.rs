//! HTTPS to LAN appliances (Hue bridge, Reolink station…).
//!
//! They serve certificates no public CA vouches for. Instead of disabling
//! verification, the certificate's SHA-256 fingerprint is pinned the first
//! time (trust on first use) and enforced afterwards: another machine
//! answering on that address is refused.

#[cfg(feature = "contract-test")]
pub mod contract_test;

mod deadline;
pub use deadline::{ConnectTimeout, WebLimits, web_bounded};
pub mod lan;
mod legacy;
mod once;
pub mod owned_http;
pub use once::{OnceError, web_once, web_once_guarded};
pub mod proto;
pub mod upnp;
pub mod wol;
pub mod ws;
pub mod wyoming;

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context as _, bail};
use http::{Request, StatusCode};
use http_body_util::{BodyExt as _, Full, LengthLimitError, Limited};
use hyper::body::Bytes;
use hyper::client::conn::http1::{self, SendRequest};
use hyper_util::rt::TokioIo;
use ring::digest::{SHA256, digest};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, SignatureScheme};
use socket2::{SockRef, TcpKeepalive};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

pub use http::Method;
pub use hyper::body::Bytes as Body;
/// A body read as it arrives ([`web_stream`]).
pub use hyper::body::Incoming;

/// Per step (connect, handshake, exchange).
pub const TIMEOUT: Duration = Duration::from_secs(4);

/// Marker of a pin mismatch in handshake errors.
pub const PIN_MISMATCH: &str = "certificate does not match the pinned fingerprint";

const MIB: usize = 1024 * 1024;

/// Largest answer read from a device (JSON states, UPnP documents).
pub const MAX_BODY: usize = 4 * MIB;

/// Largest answer read by [`PinnedHttps::send_slow`] (camera images).
pub const MAX_SLOW_BODY: usize = 16 * MIB;

/// An answer over its limit. Never retried: the device would send it again.
#[derive(Debug)]
pub struct BodyTooLarge(usize);

impl std::fmt::Display for BodyTooLarge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.0.is_multiple_of(MIB) {
            write!(f, "body too large (over {} MiB)", self.0 / MIB)
        } else {
            write!(f, "body too large (over {} bytes)", self.0)
        }
    }
}

impl std::error::Error for BodyTooLarge {}

/// A whole answer, at most `limit` bytes: a device (or whatever answers in
/// its place) cannot make us buffer without end.
async fn read_body<B>(body: B, limit: usize) -> anyhow::Result<Bytes>
where
    B: hyper::body::Body<Data = Bytes>,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    match Limited::new(body, limit).collect().await {
        Ok(collected) => Ok(collected.to_bytes()),
        Err(e) if e.is::<LengthLimitError>() => Err(BodyTooLarge(limit).into()),
        Err(e) => Err(anyhow::anyhow!(e)),
    }
}

#[derive(Debug)]
struct Pin {
    /// The fingerprint enforced. `None` until the first handshake, whose
    /// certificate becomes the only one accepted afterwards.
    expected: Mutex<Option<String>>,
    seen: Mutex<Option<String>>,
    provider: Arc<CryptoProvider>,
}

/// Lowercase hex without separators: `AB:CD:…` as typed in a config file
/// must match what [`fingerprint`] computes.
fn normalize(pin: &str) -> String {
    pin.chars()
        .filter(|c| *c != ':' && !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase()
}

fn fingerprint(cert: &CertificateDer<'_>) -> String {
    use std::fmt::Write as _;
    digest(&SHA256, cert.as_ref())
        .as_ref()
        .iter()
        .fold(String::with_capacity(64), |mut hex, b| {
            let _ = write!(hex, "{b:02x}");
            hex
        })
}

impl ServerCertVerifier for Pin {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let seen = fingerprint(end_entity);
        *self.seen.lock().unwrap_or_else(PoisonError::into_inner) = Some(seen.clone());
        // Check and record under one lock: two first handshakes racing must
        // not both win.
        let mut expected = self.expected.lock().unwrap_or_else(PoisonError::into_inner);
        match expected.as_deref() {
            Some(pinned) if pinned != seen => Err(rustls::Error::General(PIN_MISMATCH.into())),
            Some(_) => Ok(ServerCertVerified::assertion()),
            None => {
                // First contact: from now on, only this certificate.
                *expected = Some(seen);
                Ok(ServerCertVerified::assertion())
            }
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
        .or_else(|e| legacy_signature(e, message, cert, dss))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
        .or_else(|e| legacy_signature(e, message, cert, dss))
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// webpki cannot parse X.509 v1 certificates: check the handshake
/// signature against such a certificate's key directly. Anything else keeps
/// webpki's verdict.
fn legacy_signature(
    error: rustls::Error,
    message: &[u8],
    cert: &CertificateDer<'_>,
    dss: &DigitallySignedStruct,
) -> Result<HandshakeSignatureValid, rustls::Error> {
    match legacy::verify(cert.as_ref(), dss.scheme, message, dss.signature()) {
        Some(true) => Ok(HandshakeSignatureValid::assertion()),
        Some(false) => Err(rustls::Error::General(
            "handshake signature does not match the certificate".into(),
        )),
        None => Err(error),
    }
}

/// TLS for web APIs: certificates checked against the public CAs (Mozilla's
/// list, built in: the image has no system store).
pub fn public_tls() -> Arc<ClientConfig> {
    static CONFIG: std::sync::OnceLock<Arc<ClientConfig>> = std::sync::OnceLock::new();
    Arc::clone(CONFIG.get_or_init(|| {
        let roots = rustls::RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
        let config =
            ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_safe_default_protocol_versions()
                .expect("ring supports the default protocol versions")
                .with_root_certificates(roots)
                .with_no_client_auth();
        Arc::new(config)
    }))
}

/// A rustls client configuration that pins a certificate (trust on first
/// use), for any TLS transport (HTTPS here, MQTT in drivers).
#[derive(Clone)]
pub struct PinnedTls {
    pub config: Arc<ClientConfig>,
    pin: Arc<Pin>,
}

impl std::fmt::Debug for PinnedTls {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PinnedTls").finish_non_exhaustive()
    }
}

impl PinnedTls {
    /// `pin`: the fingerprint recorded earlier (hex, any case, `:` allowed),
    /// `None` to pin the first certificate seen.
    pub fn new(pin: Option<String>) -> anyhow::Result<Self> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let pin = Arc::new(Pin {
            expected: Mutex::new(pin.map(|pin| normalize(&pin))),
            seen: Mutex::new(None),
            provider: Arc::clone(&provider),
        });
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .dangerous()
            .with_custom_certificate_verifier(Arc::clone(&pin) as Arc<dyn ServerCertVerifier>)
            .with_no_client_auth();
        Ok(Self {
            config: Arc::new(config),
            pin,
        })
    }

    /// Same, presenting a client certificate (PEM): appliances that pair a
    /// remote by its certificate (Android TV Remote).
    pub fn with_client_cert(
        pin: Option<String>,
        cert_pem: &str,
        key_pem: &str,
    ) -> anyhow::Result<Self> {
        use rustls::pki_types::PrivateKeyDer;
        use rustls::pki_types::pem::PemObject as _;
        let chain = CertificateDer::pem_slice_iter(cert_pem.as_bytes())
            .collect::<Result<Vec<_>, _>>()
            .context("client certificate (PEM)")?;
        if chain.is_empty() {
            bail!("no certificate in the client certificate PEM");
        }
        let key = PrivateKeyDer::from_pem_slice(key_pem.as_bytes()).context("client key (PEM)")?;
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let pin = Arc::new(Pin {
            expected: Mutex::new(pin.map(|pin| normalize(&pin))),
            seen: Mutex::new(None),
            provider: Arc::clone(&provider),
        });
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .dangerous()
            .with_custom_certificate_verifier(Arc::clone(&pin) as Arc<dyn ServerCertVerifier>)
            .with_client_auth_cert(chain, key)
            .context("client certificate")?;
        Ok(Self {
            config: Arc::new(config),
            pin,
        })
    }

    /// A TLS stream to `host:port` with these settings (raw protocols:
    /// protobuf over TLS, Cast…).
    pub async fn connect(
        &self,
        host: &str,
        port: u16,
    ) -> anyhow::Result<tokio_rustls::client::TlsStream<TcpStream>> {
        let tcp = tokio::time::timeout(TIMEOUT, TcpStream::connect((host, port)))
            .await
            .context("connect timeout")??;
        let _ = tcp.set_nodelay(true);
        let name = ServerName::try_from(host.to_owned()).context("server name")?;
        let tls = tokio::time::timeout(
            TIMEOUT,
            TlsConnector::from(Arc::clone(&self.config)).connect(name, tcp),
        )
        .await
        .context("TLS handshake timeout")??;
        Ok(tls)
    }

    /// Fingerprint of the certificate presented during the last handshake.
    pub fn seen_fingerprint(&self) -> Option<String> {
        self.pin
            .seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Fingerprint enforced: the one given, or the first one seen.
    pub fn pinned_fingerprint(&self) -> Option<String> {
        self.pin
            .expected
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// One appliance: TLS settings and a reusable connection for requests
/// (streams get their own).
pub struct PinnedHttps {
    host: String,
    port: u16,
    tls: TlsConnector,
    pinned: PinnedTls,
    conn: tokio::sync::Mutex<Option<SendRequest<Full<Bytes>>>>,
    /// Long requests (camera images) keep their own connection between
    /// calls: a new TLS handshake for every image was most of their cost.
    slow: tokio::sync::Mutex<Option<SendRequest<Full<Bytes>>>>,
}

impl std::fmt::Debug for PinnedHttps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PinnedHttps")
            .field("host", &self.host)
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

impl PinnedHttps {
    /// `pin`: the fingerprint recorded earlier, `None` to pin the first
    /// certificate seen (store it before sending any secret).
    pub fn new(host: &str, port: u16, pin: Option<String>) -> anyhow::Result<Self> {
        let pinned = PinnedTls::new(pin)?;
        Ok(Self {
            host: host.to_owned(),
            port,
            tls: TlsConnector::from(Arc::clone(&pinned.config)),
            pinned,
            conn: tokio::sync::Mutex::new(None),
            slow: tokio::sync::Mutex::new(None),
        })
    }

    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Fingerprint of the certificate presented during the last handshake.
    pub fn seen_fingerprint(&self) -> Option<String> {
        self.pinned.seen_fingerprint()
    }

    /// Fingerprint enforced: the one given, or the first one seen.
    pub fn pinned_fingerprint(&self) -> Option<String> {
        self.pinned.pinned_fingerprint()
    }

    /// A request builder with the `host` header set.
    #[must_use]
    pub fn request(&self, method: Method, path: &str) -> http::request::Builder {
        // With the port unless it is the default: some appliances route
        // on the whole `Host` (a Philips TV answers 404 otherwise).
        let host = if self.port == 443 {
            self.host.clone()
        } else {
            format!("{}:{}", self.host, self.port)
        };
        Request::builder()
            .method(method)
            .uri(path)
            .header("host", host)
    }

    async fn connect(&self) -> anyhow::Result<SendRequest<Full<Bytes>>> {
        let tcp =
            tokio::time::timeout(TIMEOUT, TcpStream::connect((self.host.as_str(), self.port)))
                .await
                .context("connect timeout")?
                .with_context(|| format!("cannot reach {}", self.host))?;
        // An appliance unplugged mid-stream sends nothing, not even a reset:
        // keepalive probes turn that silence into an error within minutes.
        SockRef::from(&tcp).set_tcp_keepalive(
            &TcpKeepalive::new()
                .with_time(Duration::from_secs(60))
                .with_interval(Duration::from_secs(15)),
        )?;
        let name = ServerName::try_from(self.host.clone()).context("host name")?;
        let tls = tokio::time::timeout(TIMEOUT, self.tls.connect(name, tcp))
            .await
            .context("tls handshake timeout")?
            .context("tls handshake")?;
        let (sender, connection) = http1::handshake(TokioIo::new(tls)).await?;
        tokio::spawn(async move {
            let _ = connection.await;
        });
        Ok(sender)
    }

    /// A request on the shared connection. A reused connection the device
    /// silently dropped gets one retry on a fresh one: only send requests
    /// that are safe to repeat.
    pub async fn send(&self, request: Request<Full<Bytes>>) -> anyhow::Result<(StatusCode, Bytes)> {
        self.send_with_challenge(request)
            .await
            .map(|(status, body, _)| (status, body))
    }

    /// Like `send`, with the `WWW-Authenticate` header of the answer (for
    /// digest authentication).
    pub async fn send_with_challenge(
        &self,
        request: Request<Full<Bytes>>,
    ) -> anyhow::Result<(StatusCode, Bytes, Option<String>)> {
        let mut conn = self.conn.lock().await;
        let reused = conn.as_ref().is_some_and(|c| !c.is_closed());
        let retry = reused.then(|| clone_request(&request));
        match self.exchange(&mut conn, request).await {
            Err(e) if retry.is_some() && !e.is::<BodyTooLarge>() => {
                tracing::debug!(host = self.host, error = %e, "stale connection, retrying once");
                self.exchange(&mut conn, retry.expect("checked")).await
            }
            result => result,
        }
    }

    /// A request allowed `limit` instead of the usual few seconds (a
    /// battery camera waking up for an image), never on the shared
    /// connection. It reuses the images' own connection when that one is
    /// free (one image after another: no handshake each time); a second
    /// image in flight gets a fresh connection. Safe to repeat: a reused
    /// connection the device dropped is retried once on a fresh one. The
    /// answer may reach [`MAX_SLOW_BODY`] (every other one: [`MAX_BODY`]).
    pub async fn send_slow(
        &self,
        request: Request<Full<Bytes>>,
        limit: Duration,
    ) -> anyhow::Result<(StatusCode, Bytes)> {
        let mut slot = self.slow.try_lock().ok();
        let reused = slot
            .as_deref_mut()
            .and_then(Option::take)
            .filter(|s| !s.is_closed());
        let retry = reused.is_some().then(|| clone_request(&request));
        let mut sender = match reused {
            Some(sender) => sender,
            None => self.connect().await?,
        };
        let first = Self::exchange_slow(&mut sender, request, limit).await;
        let (result, sender) = match (first, retry) {
            (Err(e), Some(request)) if !e.is::<BodyTooLarge>() => {
                let mut fresh = self.connect().await?;
                let result = Self::exchange_slow(&mut fresh, request, limit).await;
                (result, fresh)
            }
            (result, _) => (result, sender),
        };
        match result {
            Ok(answer) => {
                if let Some(slot) = slot.as_deref_mut() {
                    *slot = Some(sender);
                }
                Ok(answer)
            }
            Err(e) => Err(e.context(format!("{} did not answer", self.host))),
        }
    }

    async fn exchange_slow(
        sender: &mut SendRequest<Full<Bytes>>,
        request: Request<Full<Bytes>>,
        limit: Duration,
    ) -> anyhow::Result<(StatusCode, Bytes)> {
        let exchange = async {
            sender.ready().await?;
            let response = sender.send_request(request).await?;
            let status = response.status();
            let body = read_body(response.into_body(), MAX_SLOW_BODY).await?;
            anyhow::Ok((status, body))
        };
        tokio::time::timeout(limit, exchange)
            .await
            .context("no answer in time")?
    }

    async fn exchange(
        &self,
        conn: &mut Option<SendRequest<Full<Bytes>>>,
        request: Request<Full<Bytes>>,
    ) -> anyhow::Result<(StatusCode, Bytes, Option<String>)> {
        if conn.as_ref().is_none_or(SendRequest::is_closed) {
            *conn = Some(self.connect().await?);
        }
        let sender = conn.as_mut().expect("connection just ensured");
        let exchange = async {
            sender.ready().await?;
            let response = sender.send_request(request).await?;
            let status = response.status();
            let challenge = response
                .headers()
                .get(http::header::WWW_AUTHENTICATE)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            let body = read_body(response.into_body(), MAX_BODY).await?;
            anyhow::Ok((status, body, challenge))
        };
        match tokio::time::timeout(TIMEOUT, exchange).await {
            Ok(Ok(result)) => Ok(result),
            Ok(Err(e)) => {
                *conn = None;
                Err(e)
            }
            Err(_) => {
                *conn = None;
                bail!("{} did not answer in time", self.host)
            }
        }
    }

    /// `send_with_challenge`, never retried (a key press: replaying it
    /// would toggle twice).
    pub async fn send_once_with_challenge(
        &self,
        request: Request<Full<Bytes>>,
    ) -> anyhow::Result<(StatusCode, Bytes, Option<String>)> {
        let mut conn = self.conn.lock().await;
        self.exchange(&mut conn, request).await
    }

    /// A request sent once, never retried (a login: a retry could open a
    /// second session).
    pub async fn send_once(
        &self,
        request: Request<Full<Bytes>>,
    ) -> anyhow::Result<(StatusCode, Bytes)> {
        let mut conn = self.conn.lock().await;
        self.exchange(&mut conn, request)
            .await
            .map(|(status, body, _)| (status, body))
    }

    /// A pinned HTTPS order sent once, with live permission checked after every
    /// connection/handshake wait and directly before handing the request to HTTP.
    /// The absolute deadline includes waiting for the shared connection slot.
    /// After handoff, permission changes never discard the bounded answer.
    ///
    /// # Errors
    /// Returns the conservative before/after-send stage, without downstream text.
    pub async fn send_once_guarded(
        &self,
        request: Request<Full<Bytes>>,
        deadline: std::time::Instant,
        allowed: impl Fn() -> bool + Send + Sync,
    ) -> Result<(StatusCode, Bytes), OnceError> {
        self.send_once_guarded_with_challenge(request, deadline, allowed)
            .await
            .map(|(status, body, _)| (status, body))
    }

    /// The same single guarded exchange, retaining WWW-Authenticate from the
    /// protected resource. A caller may negotiate an explicit 401 without
    /// replaying a request whose transport outcome is uncertain.
    ///
    /// # Errors
    /// Uses the same conservative before/after-send stages as `send_once_guarded`.
    pub async fn send_once_guarded_with_challenge(
        &self,
        request: Request<Full<Bytes>>,
        deadline: std::time::Instant,
        allowed: impl Fn() -> bool + Send + Sync,
    ) -> Result<(StatusCode, Bytes, Option<String>), OnceError> {
        let mut slot = tokio::time::timeout_at(deadline.into(), self.conn.lock())
            .await
            .map_err(|_| OnceError::BeforeSend)?;
        let connect = async {
            match slot.take().filter(|sender| !sender.is_closed()) {
                Some(sender) => Ok(sender),
                None => self.connect().await,
            }
        };
        let answer = pinned_exchange_guarded(connect, request, deadline, allowed).await?;
        *slot = Some(answer.sender);
        Ok((answer.status, answer.body, answer.challenge))
    }

    /// One exchange, including connection and body collection, with caller-owned
    /// body limit and response headers. Never retries or follows redirects.
    /// The sender is taken out of the shared slot so cancellation closes it.
    pub async fn send_once_limited_with_headers(
        &self,
        request: Request<Full<Bytes>>,
        max_body: usize,
    ) -> anyhow::Result<(StatusCode, http::HeaderMap, Bytes)> {
        let exchange = async {
            let mut slot = self.conn.lock().await;
            let mut sender = match slot.take().filter(|sender| !sender.is_closed()) {
                Some(sender) => sender,
                None => self.connect().await?,
            };
            sender.ready().await?;
            let (head, body) = sender.send_request(request).await?.into_parts();
            let body = read_body(body, max_body).await?;
            anyhow::Ok((head.status, head.headers, body))
        };
        tokio::time::timeout(TIMEOUT, exchange)
            .await
            .context("bounded HTTPS exchange timed out")?
    }

    /// Connects and shakes hands, nothing more: records the certificate's
    /// fingerprint before any secret is sent.
    pub async fn handshake(&self) -> anyhow::Result<()> {
        let mut conn = self.conn.lock().await;
        *conn = Some(self.connect().await?);
        Ok(())
    }

    /// A long-lived response (event stream) on a dedicated connection. Its
    /// length has no end by design: the caller bounds what it buffers.
    pub async fn stream(&self, request: Request<Full<Bytes>>) -> anyhow::Result<Incoming> {
        let mut sender = self.connect().await?;
        let response = tokio::time::timeout(TIMEOUT, sender.send_request(request))
            .await
            .context("stream timeout")??;
        if !response.status().is_success() {
            bail!("stream refused: {}", response.status());
        }
        Ok(response.into_body())
    }
}

struct GuardedAnswer {
    status: StatusCode,
    body: Bytes,
    challenge: Option<String>,
    sender: SendRequest<Full<Bytes>>,
}

async fn pinned_exchange_guarded(
    connect: impl std::future::Future<Output = anyhow::Result<SendRequest<Full<Bytes>>>>,
    request: Request<Full<Bytes>>,
    deadline: std::time::Instant,
    allowed: impl Fn() -> bool,
) -> Result<GuardedAnswer, OnceError> {
    let emitted = std::sync::atomic::AtomicBool::new(false);
    let exchange = async {
        let mut sender = connect.await.map_err(|_| OnceError::BeforeSend)?;
        sender.ready().await.map_err(|_| OnceError::BeforeSend)?;
        if std::time::Instant::now() >= deadline || !allowed() {
            return Err(OnceError::BeforeSend);
        }
        // No await may separate this authorization from HTTP handoff.
        emitted.store(true, std::sync::atomic::Ordering::Release);
        let response = sender
            .send_request(request)
            .await
            .map_err(|_| OnceError::AfterSend)?;
        let status = response.status();
        let challenge = response
            .headers()
            .get(http::header::WWW_AUTHENTICATE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let body = read_body(response.into_body(), MAX_BODY)
            .await
            .map_err(|_| OnceError::AfterSend)?;
        Ok(GuardedAnswer {
            status,
            body,
            challenge,
            sender,
        })
    };
    tokio::time::timeout_at(deadline.into(), exchange)
        .await
        .unwrap_or_else(|_| {
            Err(if emitted.load(std::sync::atomic::Ordering::Acquire) {
                OnceError::AfterSend
            } else {
                OnceError::BeforeSend
            })
        })
}

fn clone_request(request: &Request<Full<Bytes>>) -> Request<Full<Bytes>> {
    let mut copy = Request::builder()
        .method(request.method().clone())
        .uri(request.uri().clone())
        .version(request.version())
        .body(request.body().clone())
        .expect("valid request");
    *copy.headers_mut() = request.headers().clone();
    copy
}

/// A JSON body for a request builder.
pub fn json_body(
    builder: http::request::Builder,
    body: &serde_json::Value,
) -> anyhow::Result<Request<Full<Bytes>>> {
    Ok(builder
        .header("content-type", "application/json")
        .body(Full::new(Bytes::from(body.to_string())))?)
}

/// An empty body for a request builder.
pub fn empty(builder: http::request::Builder) -> anyhow::Result<Request<Full<Bytes>>> {
    Ok(builder.body(Full::new(Bytes::new()))?)
}

/// One plain-HTTP request to a LAN device (UPnP, local JSON APIs), on its
/// own connection: devices like these often close idle ones.
pub async fn plain(
    host: &str,
    port: u16,
    request: Request<Full<Bytes>>,
) -> anyhow::Result<(StatusCode, Bytes)> {
    plain_with_headers(host, port, request)
        .await
        .map(|(status, _, body)| (status, body))
}

/// Same, with the answer's headers (cookies, challenges).
pub async fn plain_with_headers(
    host: &str,
    port: u16,
    request: Request<Full<Bytes>>,
) -> anyhow::Result<(StatusCode, http::HeaderMap, Bytes)> {
    let exchange = async {
        let tcp = TcpStream::connect((host, port))
            .await
            .with_context(|| format!("cannot reach {host}:{port}"))?;
        let (mut sender, connection) = http1::handshake(TokioIo::new(tcp)).await?;
        tokio::spawn(async move {
            let _ = connection.await;
        });
        let response = sender.send_request(request).await?;
        let status = response.status();
        let headers = response.headers().clone();
        let body = read_body(response.into_body(), MAX_BODY).await?;
        anyhow::Ok((status, headers, body))
    };
    tokio::time::timeout(TIMEOUT, exchange)
        .await
        .with_context(|| format!("{host} did not answer in time"))?
}

/// An order that never left: [`plain_if`] found it no longer wanted before
/// sending it. Anything else after that point may have been sent.
#[derive(Debug)]
pub struct NotSent;

impl std::fmt::Display for NotSent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("not sent: no longer wanted")
    }
}

impl std::error::Error for NotSent {}

/// Like [`plain`], for an order that must not leave once nobody wants it:
/// `wanted` is asked before each step up to the request leaving (before
/// connecting, once connected, once the connection is set up), and an
/// order no longer wanted fails with [`NotSent`]. Once the request is
/// handed to the connection it may have left: its answer is then awaited
/// (within the usual bound) whatever `wanted` says, never sent again.
pub async fn plain_if(
    host: &str,
    port: u16,
    request: Request<Full<Bytes>>,
    wanted: impl Fn() -> bool,
) -> anyhow::Result<(StatusCode, Bytes)> {
    plain_limited_if(host, port, request, MAX_BODY, wanted).await
}

/// Like [`plain_if`], with a device-specific response body limit. The
/// limit is enforced while collecting frames, including chunked bodies.
/// An oversized response fails with [`BodyTooLarge`], never retried.
pub async fn plain_limited_if(
    host: &str,
    port: u16,
    request: Request<Full<Bytes>>,
    max_body: usize,
    wanted: impl Fn() -> bool,
) -> anyhow::Result<(StatusCode, Bytes)> {
    let still = || {
        if wanted() {
            Ok(())
        } else {
            Err(anyhow::Error::new(NotSent))
        }
    };
    let exchange = async {
        still()?;
        let tcp = TcpStream::connect((host, port))
            .await
            .with_context(|| format!("cannot reach {host}:{port}"))?;
        still()?;
        let (mut sender, connection) = http1::handshake(TokioIo::new(tcp)).await?;
        still()?;
        // From here the connection writes the request: it may have left.
        tokio::spawn(async move {
            let _ = connection.await;
        });
        let response = sender.send_request(request).await?;
        let status = response.status();
        let body = read_body(response.into_body(), max_body).await?;
        anyhow::Ok((status, body))
    };
    tokio::time::timeout(TIMEOUT, exchange)
        .await
        .with_context(|| format!("{host} did not answer in time"))?
}
/// One request to a web API (an LLM, a cloud service), on its own
/// connection: TLS checked against the public CAs when `tls`, the whole
/// exchange within `limit`, the answer capped at `max_body` bytes. The
/// `host` header is added when missing.
pub async fn web(
    host: &str,
    port: u16,
    tls: bool,
    request: Request<Full<Bytes>>,
    limit: Duration,
    max_body: usize,
) -> anyhow::Result<(StatusCode, Bytes)> {
    let exchange = async {
        let (status, body) = web_stream(host, port, tls, request, limit).await?;
        let body = http_body_util::Limited::new(body, max_body)
            .collect()
            .await
            .map_err(|e| anyhow::anyhow!("{host}: {e}"))?
            .to_bytes();
        anyhow::Ok((status, body))
    };
    tokio::time::timeout(limit, exchange)
        .await
        .with_context(|| format!("{host} did not answer in time"))?
}

/// Live authorization for an HTTP order. The final callback also records
/// the conservative emission boundary; it must be synchronous.
pub struct WebGuard<'a> {
    pub wanted: &'a (dyn Fn() -> bool + Send + Sync),
    pub begin_send: &'a (dyn Fn() -> bool + Send + Sync),
}

impl std::fmt::Debug for WebGuard<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebGuard").finish_non_exhaustive()
    }
}

/// Like [`web`], checking authorization after connection waits and immediately
/// before emission. Once handed to Hyper, the bounded answer is retained.
pub async fn web_if(
    host: &str,
    port: u16,
    tls: bool,
    request: Request<Full<Bytes>>,
    limit: Duration,
    max_body: usize,
    guard: WebGuard<'_>,
) -> anyhow::Result<(StatusCode, Bytes)> {
    let exchange = async {
        let response = web_response_if(host, port, tls, request, limit, Some(&guard), None).await?;
        let status = response.status();
        let body = Limited::new(response.into_body(), max_body)
            .collect()
            .await
            .map_err(|e| anyhow::anyhow!("{host}: {e}"))?
            .to_bytes();
        anyhow::Ok((status, body))
    };
    tokio::time::timeout(limit, exchange)
        .await
        .context("HTTP order did not answer in time")?
}

fn authorized(guard: Option<&WebGuard<'_>>, emission: bool) -> anyhow::Result<()> {
    if guard.is_some_and(|guard| {
        !(if emission {
            guard.begin_send
        } else {
            guard.wanted
        })()
    }) {
        return Err(NotSent.into());
    }
    Ok(())
}

/// Like [`web`], with the answer's headers too (a service that sets cookies).
pub async fn web_with_headers(
    host: &str,
    port: u16,
    tls: bool,
    request: Request<Full<Bytes>>,
    limit: Duration,
    max_body: usize,
) -> anyhow::Result<(StatusCode, http::HeaderMap, Bytes)> {
    let exchange = async {
        let (head, body) = web_response(host, port, tls, request, limit)
            .await?
            .into_parts();
        let body = http_body_util::Limited::new(body, max_body)
            .collect()
            .await
            .map_err(|e| anyhow::anyhow!("{host}: {e}"))?
            .to_bytes();
        anyhow::Ok((head.status, head.headers, body))
    };
    tokio::time::timeout(limit, exchange)
        .await
        .with_context(|| format!("{host} did not answer in time"))?
}

/// Like [`web`], but the answer's body is handed over as it arrives (audio
/// played while it is made): `limit` bounds the wait for the answer's head
/// only, the caller bounds the body (time and size).
pub async fn web_stream(
    host: &str,
    port: u16,
    tls: bool,
    request: Request<Full<Bytes>>,
    limit: Duration,
) -> anyhow::Result<(StatusCode, Incoming)> {
    let response = web_response(host, port, tls, request, limit).await?;
    Ok((response.status(), response.into_body()))
}

/// The answer's head (and its body, still to read), within `limit`.
async fn web_response(
    host: &str,
    port: u16,
    tls: bool,
    request: Request<Full<Bytes>>,
    limit: Duration,
) -> anyhow::Result<http::Response<Incoming>> {
    web_response_if(host, port, tls, request, limit, None, None).await
}

async fn web_response_if(
    host: &str,
    port: u16,
    tls: bool,
    mut request: Request<Full<Bytes>>,
    limit: Duration,
    guard: Option<&WebGuard<'_>>,
    connect_limit: Option<Duration>,
) -> anyhow::Result<http::Response<Incoming>> {
    if !request.headers().contains_key(http::header::HOST) {
        let value = if (tls && port == 443) || (!tls && port == 80) {
            host.to_owned()
        } else {
            format!("{host}:{port}")
        };
        request
            .headers_mut()
            .insert(http::header::HOST, value.parse().context("host header")?);
    }
    #[cfg(feature = "contract-test")]
    let trace = contract_test::Trace::capture(host, port, tls, &request)?;
    authorized(guard, false)?;
    let connect_by = connect_limit.map(|limit| tokio::time::Instant::now() + limit);
    let exchange = async {
        #[cfg(feature = "contract-test")]
        trace.stage(contract_test::Stage::BeforeTcp).await;
        authorized(guard, false)?;
        let connecting = async {
            #[cfg(feature = "contract-test")]
            let tcp = trace.connect(host, port).await?;
            #[cfg(not(feature = "contract-test"))]
            let tcp = TcpStream::connect((host, port))
                .await
                .with_context(|| format!("cannot reach {host}:{port}"))?;
            anyhow::Ok(tcp)
        };
        let tcp = if let Some(deadline) = connect_by {
            tokio::time::timeout_at(deadline, connecting)
                .await
                .map_err(|_| ConnectTimeout)??
        } else {
            connecting.await?
        };
        #[cfg(feature = "contract-test")]
        trace.stage(contract_test::Stage::AfterTcp).await;
        authorized(guard, false)?;
        let response = if tls {
            let name = ServerName::try_from(host.to_owned()).context("host name")?;
            #[cfg(feature = "contract-test")]
            let tls_config = trace.tls_config();
            #[cfg(not(feature = "contract-test"))]
            let tls_config = public_tls();
            let connector = TlsConnector::from(tls_config);
            let handshake = connector.connect(name, tcp);
            let stream = if let Some(deadline) = connect_by {
                tokio::time::timeout_at(deadline, handshake)
                    .await
                    .map_err(|_| ConnectTimeout)?
            } else {
                handshake.await
            }
            .with_context(|| format!("{host}: TLS"))?;
            #[cfg(feature = "contract-test")]
            trace.stage(contract_test::Stage::AfterTls).await;
            authorized(guard, false)?;
            let (mut sender, connection) = http1::handshake(TokioIo::new(stream)).await?;
            #[cfg(feature = "contract-test")]
            trace.spawn_connection(async move {
                connection
                    .await
                    .map_err(|error| contract_test::ConnectionFailure::from_hyper(&error))
            });
            #[cfg(not(feature = "contract-test"))]
            tokio::spawn(async move {
                let _ = connection.await;
            });
            #[cfg(feature = "contract-test")]
            trace.stage(contract_test::Stage::BeforeSend).await;
            authorized(guard, true)?;
            sender.send_request(request).await?
        } else {
            let (mut sender, connection) = http1::handshake(TokioIo::new(tcp)).await?;
            #[cfg(feature = "contract-test")]
            trace.spawn_connection(async move {
                connection
                    .await
                    .map_err(|error| contract_test::ConnectionFailure::from_hyper(&error))
            });
            #[cfg(not(feature = "contract-test"))]
            tokio::spawn(async move {
                let _ = connection.await;
            });
            #[cfg(feature = "contract-test")]
            trace.stage(contract_test::Stage::BeforeSend).await;
            authorized(guard, true)?;
            sender.send_request(request).await?
        };
        anyhow::Ok(response)
    };
    tokio::time::timeout(limit, exchange)
        .await
        .with_context(|| format!("{host} did not answer in time"))?
}

/// An `http(s)://host[:port]/path?query` address, for [`web`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebUrl {
    pub tls: bool,
    pub host: String,
    pub port: u16,
    /// Path and query, starting with `/`.
    pub path: String,
}

impl WebUrl {
    pub fn parse(url: &str) -> anyhow::Result<Self> {
        let url = url.trim();
        let (tls, rest) = if let Some(rest) = url.strip_prefix("https://") {
            (true, rest)
        } else if let Some(rest) = url.strip_prefix("http://") {
            (false, rest)
        } else {
            bail!("the address must start with https:// or http://");
        };
        let cut = rest.find(['/', '?']).unwrap_or(rest.len());
        let (authority, path) = rest.split_at(cut);
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, port)) => (host, port.parse().context("invalid port")?),
            None => (authority, if tls { 443 } else { 80 }),
        };
        if host.is_empty() || host.contains('@') {
            bail!("the address has no usable host");
        }
        let path = if path.is_empty() {
            "/".to_owned()
        } else if path.starts_with('?') {
            format!("/{path}")
        } else {
            path.to_owned()
        };
        Ok(Self {
            tls,
            host: host.to_owned(),
            port,
            path,
        })
    }
}

#[cfg(test)]
mod pin_tests {
    use super::*;

    /// The verifier only hashes the certificate's bytes: any bytes will do.
    fn verify(tls: &PinnedTls, cert: Vec<u8>) -> Result<ServerCertVerified, rustls::Error> {
        tls.pin.verify_server_cert(
            &CertificateDer::from(cert),
            &[],
            &ServerName::try_from("bridge").unwrap(),
            &[],
            UnixTime::now(),
        )
    }

    #[test]
    fn first_certificate_is_pinned_then_enforced() {
        let tls = PinnedTls::new(None).unwrap();
        assert_eq!(tls.pinned_fingerprint(), None);
        assert!(verify(&tls, vec![1, 2, 3]).is_ok());
        let pinned = tls.pinned_fingerprint().unwrap();
        assert_eq!(tls.seen_fingerprint().as_ref(), Some(&pinned));

        let refused = verify(&tls, vec![4, 5, 6]).unwrap_err();
        assert!(refused.to_string().contains(PIN_MISMATCH), "{refused}");
        assert_eq!(tls.pinned_fingerprint().as_ref(), Some(&pinned));
        assert!(verify(&tls, vec![1, 2, 3]).is_ok());
    }

    #[test]
    fn recorded_fingerprint_is_normalized() {
        let hex = fingerprint(&CertificateDer::from(vec![1, 2, 3]));
        let typed = hex
            .to_uppercase()
            .as_bytes()
            .chunks(2)
            .map(|pair| String::from_utf8_lossy(pair).into_owned())
            .collect::<Vec<_>>()
            .join(":");
        let tls = PinnedTls::new(Some(typed)).unwrap();
        assert_eq!(tls.pinned_fingerprint().as_ref(), Some(&hex));
        assert!(verify(&tls, vec![1, 2, 3]).is_ok());
        assert!(verify(&tls, vec![4, 5, 6]).is_err());
    }
}

#[cfg(test)]
mod body_tests {
    use super::*;

    #[tokio::test]
    async fn bodies_are_capped() {
        let body = Full::new(Bytes::from(vec![0u8; 10]));
        assert_eq!(read_body(body.clone(), 10).await.unwrap().len(), 10);
        let refused = read_body(body, 9).await.unwrap_err();
        assert!(refused.is::<BodyTooLarge>());
        assert_eq!(refused.to_string(), "body too large (over 9 bytes)");
        assert_eq!(
            BodyTooLarge(MAX_BODY).to_string(),
            "body too large (over 4 MiB)"
        );
    }
}

#[cfg(test)]
mod pinned_guard_tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn order() -> Request<Full<Bytes>> {
        empty(
            Request::builder()
                .method(Method::POST)
                .uri("/exec/apply")
                .header("host", "fixture"),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn pinned_send_rechecks_after_connection_wait_and_keeps_an_emitted_answer() {
        for revoke_before_send in [true, false] {
            let (client, mut peer) = tokio::io::duplex(4096);
            let entered = Arc::new(tokio::sync::Notify::new());
            let release = Arc::new(tokio::sync::Semaphore::new(0));
            let allowed = Arc::new(AtomicBool::new(true));
            let live = allowed.clone();
            let observed = tokio::spawn(async move {
                let mut head = Vec::new();
                loop {
                    let mut bytes = [0; 256];
                    let size = peer.read(&mut bytes).await.unwrap();
                    if size == 0 {
                        return head;
                    }
                    head.extend_from_slice(&bytes[..size]);
                    assert!(head.len() <= 4096);
                    if head.windows(4).any(|bytes| bytes == b"\r\n\r\n") {
                        live.store(false, Ordering::Release);
                        peer.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                            .await
                            .unwrap();
                        return head;
                    }
                }
            });
            let ready = entered.clone();
            let gate = release.clone();
            let wanted = allowed.clone();
            let sending = tokio::spawn(async move {
                let connect = async {
                    ready.notify_one();
                    gate.acquire().await.unwrap().forget();
                    let (sender, connection) = http1::handshake(TokioIo::new(client)).await?;
                    tokio::spawn(async move {
                        let _ = connection.await;
                    });
                    anyhow::Ok(sender)
                };
                pinned_exchange_guarded(
                    connect,
                    order(),
                    std::time::Instant::now() + Duration::from_secs(2),
                    || wanted.load(Ordering::Acquire),
                )
                .await
                .map(|answer| (answer.status, answer.body))
            });
            entered.notified().await;
            if revoke_before_send {
                allowed.store(false, Ordering::Release);
            }
            release.add_permits(1);
            let result = sending.await.unwrap();
            let head = timeout_observation(observed).await;
            if revoke_before_send {
                assert_eq!(result, Err(OnceError::BeforeSend));
                assert!(head.is_empty(), "revoked before the first HTTP byte");
            } else {
                assert_eq!(result.unwrap(), (StatusCode::OK, Bytes::from_static(b"{}")));
                assert!(head.starts_with(b"POST /exec/apply HTTP/1.1\r\n"));
                assert!(
                    !allowed.load(Ordering::Acquire),
                    "revoked while awaiting the response"
                );
            }
        }
    }

    async fn timeout_observation(task: tokio::task::JoinHandle<Vec<u8>>) -> Vec<u8> {
        tokio::time::timeout(Duration::from_secs(2), task)
            .await
            .unwrap()
            .unwrap()
    }

    #[tokio::test]
    async fn pinned_send_absolute_deadline_includes_the_connection_wait() {
        let started = std::time::Instant::now();
        let connection = std::future::pending::<anyhow::Result<SendRequest<Full<Bytes>>>>();
        let result = pinned_exchange_guarded(
            connection,
            order(),
            started + Duration::from_millis(50),
            || true,
        )
        .await;
        assert!(matches!(result, Err(OnceError::BeforeSend)));
        assert!(started.elapsed() < Duration::from_millis(500));
    }

    type Peer = (
        PinnedHttps,
        tokio::task::JoinHandle<Vec<u8>>,
        tokio::task::JoinHandle<()>,
    );

    async fn challenge_peer(lost: bool, live: Arc<AtomicBool>) -> Peer {
        let (client, mut peer) = tokio::io::duplex(4096);
        let observed = tokio::spawn(async move {
            let mut head = Vec::new();
            while !head.windows(4).any(|part| part == b"\r\n\r\n") {
                let mut bytes = [0; 256];
                let size = peer.read(&mut bytes).await.unwrap();
                if size == 0 {
                    return head;
                }
                head.extend_from_slice(&bytes[..size]);
                assert!(head.len() <= 4096);
            }
            live.store(false, Ordering::Release);
            if !lost {
                peer.write_all(b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Digest realm=\"fixture\", nonce=\"post-nonce\"\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}")
                    .await.unwrap();
            }
            head
        });
        let (sender, connection) = http1::handshake(TokioIo::new(client)).await.unwrap();
        let connection = tokio::spawn(async move {
            let _ = connection.await;
        });
        // Inject an already-connected sender; no TLS/DNS/socket is opened.
        let http = PinnedHttps::new("127.0.0.1", 0, Some("00".repeat(32))).unwrap();
        *http.conn.lock().await = Some(sender);
        (http, observed, connection)
    }

    #[tokio::test]
    async fn pinned_public_apis_keep_the_post_challenge_and_an_emitted_answer() {
        for with_challenge in [false, true] {
            let live = Arc::new(AtomicBool::new(true));
            let (http, observed, connection) = challenge_peer(false, Arc::clone(&live)).await;
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            let answer = if with_challenge {
                http.send_once_guarded_with_challenge(order(), deadline, || {
                    live.load(Ordering::Acquire)
                })
                .await
                .unwrap()
            } else {
                let (status, body) = http
                    .send_once_guarded(order(), deadline, || live.load(Ordering::Acquire))
                    .await
                    .unwrap();
                (status, body, None)
            };
            assert_eq!(answer.0, StatusCode::UNAUTHORIZED);
            assert_eq!(answer.1, Bytes::from_static(b"{}"));
            assert_eq!(
                answer.2.as_deref(),
                with_challenge.then_some("Digest realm=\"fixture\", nonce=\"post-nonce\"")
            );
            assert!(
                !live.load(Ordering::Acquire),
                "response arrived after revocation"
            );
            let head = timeout_observation(observed).await;
            assert_eq!(
                head.windows(b"POST /exec/apply ".len())
                    .filter(|w| *w == b"POST /exec/apply ")
                    .count(),
                1
            );
            drop(http);
            tokio::time::timeout(Duration::from_secs(2), connection)
                .await
                .unwrap()
                .unwrap();
        }
    }

    #[tokio::test]
    async fn pinned_challenge_exchange_never_retries_a_lost_response() {
        let live = Arc::new(AtomicBool::new(true));
        let (http, observed, connection) = challenge_peer(true, Arc::clone(&live)).await;
        let result = http
            .send_once_guarded_with_challenge(
                order(),
                std::time::Instant::now() + Duration::from_secs(2),
                || live.load(Ordering::Acquire),
            )
            .await;
        assert_eq!(result, Err(OnceError::AfterSend));
        let head = timeout_observation(observed).await;
        assert!(head.starts_with(b"POST /exec/apply HTTP/1.1\r\n"));
        drop(http);
        tokio::time::timeout(Duration::from_secs(2), connection)
            .await
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn pinned_challenge_deadline_also_bounds_waiting_for_the_shared_slot() {
        let http = Arc::new(PinnedHttps::new("127.0.0.1", 0, Some("00".repeat(32))).unwrap());
        let slot = http.conn.lock().await;
        let sending = Arc::clone(&http);
        let task = tokio::spawn(async move {
            sending
                .send_once_guarded_with_challenge(
                    order(),
                    std::time::Instant::now() + Duration::from_millis(50),
                    || true,
                )
                .await
        });
        let result = tokio::time::timeout(Duration::from_millis(500), task)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(result, Err(OnceError::BeforeSend));
        drop(slot);
    }
}

#[cfg(test)]
mod web_url_tests {
    use super::WebUrl;

    #[test]
    fn addresses_parse() {
        let u = WebUrl::parse("https://n8n.example.fr/webhook/abc?x=1").unwrap();
        assert_eq!(
            (u.tls, u.host.as_str(), u.port, u.path.as_str()),
            (true, "n8n.example.fr", 443, "/webhook/abc?x=1")
        );
        let l = WebUrl::parse("http://192.168.0.62:5678").unwrap();
        assert_eq!((l.tls, l.port, l.path.as_str()), (false, 5678, "/"));
        assert!(WebUrl::parse("ftp://x").is_err());
        assert!(WebUrl::parse("https://user@host/").is_err());
    }
}

#[cfg(test)]
mod plain_if_tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::{NotSent, empty, plain_if};

    /// A device that counts the bytes it receives, says when a whole
    /// request arrived (`got`), then answers 200.
    async fn device() -> (u16, Arc<AtomicUsize>, Arc<tokio::sync::Notify>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let bytes = Arc::new(AtomicUsize::new(0));
        let got = Arc::new(tokio::sync::Notify::new());
        let (b, g) = (Arc::clone(&bytes), Arc::clone(&got));
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let (b, g) = (Arc::clone(&b), Arc::clone(&g));
                tokio::spawn(async move {
                    let mut seen = Vec::new();
                    let mut buf = [0u8; 1024];
                    while let Ok(n) = socket.read(&mut buf).await {
                        if n == 0 {
                            return;
                        }
                        b.fetch_add(n, Ordering::SeqCst);
                        seen.extend_from_slice(&buf[..n]);
                        if seen.windows(4).any(|w| w == b"\r\n\r\n") {
                            g.notify_one();
                            // Answer a little later: the caller may leave meanwhile.
                            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                            let _ = socket
                                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 16\r\n\r\n{\"success\":true}")
                                .await;
                            return;
                        }
                    }
                });
            }
        });
        (port, bytes, got)
    }

    fn get() -> http::Request<http_body_util::Full<super::Bytes>> {
        empty(
            http::Request::builder()
                .uri("/lockAction?action=1")
                .header("host", "x"),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn twinkly_http_body_limit_stops_chunked_accumulation() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0; 2048];
            let _ = socket.read(&mut request).await.unwrap();
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n")
                .await
                .unwrap();
            // No Content-Length shortcut: the body limit must hold as it arrives.
            for _ in 0..9 {
                if socket.write_all(b"400\r\n").await.is_err() {
                    return;
                }
                if socket.write_all(&[b'x'; 1024]).await.is_err() {
                    return;
                }
                if socket.write_all(b"\r\n").await.is_err() {
                    return;
                }
            }
            let _ = socket.write_all(b"0\r\n\r\n").await;
        });
        let result = super::plain_limited_if("127.0.0.1", port, get(), 8192, || true).await;
        server.await.unwrap();
        assert!(result.err().is_some_and(|e| e.is::<super::BodyTooLarge>()));
    }

    #[tokio::test]
    async fn an_order_no_longer_wanted_never_leaves() {
        let (port, bytes, _) = device().await;
        // Not wanted from the start, or no longer once connected.
        let e = plain_if("127.0.0.1", port, get(), || false)
            .await
            .unwrap_err();
        assert!(e.is::<NotSent>(), "{e:#}");
        let asked = AtomicUsize::new(0);
        let e = plain_if("127.0.0.1", port, get(), || {
            asked.fetch_add(1, Ordering::SeqCst) == 0
        })
        .await
        .unwrap_err();
        assert!(e.is::<NotSent>(), "{e:#}");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert_eq!(
            bytes.load(Ordering::SeqCst),
            0,
            "nothing reached the device"
        );
    }

    #[tokio::test]
    async fn once_sent_its_answer_counts_even_if_the_caller_left() {
        let (port, _, got) = device().await;
        let left = Arc::new(AtomicBool::new(false));
        let leaving = {
            let left = Arc::clone(&left);
            tokio::spawn(async move {
                got.notified().await;
                left.store(true, Ordering::SeqCst);
            })
        };
        let wanted = {
            let left = Arc::clone(&left);
            move || !left.load(Ordering::SeqCst)
        };
        let (status, body) = plain_if("127.0.0.1", port, get(), wanted).await.unwrap();
        leaving.await.unwrap();
        assert!(
            left.load(Ordering::SeqCst),
            "the caller left after the request arrived"
        );
        assert_eq!(
            (status.as_u16(), &body[..]),
            (200, &b"{\"success\":true}"[..])
        );
    }
}
