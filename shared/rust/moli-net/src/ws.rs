//! A minimal WebSocket client (RFC 6455) over TLS, pinned for appliances
//! that speak JSON over a websocket (Sonos audio clips), public CAs for
//! cloud feeds (Tuya's message service, a mower's MQTT over websockets).
//! Text messages, and binary ones through [`WebSocket::send_binary`] /
//! [`WebSocket::recv_data`]; pings are answered; anything else ends the
//! conversation.

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, bail, ensure};
use ring::digest::{SHA1_FOR_LEGACY_USE_ONLY, digest};
use ring::rand::{SecureRandom, SystemRandom};
use rustls::ClientConfig;
use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

use crate::{PinnedTls, TIMEOUT, public_tls};

const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const MAX_HANDSHAKE: usize = 16 * 1024;
const MAX_MESSAGE: usize = 1024 * 1024;

pub struct WebSocket<S = TlsStream<TcpStream>> {
    stream: S,
    /// Bytes read but not yet consumed (a frame split across reads).
    buf: Vec<u8>,
    /// A message whose first fragments arrived: kept here, so that a receive
    /// given up between two of them loses nothing.
    partial: Vec<u8>,
    /// A ping heard by [`WebSocket::recv_data`], answered at the next send.
    pong: Option<Vec<u8>>,
}

impl<S> std::fmt::Debug for WebSocket<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebSocket").finish_non_exhaustive()
    }
}

impl WebSocket {
    /// Opens `wss://host:port/path` with extra handshake `headers`, the
    /// device's certificate pinned.
    pub async fn connect(
        host: &str,
        port: u16,
        path: &str,
        headers: &[(&str, &str)],
        tls: &PinnedTls,
    ) -> anyhow::Result<Self> {
        Self::open(host, port, path, headers, Arc::clone(&tls.config)).await
    }

    /// Same, to a service with a public certificate.
    pub async fn connect_public(
        host: &str,
        port: u16,
        path: &str,
        headers: &[(&str, &str)],
    ) -> anyhow::Result<Self> {
        Self::open(host, port, path, headers, public_tls()).await
    }

    async fn open(
        host: &str,
        port: u16,
        path: &str,
        headers: &[(&str, &str)],
        config: Arc<ClientConfig>,
    ) -> anyhow::Result<Self> {
        let tcp = tokio::time::timeout(TIMEOUT, TcpStream::connect((host, port)))
            .await
            .context("connect timeout")?
            .with_context(|| format!("cannot reach {host}:{port}"))?;
        let name = ServerName::try_from(host.to_owned()).context("host name")?;
        let mut stream =
            tokio::time::timeout(TIMEOUT, TlsConnector::from(config).connect(name, tcp))
                .await
                .context("tls handshake timeout")?
                .context("tls handshake")?;

        let mut raw = [0u8; 16];
        SystemRandom::new()
            .fill(&mut raw)
            .map_err(|_| anyhow::anyhow!("no randomness"))?;
        let key = base64(&raw);
        let mut request = format!(
            "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n"
        );
        for (name, value) in headers {
            ensure!(
                !name.contains(['\r', '\n']) && !value.contains(['\r', '\n']),
                "bad header"
            );
            let _ = write!(request, "{name}: {value}\r\n");
        }
        request.push_str("\r\n");
        stream.write_all(request.as_bytes()).await?;

        let mut buf = Vec::new();
        let end = loop {
            if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break i + 4;
            }
            ensure!(buf.len() < MAX_HANDSHAKE, "handshake answer too long");
            let mut chunk = [0u8; 2048];
            let n = tokio::time::timeout(TIMEOUT, stream.read(&mut chunk))
                .await
                .context("handshake timeout")??;
            ensure!(n > 0, "connection closed during the handshake");
            buf.extend_from_slice(&chunk[..n]);
        };
        let head = String::from_utf8_lossy(&buf[..end]).to_string();
        let mut lines = head.split("\r\n");
        let status = lines.next().unwrap_or_default();
        ensure!(
            status.starts_with("HTTP/1.1 101"),
            "websocket refused: {status}"
        );
        let expected =
            base64(digest(&SHA1_FOR_LEGACY_USE_ONLY, format!("{key}{GUID}").as_bytes()).as_ref());
        let accept = lines
            .filter_map(|l| l.split_once(':'))
            .find(|(name, _)| name.trim().eq_ignore_ascii_case("sec-websocket-accept"))
            .map(|(_, v)| v.trim().to_owned());
        ensure!(
            accept.as_deref() == Some(expected.as_str()),
            "bad websocket accept key"
        );
        buf.drain(..end);
        Ok(Self {
            stream,
            buf,
            partial: Vec::new(),
            pong: None,
        })
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> WebSocket<S> {
    pub async fn send_text(&mut self, text: &str) -> anyhow::Result<()> {
        self.send(0x1, text.as_bytes()).await
    }

    /// Sends text while permission stays live before the first accepted byte.
    /// The callback runs after frame preparation, at each first-write poll.
    /// Once started the frame finishes; false means no application frame left.
    pub async fn send_text_if(
        &mut self,
        text: &str,
        allowed: impl Fn() -> bool + Send + Sync,
    ) -> anyhow::Result<bool> {
        send_frame_if(&mut self.stream, 0x1, text.as_bytes(), allowed).await
    }

    /// Sends one binary message (MQTT over websockets), after the answer to
    /// a ping [`WebSocket::recv_data`] heard.
    pub async fn send_binary(&mut self, data: &[u8]) -> anyhow::Result<()> {
        self.send_binary_if(data, || true).await?;
        Ok(())
    }

    /// A physical order's permission follows it to the transport.
    /// False means no application data was emitted.
    pub async fn send_binary_if(
        &mut self,
        data: &[u8],
        wanted: impl Fn() -> bool + Send + Sync,
    ) -> anyhow::Result<bool> {
        binary_if(&mut self.stream, &mut self.pong, data, wanted).await
    }

    /// The next data message, text or binary, as bytes. Cancel-safe: it
    /// never writes (a ping is answered at the next [`WebSocket::send_binary`])
    /// and keeps what it read, so it can sit in a `select!` beside writes.
    pub async fn recv_data(&mut self) -> anyhow::Result<Vec<u8>> {
        loop {
            let (fin, opcode, payload) = self.frame().await?;
            match opcode {
                0x0..=0x2 => {
                    ensure!(
                        self.partial.len() + payload.len() <= MAX_MESSAGE,
                        "message too large"
                    );
                    self.partial.extend_from_slice(&payload);
                    if fin {
                        return Ok(std::mem::take(&mut self.partial));
                    }
                }
                0x9 => self.pong = Some(payload),
                0xA => {}
                0x8 => bail!("the server closed the websocket"),
                other => bail!("unexpected websocket frame {other:#x}"),
            }
        }
    }

    /// Keeps a quiet connection alive (the answer is skipped on receive).
    pub async fn ping(&mut self) -> anyhow::Result<()> {
        self.send(0x9, b"moli").await
    }

    /// The next text message (pings answered on the way). After a timeout,
    /// the next call goes on with the fragments already received.
    pub async fn recv_text(&mut self, limit: Duration) -> anyhow::Result<String> {
        tokio::time::timeout(limit, self.recv_inner())
            .await
            .context("no answer in time")?
    }

    async fn recv_inner(&mut self) -> anyhow::Result<String> {
        loop {
            let (fin, opcode, payload) = self.frame().await?;
            match opcode {
                0x0 | 0x1 => {
                    ensure!(
                        self.partial.len() + payload.len() <= MAX_MESSAGE,
                        "message too large"
                    );
                    self.partial.extend_from_slice(&payload);
                    if fin {
                        let message = std::mem::take(&mut self.partial);
                        return String::from_utf8(message).context("message is not UTF-8");
                    }
                }
                0x9 => self.send(0xA, &payload).await?,
                0xA => {}
                0x8 => bail!("the device closed the websocket"),
                other => bail!("unexpected websocket frame {other:#x}"),
            }
        }
    }

    /// Client frames are always masked.
    async fn send(&mut self, opcode: u8, payload: &[u8]) -> anyhow::Result<()> {
        send_frame(&mut self.stream, opcode, payload).await
    }

    async fn fill(&mut self, n: usize) -> anyhow::Result<()> {
        while self.buf.len() < n {
            let mut chunk = [0u8; 8192];
            let read = self.stream.read(&mut chunk).await?;
            ensure!(read > 0, "the device closed the connection");
            self.buf.extend_from_slice(&chunk[..read]);
        }
        Ok(())
    }

    /// One frame. Cancel-safe: nothing leaves `buf` until the whole frame is
    /// there, and nothing is awaited after.
    async fn frame(&mut self) -> anyhow::Result<(bool, u8, Vec<u8>)> {
        self.fill(2).await?;
        let (b0, b1) = (self.buf[0], self.buf[1]);
        let masked = b1 & 0x80 != 0;
        let (mut at, len) = match b1 & 0x7f {
            126 => {
                self.fill(4).await?;
                (
                    4,
                    usize::from(u16::from_be_bytes([self.buf[2], self.buf[3]])),
                )
            }
            127 => {
                self.fill(10).await?;
                let mut n = [0u8; 8];
                n.copy_from_slice(&self.buf[2..10]);
                (10, usize::try_from(u64::from_be_bytes(n))?)
            }
            n => (2, usize::from(n)),
        };
        ensure!(len <= MAX_MESSAGE, "frame too large");
        let mut mask = None;
        if masked {
            self.fill(at + 4).await?;
            mask = Some([
                self.buf[at],
                self.buf[at + 1],
                self.buf[at + 2],
                self.buf[at + 3],
            ]);
            at += 4;
        }
        self.fill(at + len).await?;
        let mut payload: Vec<u8> = self.buf[at..at + len].to_vec();
        if let Some(mask) = mask {
            for (b, m) in payload.iter_mut().zip(mask.iter().cycle()) {
                *b ^= m;
            }
        }
        self.buf.drain(..at + len);
        Ok((b0 & 0x80 != 0, b0 & 0x0f, payload))
    }
}

async fn binary_if(
    stream: &mut (impl AsyncWrite + Unpin),
    pong: &mut Option<Vec<u8>>,
    data: &[u8],
    wanted: impl Fn() -> bool,
) -> anyhow::Result<bool> {
    if !wanted() {
        return Ok(false);
    }
    if let Some(pong) = pong.take() {
        send_frame(stream, 0xA, &pong).await?;
    }
    send_frame_if(stream, 0x2, data, wanted).await
}

async fn send_frame(
    stream: &mut (impl AsyncWrite + Unpin),
    opcode: u8,
    payload: &[u8],
) -> anyhow::Result<()> {
    send_frame_if(stream, opcode, payload, || true).await?;
    Ok(())
}

async fn send_frame_if(
    stream: &mut (impl AsyncWrite + Unpin),
    opcode: u8,
    payload: &[u8],
    wanted: impl Fn() -> bool,
) -> anyhow::Result<bool> {
    let mut mask = [0u8; 4];
    SystemRandom::new()
        .fill(&mut mask)
        .map_err(|_| anyhow::anyhow!("no randomness"))?;
    let mut frame = vec![0x80 | opcode];
    match payload.len() {
        n if n < 126 => frame.push(0x80 | u8::try_from(n)?),
        n if let Ok(short) = u16::try_from(n) => {
            frame.push(0x80 | 0x7e);
            frame.extend_from_slice(&short.to_be_bytes());
        }
        n => {
            frame.push(0x80 | 0x7f);
            frame.extend_from_slice(&u64::try_from(n)?.to_be_bytes());
        }
    }
    frame.extend_from_slice(&mask);
    frame.extend(payload.iter().zip(mask.iter().cycle()).map(|(b, m)| b ^ m));
    // Recheck after preparation and every wake until the transport accepts
    // its first byte. Once started, finish the frame even if its caller leaves.
    let first = std::future::poll_fn(|cx| {
        if !wanted() {
            return std::task::Poll::Ready(Ok(None));
        }
        std::pin::Pin::new(&mut *stream)
            .poll_write(cx, &frame)
            .map(|result| result.map(Some))
    })
    .await?;
    let Some(first) = first else { return Ok(false) };
    ensure!(first > 0, "websocket write returned zero");
    stream.write_all(&frame[first..]).await?;
    stream.flush().await?;
    Ok(true)
}

/// Standard base64 with padding (handshake keys).
fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |acc, (i, b)| acc | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(
                    T[usize::try_from((n >> (18 - 6 * i)) & 63).unwrap_or(0)],
                ));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn review_rob_001_abandonment_before_the_first_write_prevents_emission() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (mut writer, mut reader) = tokio::io::duplex(1);
        writer.write_all(b"x").await.unwrap();
        let wanted = AtomicBool::new(true);
        let mut pong = None;
        {
            let send = binary_if(&mut writer, &mut pong, b"PUBLISH", || {
                wanted.load(Ordering::SeqCst)
            });
            tokio::pin!(send);
            let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
            assert!(std::future::Future::poll(send.as_mut(), &mut cx).is_pending());
            wanted.store(false, Ordering::SeqCst);
            let mut first = [0];
            reader.read_exact(&mut first).await.unwrap();
            assert_eq!(first, [b'x']);
            assert!(!send.await.unwrap());
        }
        drop(writer);
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest).await.unwrap();
        assert!(rest.is_empty());
    }

    #[tokio::test]
    async fn review_rob_001_a_started_frame_finishes_after_abandonment() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (mut writer, mut reader) = tokio::io::duplex(1);
        let wanted = AtomicBool::new(true);
        let mut pong = None;
        let send = binary_if(&mut writer, &mut pong, b"PUBLISH", || {
            wanted.load(Ordering::SeqCst)
        });
        tokio::pin!(send);
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        assert!(std::future::Future::poll(send.as_mut(), &mut cx).is_pending());
        wanted.store(false, Ordering::SeqCst);
        let mut frame = [0; 13];
        let (emitted, received) = tokio::time::timeout(Duration::from_secs(2), async {
            tokio::join!(send, reader.read_exact(&mut frame))
        })
        .await
        .unwrap();
        assert!(emitted.unwrap());
        received.unwrap();
        assert_eq!(frame[0], 0x82);
    }

    #[tokio::test]
    async fn review_rob_001_abandonment_during_a_blocked_pong_prevents_binary_emission() {
        use std::sync::atomic::{AtomicBool, Ordering};
        for abandon in [false, true] {
            let (mut writer, mut reader) = tokio::io::duplex(1);
            let wanted = Arc::new(AtomicBool::new(true));
            let permit = Arc::clone(&wanted);
            let task = tokio::spawn(async move {
                binary_if(&mut writer, &mut Some(b"ping".to_vec()), b"PUBLISH", || {
                    permit.load(Ordering::SeqCst)
                })
                .await
                .unwrap()
            });
            let mut first = [0];
            reader.read_exact(&mut first).await.unwrap();
            assert_eq!(
                first,
                [0x8a],
                "pong has started, its remaining bytes are blocked"
            );
            if abandon {
                wanted.store(false, Ordering::SeqCst);
            }
            let mut rest = Vec::new();
            tokio::time::timeout(Duration::from_secs(2), reader.read_to_end(&mut rest))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(task.await.unwrap(), !abandon);
            // Pong = 2 header bytes, 4 mask bytes, 4 payload bytes.
            assert_eq!(rest.len(), if abandon { 9 } else { 22 });
            if !abandon {
                assert_eq!(rest[9], 0x82, "one binary frame follows the pong");
            }
        }
    }

    #[tokio::test]
    async fn sonos_announce_text_frame_preserves_payload() {
        let (mut writer, mut reader) = tokio::io::duplex(256);
        assert!(
            send_frame_if(&mut writer, 0x1, b"fixture", || true)
                .await
                .unwrap()
        );
        drop(writer);
        let mut frame = Vec::new();
        reader.read_to_end(&mut frame).await.unwrap();
        assert_eq!(frame[0], 0x81);
        assert_eq!(frame[1], 0x87);
        let payload: Vec<_> = frame[6..]
            .iter()
            .enumerate()
            .map(|(i, b)| b ^ frame[2 + i % 4])
            .collect();
        assert_eq!(payload, b"fixture");
    }
    #[tokio::test]
    async fn sonos_announce_pending_text_refuses_after_revocation_or_deadline() {
        use std::sync::atomic::{AtomicBool, Ordering};
        for deadline in [false, true] {
            let (mut writer, mut reader) = tokio::io::duplex(1);
            writer.write_all(b"x").await.unwrap();
            let live = AtomicBool::new(true);
            let expired = AtomicBool::new(false);
            {
                let send = send_frame_if(&mut writer, 0x1, b"fixture", || {
                    live.load(Ordering::Acquire) && !expired.load(Ordering::Acquire)
                });
                tokio::pin!(send);
                let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
                assert!(std::future::Future::poll(send.as_mut(), &mut cx).is_pending());
                if deadline {
                    expired.store(true, Ordering::Release);
                } else {
                    live.store(false, Ordering::Release);
                }
                let mut first = [0];
                reader.read_exact(&mut first).await.unwrap();
                assert_eq!(&first, b"x");
                assert!(!send.await.unwrap());
            }
            drop(writer);
            let mut rest = Vec::new();
            reader.read_to_end(&mut rest).await.unwrap();
            assert!(rest.is_empty());
        }
    }
    #[tokio::test]
    async fn sonos_announce_started_text_finishes_once_after_departure() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (mut writer, mut reader) = tokio::io::duplex(1);
        let live = AtomicBool::new(true);
        let send = send_frame_if(&mut writer, 0x1, b"fixture", || {
            live.load(Ordering::Acquire)
        });
        tokio::pin!(send);
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        assert!(std::future::Future::poll(send.as_mut(), &mut cx).is_pending());
        live.store(false, Ordering::Release);
        let mut frame = [0; 13];
        let (result, read) = tokio::time::timeout(Duration::from_secs(1), async {
            tokio::join!(send, reader.read_exact(&mut frame))
        })
        .await
        .unwrap();
        assert!(result.unwrap());
        read.unwrap();
        assert_eq!(frame[0], 0x81);
        let payload: Vec<_> = frame[6..]
            .iter()
            .enumerate()
            .map(|(i, b)| b ^ frame[2 + i % 4])
            .collect();
        assert_eq!(payload, b"fixture");
    }

    #[tokio::test(start_paused = true)]
    async fn a_message_cut_by_a_timeout_between_two_fragments_is_not_lost() {
        let (stream, mut server) = tokio::io::duplex(64);
        let mut ws = WebSocket {
            stream,
            buf: Vec::new(),
            partial: Vec::new(),
            pong: None,
        };
        let limit = Duration::from_secs(60);
        // Text, not final: "hel", then a silence longer than the limit.
        server
            .write_all(&[0x01, 3, b'h', b'e', b'l'])
            .await
            .unwrap();
        let quiet = ws.recv_text(limit).await.unwrap_err();
        assert!(quiet.to_string().contains("in time"), "{quiet}");
        // Continuation, final: "lo", then another message, whole.
        server
            .write_all(&[0x80, 2, b'l', b'o', 0x81, 2, b'o', b'k'])
            .await
            .unwrap();
        assert_eq!(ws.recv_text(limit).await.unwrap(), "hello");
        assert_eq!(ws.recv_text(limit).await.unwrap(), "ok");
    }

    #[test]
    fn base64_matches_the_rfc_examples() {
        // RFC 4648 § 10.
        for (plain, encoded) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(plain.as_bytes()), encoded);
        }
        // RFC 6455 § 1.3: the handshake example.
        let accept = base64(
            digest(
                &SHA1_FOR_LEGACY_USE_ONLY,
                format!("dGhlIHNhbXBsZSBub25jZQ=={GUID}").as_bytes(),
            )
            .as_ref(),
        );
        assert_eq!(accept, "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    }
}
