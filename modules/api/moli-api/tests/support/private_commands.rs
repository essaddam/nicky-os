//! Real REST/MCP/SSE and backup code, with an isolated credential receiver.
use super::*;
use moli_core::{Action, JournalEntry, Origin, Outcome};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<String>>);

struct Fields<'a>(&'a mut String);

impl tracing::field::Visit for Fields<'_> {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        use std::fmt::Write as _;
        let _ = writeln!(self.0, "{field}: {value:?}");
    }
}

impl tracing::Subscriber for Capture {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, attributes: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        use std::sync::atomic::AtomicU64;
        static NEXT: AtomicU64 = AtomicU64::new(1);
        attributes.record(&mut Fields(&mut self.0.lock().unwrap()));
        tracing::span::Id::from_u64(NEXT.fetch_add(1, Ordering::Relaxed))
    }
    fn record(&self, _: &tracing::span::Id, values: &tracing::span::Record<'_>) {
        values.record(&mut Fields(&mut self.0.lock().unwrap()));
    }
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        event.record(&mut Fields(&mut self.0.lock().unwrap()));
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

struct Server {
    address: String,
    hub: Hub,
    pin: String,
    inputs: Arc<Mutex<Vec<Value>>>,
    fail: Arc<AtomicBool>,
    task: tokio::task::JoinHandle<()>,
}

#[path = "../../../../../apps/server/moli-os/src/backup.rs"]
mod backup_code;

const MARKER: &str = "fixture-private-alexa-marker";

struct Receiver {
    inputs: Arc<Mutex<Vec<Value>>>,
    fail: Arc<AtomicBool>,
}

impl Driver for Receiver {
    fn kind(&self) -> &'static str {
        "alexa"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            ctx.upsert_device(Device {
                id: ctx.device_id("account"),
                instance: ctx.instance().clone(),
                native_name: "Fixture".into(),
                manufacturer: None,
                model: None,
                description: None,
                native_room: Some("fixture-protected".into()),
                members: Vec::new(),
                points: vec![PointSpec {
                    key: "sign_in".into(),
                    label: "Fixture".into(),
                    kind: Kind::Text,
                    access: Access {
                        read: true,
                        write: true,
                    },
                    unit: None,
                    semantic: Semantic::Config,
                }],
            });
            ctx.ready();
            while let Some(command) = ctx.next_command().await {
                self.inputs.lock().unwrap().push(command.value.clone());
                if self.fail.load(Ordering::SeqCst) {
                    command.reply(Err(format!("fixture transport refused {MARKER}")));
                } else {
                    command.reply(Ok(()));
                }
            }
            Ok(())
        })
    }
}

fn callback() -> String {
    format!(
        "https://www.amazon.com/ap/maplanding?openid.oa2.authorization_code={}",
        MARKER.replace('-', "%2D")
    )
}

fn private(text: &str) {
    assert!(
        !text.contains(MARKER),
        "decoded credential in a public sink"
    );
    assert!(
        !text.contains(&MARKER.replace('-', "%2D")),
        "encoded credential in a public sink"
    );
}

async fn setup(path: &std::path::Path) -> Server {
    let mut options = HubOptions {
        journal_path: Some(path.join("journal.jsonl")),
        ..HubOptions::default()
    };
    options.guard.protected_rooms = vec!["fixture-protected".into()];
    let hub = Hub::new(options).unwrap();
    let inputs = Arc::new(Mutex::new(Vec::new()));
    let fail = Arc::new(AtomicBool::new(false));
    let task = spawn_driver(
        &hub,
        InstanceId::from("fixture"),
        Arc::new(Receiver {
            inputs: Arc::clone(&inputs),
            fail: Arc::clone(&fail),
        }),
        CancellationToken::new(),
    );
    for _ in 0..200 {
        if hub.stats().drivers_running == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(hub.stats().drivers_running, 1);
    let address = serve(
        &hub,
        &moli_api::Options {
            ui_pin: Some(moli_api::UiPin::new("482915")),
            ..moli_api::Options::default()
        },
    )
    .await;
    let pin = format!(
        "{}x-moli-origin: ui\r\n",
        pin_session(&address, "482915").await
    );
    Server {
        address,
        hub,
        pin,
        inputs,
        fail,
        task,
    }
}

async fn views(address: &str, pin: &str) {
    for route in ["/api/journal", "/api/approvals", "/api/devices"] {
        let (status, body) = request_with(address, "GET", route, None, pin).await;
        assert_eq!(status, 200);
        private(&body);
    }
    let call = rpc(
        3,
        "tools/call",
        &json!({"name":"get_journal","arguments":{"limit":20}}),
    );
    let (status, body) = request_with(address, "POST", "/mcp", Some(&call), pin).await;
    assert_eq!(status, 200);
    private(&body);
}

async fn journal_event(stream: &mut Live) {
    for _ in 0..20 {
        let (_, event) = stream.next().await;
        private(&event.to_string());
        if event.get("entry").is_some() {
            return;
        }
    }
    panic!("no journal event");
}

#[tokio::test]
async fn private_sign_in_success_error_and_backup_are_safe_over_real_surfaces() {
    let capture = Capture::default();
    let _dispatch = tracing::subscriber::set_default(capture.clone());
    let root = tempfile::tempdir().unwrap();
    let Server {
        address,
        hub: _hub,
        pin,
        inputs,
        fail,
        task,
    } = setup(root.path()).await;
    let (status, mut stream) = live(&address, "/api/events", &pin).await;
    assert_eq!(status, 200);
    private(&stream.next().await.1.to_string());
    let input = format!(" \t{} \n", callback());
    let command = json!({"point":"fixture:account/sign_in","value":input});
    let (status, body) = request_with(&address, "POST", "/api/command", Some(&command), &pin).await;
    assert_eq!(status, 200);
    private(&body);
    assert_eq!(inputs.lock().unwrap()[0], Value::from(input.as_str()));
    journal_event(&mut stream).await;
    views(&address, &pin).await;
    fail.store(true, Ordering::SeqCst);
    let (status, body) = request_with(&address, "POST", "/api/command", Some(&command), &pin).await;
    assert!(status >= 400, "a real failure was hidden");
    assert!(body.contains("fixture transport refused"));
    private(&body);
    assert_eq!(inputs.lock().unwrap()[1], Value::from(input.as_str()));
    journal_event(&mut stream).await;
    views(&address, &pin).await;
    let journal = root.path().join("journal.jsonl");
    for _ in 0..200 {
        if std::fs::read_to_string(&journal)
            .unwrap_or_default()
            .lines()
            .count()
            >= 2
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let archive = root.path().join("archive");
    backup_code::backup(root.path(), &archive).unwrap();
    let archived = std::fs::read_to_string(archive.join("journal.jsonl")).unwrap();
    assert!(!archived.is_empty());
    private(&archived);
    private(&capture.0.lock().unwrap());
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn private_sign_in_approval_hides_the_value_but_resumes_the_exact_private_request() {
    let capture = Capture::default();
    let _dispatch = tracing::subscriber::set_default(capture.clone());
    let root = tempfile::tempdir().unwrap();
    let Server {
        address,
        hub,
        pin,
        inputs,
        fail: _fail,
        task,
    } = setup(root.path()).await;
    let (_, mut stream) = live(&address, "/api/events", &pin).await;
    stream.next().await;
    let point = "fixture:account/sign_in";
    let command = json!({"point":point,"value":callback()});
    let (status, body) = request(&address, "POST", "/api/command", Some(&command)).await;
    assert_eq!(status, 202);
    private(&body);
    assert!(inputs.lock().unwrap().is_empty());
    private(&serde_json::to_string(&hub.approvals()).unwrap());
    private(&serde_json::to_string(&hub.snapshot()).unwrap());
    journal_event(&mut stream).await;
    views(&address, &pin).await;
    let id = hub.approvals()[0].id;
    let (status, body) = request_with(
        &address,
        "POST",
        &format!("/api/approvals/{id}"),
        Some(&json!({"point":point,"approve":true})),
        &pin,
    )
    .await;
    assert_eq!(status, 200);
    private(&body);
    assert_eq!(
        inputs.lock().unwrap().as_slice(),
        &[Value::from(callback().as_str())]
    );
    journal_event(&mut stream).await;
    views(&address, &pin).await;
    assert!(hub.approvals().is_empty());
    private(&capture.0.lock().unwrap());
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn private_legacy_journal_is_safe_to_read_without_rewriting_the_original_file() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("journal.jsonl");
    let row = JournalEntry {
        id: 1,
        ts: 1,
        origin: Origin::Ui,
        actor: None,
        action: Action::Command {
            point: "fixture:account/sign_in".into(),
            value: Value::from(format!(" \t{} \n", callback()).as_str()),
        },
        outcome: Outcome::Err(format!("fixture transport refused {MARKER}")),
        duration_ms: 1,
        correlation: None,
    };
    let bytes = serde_json::to_string(&row).unwrap() + "\n";
    std::fs::write(&path, &bytes).unwrap();
    let hub = Hub::new(HubOptions {
        journal_path: Some(path.clone()),
        ..HubOptions::default()
    })
    .unwrap();
    let address = serve(&hub, &moli_api::Options::default()).await;
    let (status, body) = request(&address, "GET", "/api/journal", None).await;
    assert_eq!(status, 200);
    private(&body);
    assert_eq!(
        std::fs::read_to_string(path).unwrap(),
        bytes,
        "legacy cleanup was run implicitly"
    );
}

#[test]
#[ignore = "explicit native maintenance check requires Python 3; no Python in the Linux dev image"]
fn private_legacy_source_repair_then_real_backup_and_restore_preserve_integrity() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("source");
    std::fs::create_dir(&data).unwrap();
    let row = JournalEntry {
        id: 1,
        ts: 1,
        origin: Origin::Ui,
        actor: None,
        action: Action::Command {
            point: "fixture:account/sign_in".into(),
            value: Value::from(callback().as_str()),
        },
        outcome: Outcome::Err(format!("fixture transport refused {MARKER}")),
        duration_ms: 1,
        correlation: None,
    };
    let bytes = serde_json::to_string(&row).unwrap() + "\n";
    for name in ["journal.jsonl", "journal.jsonl.1"] {
        std::fs::write(data.join(name), &bytes).unwrap();
    }
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/alexa/tools/repair_journal.py");
    let repaired = std::process::Command::new("python3")
        .arg(&script)
        .arg(&data)
        .args(["--apply", "--instance-stopped"])
        .output()
        .unwrap();
    assert!(repaired.status.success());
    private(&String::from_utf8(repaired.stdout).unwrap());
    let archive = root.path().join("archive");
    backup_code::backup(&data, &archive).unwrap();
    let restored = root.path().join("restored");
    backup_code::restore(&restored, &archive, false).unwrap();
    for name in ["journal.jsonl", "journal.jsonl.1"] {
        private(&std::fs::read_to_string(archive.join(name)).unwrap());
        private(&std::fs::read_to_string(restored.join(name)).unwrap());
    }
    let before = std::fs::read(archive.join("manifest.json")).unwrap();
    let refused = std::process::Command::new("python3")
        .arg(script)
        .arg(&archive)
        .args(["--apply", "--instance-stopped"])
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert_eq!(
        std::fs::read(archive.join("manifest.json")).unwrap(),
        before
    );
}
