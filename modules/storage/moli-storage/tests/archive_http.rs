#[path = "archive_http/server.rs"]
mod server;
use moli_storage::{
    HotStore, Limits,
    archive::ArchiveClient,
    journal::{self, Journal},
};
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Directory(PathBuf);
impl Drop for Directory {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}
fn fixture() -> (Directory, Arc<HotStore>) {
    let dir = Directory(std::env::temp_dir().join(format!(
        "moli-archive-client-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )));
    let hot = HotStore::open(&dir.0.join("moli.db"), "UTC", Limits::default()).unwrap();
    {
        let writer = hot.writer();
        let mut conn = writer.lock().unwrap();
        let tx = conn.transaction().unwrap();
        tx.execute(
            "INSERT INTO catalog(id,point,family) VALUES(1,'fixture:sensor/state','states')",
            (),
        )
        .unwrap();
        for at in 1..=2 {
            let seq = journal::next_sequence(&tx).unwrap();
            let key = moli_storage::sample_id(1, u64::try_from(at).unwrap()).unwrap();
            tx.execute("INSERT INTO samples(id,point_id,ts,seq,kind,num,txt) VALUES(?1,1,?2,?2,'b',1,NULL)",(key,seq)).unwrap();
            journal::append_sample(
                &tx,
                seq,
                key,
                journal::Sample {
                    point: "fixture:sensor/state",
                    ts: u64::try_from(at).unwrap(),
                    kind: "b",
                    num: Some(1.0),
                    txt: None,
                },
            )
            .unwrap();
        }
        tx.commit().unwrap();
    }
    (dir, hot)
}
#[tokio::test]
async fn a_lost_acknowledgement_resumes_from_status_without_resending_the_received_range() {
    let (_dir, hot) = fixture();
    let server = server::Server::start().await;
    server.state.lock().unwrap().lose = true;
    let mut client = ArchiveClient::new(hot.clone(), &server.url, &"x".repeat(32)).unwrap();
    assert!(client.sync_once().await.is_err());
    assert_eq!(
        server.state.lock().unwrap().status.durable_upto,
        2,
        "the fixture must really have received the first batch before losing its reply"
    );
    let result = client.sync_once().await.unwrap();
    assert_eq!(result.sent, 0);
    assert_eq!(result.status.durable_upto, 2);
    assert_eq!(server.state.lock().unwrap().posts, 1);
    assert!(
        Journal::new(hot).stats().unwrap().pending_bytes > 0,
        "received is not published"
    );
}
#[tokio::test]
async fn a_conflict_requires_a_fresh_status_without_inventing_an_acknowledgement() {
    let (_dir, hot) = fixture();
    let server = server::Server::start().await;
    server.state.lock().unwrap().conflict = true;
    let mut client = ArchiveClient::new(hot.clone(), &server.url, &"x".repeat(32)).unwrap();
    assert!(client.sync_once().await.is_err());
    {
        let remote = server.state.lock().unwrap();
        assert_eq!(remote.posts, 1);
        assert!(remote.gets >= 2);
    }
    assert_eq!(Journal::new(hot).stats().unwrap().status.durable_upto, 0);
}
#[tokio::test]
async fn restoring_the_archive_replays_the_same_bytes_even_after_local_business_data_was_purged() {
    let (_dir, hot) = fixture();
    let server = server::Server::start().await;
    let mut client = ArchiveClient::new(hot.clone(), &server.url, &"x".repeat(32)).unwrap();
    assert_eq!(client.sync_once().await.unwrap().sent, 2);
    {
        let mut remote = server.state.lock().unwrap();
        remote.status.published_upto = 2;
    }
    client.sync_once().await.unwrap();
    assert_eq!(Journal::new(hot.clone()).stats().unwrap().pending_bytes, 0);
    hot.writer()
        .lock()
        .unwrap()
        .execute_batch("DELETE FROM samples")
        .unwrap();
    {
        let mut remote = server.state.lock().unwrap();
        remote.status.generation = 2;
        remote.status.durable_upto = 0;
        remote.status.published_upto = 0;
    }
    assert_eq!(client.sync_once().await.unwrap().sent, 2);
    let remote = server.state.lock().unwrap();
    assert_eq!(remote.bodies.len(), 2);
    assert_eq!(remote.bodies[0], remote.bodies[1]);
}

#[tokio::test]
async fn the_background_client_keeps_a_small_fresh_batch_until_the_due_time() {
    let (_dir, hot) = fixture();
    let server = server::Server::start().await;
    let client = ArchiveClient::new(hot, &server.url, &"x".repeat(32)).unwrap();
    let cancel = tokio_util::sync::CancellationToken::new();
    let (health, task) = client.start(cancel.clone());
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            let status = health.snapshot();
            if status.last_success.is_some() || status.last_error.is_some() {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let posts = server.state.lock().unwrap().posts;
    let state = health.snapshot();
    cancel.cancel();
    tokio::time::timeout(std::time::Duration::from_secs(3), task)
        .await
        .unwrap()
        .unwrap();
    assert!(state.last_error.is_none(), "{state:?}");
    assert!(state.last_success.is_some());
    assert_eq!(
        posts, 0,
        "a small fresh batch must wait for the five-minute threshold"
    );
}
/// The archive publishes one thing at a time: while it catches up, being told
/// to come back a moment later is no failure to show anyone, and ends the one
/// shown before. The same code with another cause is one.
#[tokio::test]
async fn only_a_busy_archive_is_asked_again_without_a_word() {
    // What it refuses with, the last one first; whether an error shows, in turn.
    for (refusals, shown) in [
        (vec!["busy"], vec![false]),
        (vec!["storage_unavailable"], vec![false, true]),
        (
            vec!["busy", "storage_unavailable"],
            vec![false, true, false],
        ),
    ] {
        let (_dir, hot) = fixture();
        let server = server::Server::start().await;
        server.state.lock().unwrap().refusals.clone_from(&refusals);
        let client = ArchiveClient::new(hot, &server.url, &"x".repeat(32)).unwrap();
        let cancel = tokio_util::sync::CancellationToken::new();
        let (health, task) = client.start(cancel.clone());
        let mut seen = Vec::new();
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                let state = health.snapshot();
                if state.last_success.is_some() {
                    break;
                }
                seen.push(state.last_error.is_some());
                seen.dedup();
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        cancel.cancel();
        task.await.unwrap();
        assert_eq!(seen, shown, "{refusals:?}");
        assert!(server.state.lock().unwrap().refusals.is_empty());
    }
}
#[test]
fn invalid_archive_addresses_and_header_values_are_rejected_before_any_connection() {
    let (_dir, hot) = fixture();
    for url in [
        "ftp://127.0.0.1/archive",
        "http://127.0.0.1:0/",
        "http://127.0.0.1:65536/",
        "http://127.0.0.1:abc/",
        "http://203.0.113.2/",
        "https://user:password@example.com/",
        "https://example.com/?query=1",
        "https://example.com/#fragment",
    ] {
        assert!(
            ArchiveClient::new(hot.clone(), url, &"x".repeat(32)).is_err(),
            "{url}"
        );
    }
    assert!(ArchiveClient::new(hot, "http://127.0.0.1:8791", "invalid\r\nvalue").is_err());
}

/// Seven days of running: the wall clock, which says that the first answer below
/// is of 1970, may as well have been set right a moment ago.
#[tokio::test]
async fn a_fresh_status_drains_only_journal_entries_published_at_least_seven_days_ago() {
    let (_directory, hot) = fixture();
    let server = server::Server::start().await;
    let journal = Journal::new(hot.clone());
    let answer = |durable_upto, published_upto| moli_storage::journal::ArchiveStatus {
        generation: 1,
        durable_upto,
        published_upto,
    };
    journal.acknowledge(answer(0, 0), 1).unwrap();
    for (published, at, floor) in [(1, 1, 0), (2, 1 + 7 * 86_400_000, 1)] {
        journal.acknowledge(answer(2, published), at).unwrap();
        server.state.lock().unwrap().status = answer(2, published);
        // Moli starts, and goes on from the last answer it had recorded.
        let mut client = ArchiveClient::new(hot.clone(), &server.url, &"x".repeat(32)).unwrap();
        let result = client.sync_once().await.unwrap();
        assert_eq!(result.sent, 0);
        assert_eq!(journal.stats().unwrap().replay_floor, floor);
    }
}
