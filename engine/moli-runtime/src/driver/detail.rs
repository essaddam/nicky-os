//! Error text kept by a facade command (admission model v6.2, § 7.3).
//!
//! The facade retains at most `limit` bytes of text per prepared command. A
//! longer text is redacted first (private command points), cut on a UTF-8
//! boundary with a translated marker, and the full redacted text goes to the
//! core log in slices whose escaped length fits `limit`: after the result was
//! sent, outside any facade lock, from the driver's task (M7 conditions).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use moli_core::{PointId, Value, ValueError};

use crate::CommandError;

/// Dedicated literal target: `RUST_LOG=error,moli_facade_detail=warn` keeps
/// the slices under a strict filter without reviving other driver events.
pub(crate) const TARGET: &str = "moli_facade_detail";
/// Wire command nonces are 32 hexadecimal characters (`wire::nonce`).
pub(crate) const MAX_NONCE: usize = 32;
/// C, a conservative bound of one slice's line around its quoted text:
/// timestamp, level, colours and the fields below (module id ≤ 64 ASCII
/// bytes, nonce 32, three counters ≤ 20 digits each). Computed, not
/// measured: no span is entered around driver tasks today; a span added
/// later would add its context to every line and must be counted here.
/// It also bounds the owner's choice of r: r ≤ PIPE_BUF − 2 − C.
pub(crate) const LINE_OVERHEAD: usize = 512;
/// POSIX atomic write size on Linux: a slice line of at most this many bytes
/// reaches the shared stderr in one piece (#179).
pub(crate) const PIPE_BUF: usize = 4_096;
// r + 2 + C ≤ PIPE_BUF: every slice line is one atomic write on stderr.
const _: () = assert!(crate::mqtt::legacy::DETAIL_RESERVE + 2 + LINE_OVERHEAD <= PIPE_BUF);

/// The wire nonce of the command, stored inline: never a client identifier.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Nonce {
    bytes: [u8; MAX_NONCE],
    len: u8,
}

impl Nonce {
    pub(crate) fn new(id: &str) -> Option<Self> {
        if id.is_empty() || id.len() > MAX_NONCE || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        let mut bytes = [0; MAX_NONCE];
        bytes[..id.len()].copy_from_slice(id.as_bytes());
        Some(Self {
            bytes,
            len: u8::try_from(id.len()).ok()?,
        })
    }
    pub(crate) fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).unwrap_or_default()
    }
}

/// What the frontier needs to bound one facade command's error text.
#[derive(Debug)]
pub(crate) struct Detail {
    pub(crate) limit: usize,
    pub(crate) command: Nonce,
    pub(crate) module: Arc<str>,
    /// N3 `facade_detail_truncated`: the source's count of cut texts,
    /// incremented at the cut, without `tracing` (P2).
    pub(crate) truncated: Arc<AtomicU64>,
}
impl Detail {
    pub(crate) fn count_cut(&self) {
        self.truncated.fetch_add(1, Ordering::Relaxed);
    }
}

/// The text a variant carries: the only ones a driver can make arbitrarily long.
fn text_mut(error: &mut CommandError) -> Option<&mut String> {
    match error {
        CommandError::Driver(text)
        | CommandError::NeedsApproval { reason: text, .. }
        | CommandError::Invalid(ValueError::NotAllowed(text)) => Some(text),
        _ => None,
    }
}

/// The translated marker closing a cut text; `size` is the full text's
/// length after redaction, `command` the wire nonce.
pub(crate) fn marker(size: usize, command: &str) -> String {
    moli_i18n::trf(
        "modules.detail_truncated",
        &[("size", &size), ("command", &command)],
    )
}

/// Bounds the retained text to `detail.limit` bytes of capacity. Returns the
/// full redacted text when it had to be cut, for [`journal`] once the result
/// has been sent. The nominal path is one capacity comparison.
pub(crate) fn bound(
    error: &mut CommandError,
    detail: &Detail,
    point: &PointId,
    value: &Value,
) -> Option<String> {
    let text = text_mut(error)?;
    if text.capacity() <= detail.limit {
        return None;
    }
    if text.len() > detail.limit && moli_core::privacy::private_command_point(point.as_str()) {
        // Before any cut: a token split by the cut would no longer match.
        moli_core::privacy::redact_command_error(point.as_str(), value, text);
    }
    if text.len() <= detail.limit {
        text.shrink_to_fit();
        return None;
    }
    let marker = marker(text.len(), detail.command.as_str());
    let mut kept = String::with_capacity(detail.limit);
    kept.push_str(&text[..floor(text, detail.limit.saturating_sub(marker.len()))]);
    // The enumeration test proves the marker fits; never exceed the limit anyway.
    kept.push_str(&marker[..floor(&marker, detail.limit - kept.len())]);
    Some(std::mem::replace(text, kept))
}

fn floor(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// Consecutive slices of `text` whose `Debug` rendering, quotes excluded, is
/// at most `limit` bytes (each slice holds at least one character).
pub(crate) fn slices(text: &str, limit: usize) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let (mut used, mut end) = (0, 0);
        for (at, c) in rest.char_indices() {
            // A char's own escape is never shorter than its escape inside a
            // str; escapes are ASCII, an unescaped char keeps its UTF-8 width.
            let escape = c.escape_debug().len();
            let width = if escape == 1 { c.len_utf8() } else { escape };
            if end > 0 && used + width > limit {
                break;
            }
            used += width;
            end = at + c.len_utf8();
        }
        let (slice, tail) = rest.split_at(end);
        rest = tail;
        Some(slice)
    })
}

/// Writes the full redacted text to the core log, slice by slice. The text
/// is a plain `&str` field: the formatter escapes it, a driver cannot forge
/// log lines.
pub(crate) fn journal(full: &str, detail: &Detail) {
    let parts = slices(full, detail.limit).count();
    for (index, text) in slices(full, detail.limit).enumerate() {
        tracing::warn!(
            target: TARGET,
            code = "facade_detail_truncated",
            module = &*detail.module,
            command = detail.command.as_str(),
            part = index + 1,
            parts,
            size = full.len(),
            text
        );
    }
}

#[cfg(test)]
#[path = "detail_tests.rs"]
mod tests;
