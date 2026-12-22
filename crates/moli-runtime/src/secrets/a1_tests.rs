//! First A1 slice: real vault mutations across caller abandonment.
//! The gate pauses the real commit before file mutation; it never stores tokens.

use std::fmt::Write as _;
use std::future::{Future, poll_fn};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::task::Poll;
use std::time::Duration;

use ring::rand::{SecureRandom as _, SystemRandom};
use tokio::sync::Notify;

use super::{MasterKey, SecretStore, parse_master_key};

#[derive(Debug, Default)]
pub(super) struct WriteGate {
    entered: AtomicUsize,
    released: AtomicBool,
    wake: Notify,
}

impl WriteGate {
    pub(super) async fn pause(&self) {
        self.entered.fetch_add(1, Ordering::SeqCst);
        while !self.released.load(Ordering::SeqCst) {
            self.wake.notified().await;
        }
    }

    fn release(&self) {
        self.released.store(true, Ordering::SeqCst);
        self.wake.notify_one();
    }
}

struct ReleaseOnDrop(Arc<WriteGate>);

impl Drop for ReleaseOnDrop {
    fn drop(&mut self) {
        self.0.release();
    }
}

struct Vault {
    root: PathBuf,
    path: PathBuf,
    key: [u8; 32],
}

impl Vault {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("moli-a1-{}", generated()));
        std::fs::create_dir(&root).unwrap();
        let key = MasterKey::generate().unwrap();
        Self {
            path: root.join("secrets.enc"),
            root,
            key: parse_master_key(&key.0).unwrap(),
        }
    }

    fn open(&self) -> SecretStore {
        SecretStore::open(self.path.clone(), &self.key).unwrap()
    }

    fn persisted(&self, name: &str, expected: &str) -> bool {
        self.open().get(name).as_deref() == Some(expected)
    }
}

impl Drop for Vault {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn generated() -> String {
    let mut bytes = [0; 32];
    SystemRandom::new().fill(&mut bytes).unwrap();
    let mut text = String::with_capacity(64);
    for byte in bytes {
        write!(text, "{byte:02x}").unwrap();
    }
    text
}

async fn poll_once(future: std::pin::Pin<&mut impl Future>) {
    let mut future = future;
    poll_fn(|cx| {
        assert!(future.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
}

async fn observed(check: impl Fn() -> bool) -> Result<(), tokio::time::error::Elapsed> {
    tokio::time::timeout(Duration::from_secs(2), async {
        while !check() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
}

fn gated(store: &SecretStore) -> (Arc<WriteGate>, ReleaseOnDrop) {
    let gate = Arc::new(WriteGate::default());
    *store.write_gate.lock().unwrap() = Some(gate.clone());
    (gate.clone(), ReleaseOnDrop(gate))
}

#[tokio::test]
async fn a1_live_request_commits_after_gate_release() {
    let vault = Vault::new();
    let store = vault.open();
    let (gate, _release) = gated(&store);
    let value = generated();
    let mut request = Box::pin(store.set("weather/first", &value));
    poll_once(request.as_mut()).await;
    observed(|| gate.entered.load(Ordering::SeqCst) == 1)
        .await
        .expect("A1_SETUP_INCOMPLETE: gate entry not observed");
    assert!(store.get("weather/first").is_none());
    assert!(!vault.path.exists());

    gate.release();
    request.await.unwrap();
    assert!(vault.persisted("weather/first", &value));
}

#[tokio::test]
async fn a1_abandoned_request_keeps_accepted_write_owned() {
    let vault = Vault::new();
    let store = vault.open();
    let (gate, _release) = gated(&store);
    let value = generated();
    let mut request = Box::pin(store.set("weather/first", &value));
    poll_once(request.as_mut()).await;
    observed(|| gate.entered.load(Ordering::SeqCst) == 1)
        .await
        .expect("A1_SETUP_INCOMPLETE: gate entry not observed");
    drop(request);

    gate.release();
    // A successful follow-up on the same owner is a FIFO barrier, not a disk
    // latency assumption. An outer timeout is incomplete, never a lost write.
    let barrier = generated();
    store
        .set("weather/barrier", &barrier)
        .await
        .expect("A1_SETUP_INCOMPLETE: barrier mutation failed");
    assert!(
        vault.persisted("weather/barrier", &barrier),
        "A1_SETUP_INCOMPLETE: successful barrier not found in reopened vault"
    );
    assert!(
        vault.persisted("weather/first", &value),
        "an accepted write must remain owned after the caller disappears"
    );
}

#[tokio::test]
async fn a1_followup_cannot_overtake_an_abandoned_write() {
    let vault = Vault::new();
    let store = vault.open();
    let (gate, _release) = gated(&store);
    let first = generated();
    let second = generated();
    let mut request = Box::pin(store.set("weather/first", &first));
    poll_once(request.as_mut()).await;
    observed(|| gate.entered.load(Ordering::SeqCst) == 1)
        .await
        .expect("A1_SETUP_INCOMPLETE: gate entry not observed");
    drop(request);

    let mut followup = Box::pin(store.set("weather/second", &second));
    poll_once(followup.as_mut()).await;
    // On the baseline this explicit poll enters the gate synchronously.
    // The OS-worker adaptation needs a cfg(test) admission/frontier ack here;
    // these yields alone must never serve as that acknowledgement.
    for _ in 0..100 {
        tokio::task::yield_now().await;
    }
    assert_eq!(
        gate.entered.load(Ordering::SeqCst),
        1,
        "a second mutation must not enter while the accepted first write is held"
    );

    gate.release();
    followup.await.unwrap();
    assert!(vault.persisted("weather/first", &first));
    assert!(vault.persisted("weather/second", &second));
}
