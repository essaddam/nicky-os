//! § 7.3 of the admission model: bounded error text of a facade command.
use super::*;
use crate::driver::{Claim, CommandMetadata, CommandRequest, CommandResponse, NativeIssue};
use crate::mqtt::legacy::DETAIL_RESERVE;
use moli_core::{Device, Origin};
use std::sync::Mutex;
use std::sync::atomic::AtomicU8;
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

const NONCE: &str = "0123456789abcdef0123456789abcdef";
const TOKEN: &str = "SECRET-sign-in-token-9f8e7d6c5b4a";

fn detail(limit: usize) -> Detail {
    Detail {
        limit,
        command: Nonce::new(NONCE).unwrap(),
        module: Arc::from("fixture"),
        truncated: Arc::default(),
    }
}

/// N3: how many texts this issue's source saw cut.
fn cuts(issue: &NativeIssue) -> u64 {
    issue.detail.as_ref().map_or(0, |d| {
        d.truncated.load(std::sync::atomic::Ordering::Relaxed)
    })
}

fn variants(text: String) -> [CommandError; 3] {
    [
        CommandError::Driver(text.clone()),
        CommandError::NeedsApproval {
            id: 7,
            reason: text.clone(),
        },
        CommandError::Invalid(ValueError::NotAllowed(text)),
    ]
}

fn text(error: &CommandError) -> &str {
    match error {
        CommandError::Driver(t)
        | CommandError::NeedsApproval { reason: t, .. }
        | CommandError::Invalid(ValueError::NotAllowed(t)) => t,
        _ => panic!("no text"),
    }
}

fn capacity(error: &CommandError) -> usize {
    match error {
        CommandError::Driver(t)
        | CommandError::NeedsApproval { reason: t, .. }
        | CommandError::Invalid(ValueError::NotAllowed(t)) => t.capacity(),
        _ => 0,
    }
}

fn make(
    key: &str,
    value: Value,
    issue: Arc<NativeIssue>,
) -> (CommandRequest, oneshot::Receiver<Result<(), CommandError>>) {
    let (reply, answer) = oneshot::channel();
    let deadline = Instant::now() + Duration::from_secs(5);
    let request = CommandRequest {
        point: PointId::from(format!("fixture:device/{key}").as_str()),
        device: Arc::new(Device {
            id: "fixture:device".into(),
            instance: "fixture".into(),
            native_name: "Synthetic".into(),
            manufacturer: None,
            model: None,
            description: None,
            native_room: None,
            members: vec![],
            points: Vec::new(),
        }),
        key: key.into(),
        value,
        deadline,
        metadata: CommandMetadata {
            origin: Origin::Ui,
            actor: None,
            request_id: None,
            correlation: Some("client-correlation-never-in-the-marker".into()),
        },
        permit: None,
        reply: CommandResponse::tracked(reply, issue, deadline),
        claim: Arc::new(AtomicU8::new(Claim::TAKEN)),
    };
    (request, answer)
}

/// Records the facade detail events, how `text` was recorded, and whether
/// the result had already been sent when the first slice was written (B1).
#[derive(Default)]
struct Capture {
    events: Mutex<Vec<(String, bool)>>,
    answer: Mutex<Option<oneshot::Receiver<Result<(), CommandError>>>>,
    sent_first: Mutex<Option<Result<(), CommandError>>>,
}
struct Visitor<'a>(&'a mut Option<(String, bool)>);
impl tracing::field::Visit for Visitor<'_> {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        if field.name() == "text" {
            *self.0 = Some((value.to_owned(), true));
        }
    }
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "text" {
            *self.0 = Some((format!("{value:?}"), false));
        }
    }
}
struct Subscriber(Arc<Capture>);
impl tracing::Subscriber for Subscriber {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        if event.metadata().target() != TARGET {
            return;
        }
        let mut seen = None;
        event.record(&mut Visitor(&mut seen));
        let mut sent = self.0.sent_first.lock().unwrap();
        if sent.is_none()
            && let Some(answer) = self.0.answer.lock().unwrap().as_mut()
        {
            *sent = answer.try_recv().ok();
        }
        self.0
            .events
            .lock()
            .unwrap()
            .push(seen.expect("text field"));
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

#[test]
fn a_text_that_fits_passes_unchanged_and_a_loose_capacity_is_shrunk() {
    let point = PointId::from("fixture:device/on");
    let mut fits = CommandError::Driver("short".into());
    assert!(bound(&mut fits, &detail(64), &point, &Value::Null).is_none());
    assert_eq!(fits, CommandError::Driver("short".into()));
    let mut loose = String::with_capacity(4_096);
    loose.push_str("short but allocated large");
    let mut error = CommandError::Driver(loose);
    assert!(bound(&mut error, &detail(64), &point, &Value::Null).is_none());
    assert_eq!(text(&error), "short but allocated large");
    assert!(capacity(&error) <= 64);
}

#[test]
fn a_long_text_keeps_a_prefix_and_a_marker_within_the_limit() {
    let point = PointId::from("fixture:device/on");
    let original = "é".repeat(600); // 1 200 bytes, two-byte characters
    for mut error in variants(original.clone()) {
        let full = bound(&mut error, &detail(256), &point, &Value::Null).unwrap();
        assert_eq!(full, original);
        let kept = text(&error);
        assert!(capacity(&error) <= 256 && kept.len() <= 256);
        let marker = marker(original.len(), NONCE);
        assert!(kept.ends_with(&marker), "{kept}");
        assert!(original.starts_with(&kept[..kept.len() - marker.len()]));
        assert!(marker.contains("1200") && marker.contains(NONCE));
    }
    let mut approval = CommandError::NeedsApproval {
        id: 42,
        reason: original,
    };
    bound(&mut approval, &detail(256), &point, &Value::Null).unwrap();
    assert!(matches!(
        approval,
        CommandError::NeedsApproval { id: 42, .. }
    ));
}

#[test]
fn sign_in_tokens_are_redacted_in_every_variant_before_the_cut_and_in_every_slice() {
    let value = Value::Text(Arc::from(TOKEN));
    let limit = 256;
    // The cut falls somewhere in 0..limit: sweep the token across it.
    for cut_inside in (0..limit).step_by(9) {
        // The token straddles the cut and appears again further on.
        let original = format!(
            "{}{TOKEN}{}{TOKEN}",
            "a".repeat(cut_inside),
            "b".repeat(300)
        );
        for error in variants(original.clone()) {
            let capture = Arc::new(Capture::default());
            let issue = Arc::new(NativeIssue::bounded(detail(limit)));
            let (request, answer) = make("sign_in", value.clone(), issue.clone());
            *capture.answer.lock().unwrap() = Some(answer);
            tracing::subscriber::with_default(Subscriber(capture.clone()), || {
                request.reply_result(Err(error));
            });
            assert_eq!(cuts(&issue), 1);
            let sent = capture
                .sent_first
                .lock()
                .unwrap()
                .take()
                .expect("sent before the log");
            let kept = text(sent.as_ref().unwrap_err()).to_owned();
            for fragment in [TOKEN, &TOKEN[..12], &TOKEN[TOKEN.len() - 12..]] {
                assert!(!kept.contains(fragment), "{kept}");
            }
            let events = capture.events.lock().unwrap();
            assert!(!events.is_empty());
            let logged: String = events.iter().map(|(t, _)| t.as_str()).collect();
            assert!(!logged.contains(TOKEN) && !logged.contains(&TOKEN[..12]));
            // N is the size after redaction, never the secret's length.
            let redacted = original.replace(TOKEN, "[…]");
            assert_eq!(logged, redacted);
            assert!(kept.ends_with(&marker(redacted.len(), NONCE)), "{kept}");
        }
    }
}

#[test]
fn a_public_point_is_not_redacted_and_keeps_its_full_text_in_the_log() {
    let original = format!("{}{TOKEN}", "x".repeat(400));
    let issue = Arc::new(NativeIssue::bounded(detail(128)));
    let (request, answer) = make("on", Value::Text(Arc::from(TOKEN)), issue);
    let capture = Arc::new(Capture::default());
    *capture.answer.lock().unwrap() = Some(answer);
    tracing::subscriber::with_default(Subscriber(capture.clone()), || {
        request.reply(Err(original.clone()));
    });
    let logged: String = capture
        .events
        .lock()
        .unwrap()
        .iter()
        .map(|(t, _)| t.clone())
        .collect();
    assert_eq!(logged, original);
}

#[test]
fn slices_are_plain_str_fields_escaped_within_the_limit() {
    let limit = 32;
    let original = format!(
        "line\nforged\x1b[31m red \u{7f} {} é ok",
        "\u{1}".repeat(20)
    );
    let issue = Arc::new(NativeIssue::bounded(detail(limit)));
    let (request, answer) = make("on", Value::Null, issue);
    let capture = Arc::new(Capture::default());
    *capture.answer.lock().unwrap() = Some(answer);
    let long = format!("{original}{}", "z".repeat(200));
    tracing::subscriber::with_default(Subscriber(capture.clone()), || {
        request.reply(Err(long.clone()));
    });
    let events = capture.events.lock().unwrap();
    assert!(
        events.iter().all(|(_, plain)| *plain),
        "text must be a plain &str field"
    );
    let joined: String = events.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(joined, long);
    for (slice, _) in events.iter() {
        assert!(format!("{slice:?}").len() <= limit + 2, "{slice:?}");
        assert!(!format!("{slice:?}").contains('\x1b') && !format!("{slice:?}").contains('\n'));
    }
}

#[test]
fn plain_replies_and_short_texts_never_log() {
    let capture = Arc::new(Capture::default());
    let (reply, mut answer) = oneshot::channel();
    let (mut request, _) = make(
        "on",
        Value::Null,
        Arc::new(NativeIssue::bounded(detail(16))),
    );
    request.reply = CommandResponse::plain(reply);
    tracing::subscriber::with_default(Subscriber(capture.clone()), || {
        request.reply(Err("x".repeat(5_000)));
    });
    assert_eq!(text(&answer.try_recv().unwrap().unwrap_err()).len(), 5_000);
    let issue = Arc::new(NativeIssue::bounded(detail(64)));
    let (request, mut answer) = make("on", Value::Null, issue.clone());
    tracing::subscriber::with_default(Subscriber(capture.clone()), || {
        request.reply(Err("short".into()));
    });
    assert_eq!(
        answer.try_recv().unwrap(),
        Err(CommandError::Driver("short".into()))
    );
    assert_eq!(cuts(&issue), 0);
    assert!(capture.events.lock().unwrap().is_empty());
}

#[test]
fn the_marker_identifier_is_the_wire_nonce_stored_inline() {
    assert_eq!(Nonce::new(NONCE).unwrap().as_str(), NONCE);
    assert_eq!(Nonce::new("order").unwrap().as_str(), "order");
    for bad in ["", &format!("{NONCE}0"), "not a nonce", "é"] {
        assert!(Nonce::new(bad).is_none(), "{bad}");
    }
    assert_eq!(std::mem::size_of::<Nonce>(), MAX_NONCE + 1);
    let issue = Arc::new(NativeIssue::bounded(detail(128)));
    let (request, mut answer) = make("on", Value::Null, issue);
    tracing::subscriber::with_default(Subscriber(Arc::default()), || {
        request.reply(Err("y".repeat(1_000)));
    });
    let kept = text(&answer.try_recv().unwrap().unwrap_err()).to_owned();
    assert!(kept.contains(NONCE) && !kept.contains("client-correlation"));
}

/// P1: every runtime text that reaches a facade request, in every language,
/// and the longest marker fit the reserve: none is ever cut, none logs.
#[test]
fn every_runtime_text_and_the_longest_marker_fit_the_reserve() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shared/locales");
    // Kept by hand (NB4 of review 189a825a): the texts of `reply_issue`
    // (driver.rs), the order answers of `orders.rs` (`pilotes.ordres.*`,
    // not the `non_confirme` notification), and the literal reasons below.
    // `Refused` maps to `AccessDenied`, without text. A runtime text added to
    // a facade answer must be added here.
    let keys = [
        ("modules", "modules.simulation_error"),
        ("modules", "modules.not_sent_error"),
        ("modules", "modules.failed_error"),
        ("modules", "modules.held_error"),
        ("modules", "modules.uncertain_error"),
        ("pilotes", "pilotes.ordres.trop"),
        ("pilotes", "pilotes.ordres.sans_reponse"),
        ("pilotes", "pilotes.ordres.non_envoye"),
        ("pilotes", "pilotes.ordres.liaison_perdue"),
    ];
    let mut texts = vec![
        "expired".to_owned(),
        "driver stopped".to_owned(),
        "driver restarting".to_owned(),
    ];
    let mut languages = 0;
    for language in std::fs::read_dir(&root).unwrap().flatten() {
        languages += 1;
        let read = |area: &str| -> serde_json::Map<String, serde_json::Value> {
            let path = language.path().join(format!("{area}.json"));
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
        };
        let (modules, pilotes) = (read("modules"), read("pilotes"));
        for (area, key) in keys {
            let words = if area == "modules" {
                &modules
            } else {
                &pilotes
            };
            let text = words[key].as_str().unwrap();
            assert!(!text.contains('{'), "{key} must stay a constant text");
            texts.push(text.to_owned());
        }
        let template = modules["modules.detail_truncated"].as_str().unwrap();
        texts.push(
            template
                .replace("{size}", &u64::MAX.to_string())
                .replace("{command}", &"f".repeat(MAX_NONCE)),
        );
    }
    assert!(languages >= 2);
    let point = PointId::from("fixture:device/sign_in");
    for text in texts {
        assert!(
            text.len() <= DETAIL_RESERVE,
            "{} > {DETAIL_RESERVE}: {text}",
            text.len()
        );
        let mut error = CommandError::Driver(text.clone());
        assert!(bound(&mut error, &detail(DETAIL_RESERVE), &point, &Value::Null).is_none());
        assert_eq!(error, CommandError::Driver(text));
    }
}

#[test]
fn slices_cover_the_text_and_make_progress_on_wide_escapes() {
    let text = "\u{10ffff}\u{1}a".repeat(50);
    let parts: Vec<_> = slices(&text, 10).collect();
    assert_eq!(parts.concat(), text);
    assert!(parts.iter().all(|p| !p.is_empty()));
    assert_eq!(slices("", 10).count(), 0);
}

/// r + 2 + C ≤ PIPE_BUF: every slice line is one atomic write on stderr.
#[test]
fn a_slice_line_fits_one_atomic_pipe_write() {
    // DETAIL_RESERVE + 2 + LINE_OVERHEAD <= PIPE_BUF is a const assertion in detail.rs.
    let fields = r#"code="facade_detail_truncated" module="" command="" part= parts= size= text="#;
    let worst =
        64 + MAX_NONCE + 3 * 20 + fields.len() + "2026-11-22T06:02:11.360123Z  WARN \n".len();
    assert!(worst + 7 * 16 <= LINE_OVERHEAD, "{worst}");
}
