//! Outgoing witness, not another HTTP codec. Hyper alone encodes/parses HTTP.
use super::{Control, Ordering, PoisonError};
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Instant;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

#[derive(Default)]
pub(super) struct Frame {
    pub(super) expected_body: Option<usize>,
    header_end: bool,
    matched: usize,
    body_accepted: usize,
    invalid: bool,
    pub(super) full_at: Option<Instant>,
}
impl Frame {
    fn accept(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            if self.header_end {
                self.body_accepted = self.body_accepted.saturating_add(1);
            } else {
                const END: [u8; 4] = *b"\r\n\r\n";
                self.matched = if byte == END[self.matched] {
                    self.matched + 1
                } else {
                    usize::from(byte == b'\r')
                };
                if self.matched == END.len() {
                    self.header_end = true;
                    self.matched = 0;
                }
            }
        }
        if self.expected_body.is_some_and(|n| self.body_accepted > n) {
            self.invalid = true;
        }
    }
    fn complete(&self) -> bool {
        self.header_end && !self.invalid && self.expected_body == Some(self.body_accepted)
    }
}
/// Raw native channel BELOW TLS. Reads causing ciphertext writes use this gate.
pub(super) struct Native<T> {
    pub(super) inner: T,
    pub(super) control: Arc<Control>,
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
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        if let Err(error) = self.control.before_native() {
            return Poll::Ready(Err(error));
        }
        Pin::new(&mut self.inner).poll_write(cx, bytes)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if let Err(error) = self.control.before_native() {
            return Poll::Ready(Err(error));
        }
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
/// ABOVE TLS, immediately under Hyper: only accepted plaintext is observed.
/// A successful flush proves all corresponding TLS ciphertext is drained.
pub(super) struct Plain<T> {
    pub(super) inner: T,
    pub(super) control: Arc<Control>,
}
impl<T: AsyncRead + Unpin> AsyncRead for Plain<T> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}
impl<T: AsyncWrite + Unpin> AsyncWrite for Plain<T> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        if bytes.is_empty() {
            return Poll::Ready(Ok(0));
        }
        let control = Arc::clone(&this.control);
        let mut frame = control.frame.lock().unwrap_or_else(PoisonError::into_inner);
        if control.retired.load(Ordering::Acquire) || control.flushed.load(Ordering::Acquire) {
            return Poll::Ready(Err(io::Error::from(io::ErrorKind::PermissionDenied)));
        }
        let result = Pin::new(&mut this.inner).poll_write(cx, bytes);
        if let Poll::Ready(Ok(count)) = result {
            frame.accept(&bytes[..count]);
        }
        result
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let control = Arc::clone(&this.control);
        // Native::before_native never locks this mutex; no TLS reentrant deadlock.
        let mut frame = control.frame.lock().unwrap_or_else(PoisonError::into_inner);
        if control.retired.load(Ordering::Acquire) {
            return Poll::Ready(Err(io::Error::from(io::ErrorKind::PermissionDenied)));
        }
        let result = Pin::new(&mut this.inner).poll_flush(cx);
        let at = Instant::now();
        if matches!(&result, Poll::Ready(Ok(())))
            && frame.complete()
            && control.native_entered.load(Ordering::Acquire)
            && at < control.send_by
        {
            frame.full_at.get_or_insert(at);
            control.flushed.store(true, Ordering::Release);
        }
        result
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
