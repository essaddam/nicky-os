//! Synthetic prior-revision files exercise repair through the real open path.
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use moli_storage::{HotStore, Limits};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "moli-hot-privacy-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn open(&self) -> Arc<HotStore> {
        HotStore::open(&self.0.join("moli.db"), "UTC", Limits::default()).unwrap()
    }

    fn token(&self) -> String {
        format!(
            "synthetic-{}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            self.0.file_name().unwrap().to_str().unwrap()
        )
    }

    fn contains(&self, token: &str) -> bool {
        std::fs::read_dir(&self.0).unwrap().any(|entry| {
            let path = entry.unwrap().path();
            path.is_file()
                && std::fs::read(path)
                    .unwrap()
                    .windows(token.len())
                    .any(|window| window == token.as_bytes())
        })
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

// Deliberately bypass current admission: represent bytes accepted before a rule
// extension. All expected sequences/timestamps are independent literal fixtures.
fn seed(
    hot: &HotStore,
    point: &str,
    text: &str,
    source: bool,
    published: bool,
    old_revision: bool,
) -> String {
    let writer = hot.writer();
    let mut writer = writer.lock().unwrap();
    let tx = writer.transaction().unwrap();
    let key = (1_i64 << 44) + 1_000;
    tx.execute(
        "INSERT INTO catalog(id,point,family) VALUES (1,?1,'other')",
        (point,),
    )
    .unwrap();
    if source {
        tx.execute(
            "INSERT INTO samples(id,point_id,ts,seq,kind,num,txt) VALUES (?1,1,1000,1,'t',NULL,?2)",
            (key, text),
        )
        .unwrap();
    }
    let prefix: String = text.chars().take(4_000).collect();
    let payload = serde_json::json!({
        "type":"sample", "seq":1, "point":point, "ts":1000,
        "kind":"t", "num":null, "txt":prefix
    })
    .to_string();
    tx.execute(
        "INSERT INTO export_journal(seq,payload,published_at,truncated) VALUES (1,?1,?2,?3)",
        (
            payload.as_str(),
            published.then_some(7_000_i64),
            i64::from(u8::from(text.chars().count() > 4_000)),
        ),
    )
    .unwrap();
    if !published {
        tx.execute("INSERT INTO outbox VALUES (1,1,?1)", (key,))
            .unwrap();
    }
    tx.execute_batch("UPDATE meta SET next_seq=2").unwrap();
    if old_revision {
        tx.execute_batch("UPDATE meta SET privacy_version=0")
            .unwrap();
    }
    tx.commit().unwrap();
    payload
}

fn assert_tombstone(hot: &HotStore, uncertain: bool) {
    let reader = hot.reader().unwrap();
    let (seq, payload, truncated): (i64, String, i64) = reader
        .query_row(
            "SELECT seq,payload,truncated FROM export_journal",
            (),
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    let payload: serde_json::Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(seq, 1);
    assert_eq!(payload["seq"], 1);
    assert_eq!(payload["ts"], 1_000);
    assert_eq!(payload["kind"], "z");
    assert!(payload["num"].is_null());
    assert!(payload["txt"].is_null());
    assert_eq!(truncated, 0);
    assert_eq!(
        reader
            .query_row("SELECT COUNT(*) FROM samples", (), |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert_eq!(
        reader
            .query_row("SELECT next_seq FROM meta", (), |r| r.get::<_, i64>(0))
            .unwrap(),
        2,
        "repair must preserve the original sequence rather than append an operation"
    );
    let state: (bool, bool) = reader
        .query_row(
            "SELECT uncertain,alerted FROM redactions WHERE seq=1",
            (),
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(state, (uncertain, false));
}

#[test]
fn a_private_point_is_removed_from_data_and_freed_file_pages() {
    // Omitting VACUUM/replacement would leave the synthetic token in freed pages.
    let fixture = Fixture::new();
    let token = fixture.token();
    let hot = fixture.open();
    seed(
        &hot,
        "fixture:panel/settings.pin",
        &token,
        true,
        false,
        true,
    );
    drop(hot);
    assert!(
        fixture.contains(&token),
        "fixture did not persist its token"
    );
    let hot = fixture.open();
    assert_tombstone(&hot, false);
    let count: i64 = hot
        .reader()
        .unwrap()
        .query_row("SELECT COUNT(*) FROM catalog", (), |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0);
    assert!(
        !fixture.contains(&token),
        "repair left private bytes on disk"
    );
    drop(hot);
    assert_tombstone(&fixture.open(), false);
}

#[test]
fn repair_uses_the_entire_source_beyond_the_export_prefix() {
    // Looking only at the 4000-character journal prefix misses the private field.
    let fixture = Fixture::new();
    let token = fixture.token();
    let text = format!(
        r#"{{"message":"{}","settings.pin":"{token}"}}"#,
        "x".repeat(5_000)
    );
    let hot = fixture.open();
    seed(&hot, "fixture:panel/action", &text, true, false, true);
    drop(hot);
    let hot = fixture.open();
    assert_tombstone(&hot, false);
    assert!(
        !fixture.contains(&token),
        "unexported private suffix survived"
    );
}

#[test]
fn a_long_public_json_value_is_not_reclassified_from_its_truncated_prefix() {
    // Reapplying the JSON privacy scanner to a cut prefix would reject valid data.
    for old_revision in [false, true] {
        let fixture = Fixture::new();
        let text = format!(r#"{{"message":"{}"}}"#, "é".repeat(5_000));
        let hot = fixture.open();
        let payload = seed(
            &hot,
            "fixture:sensor/description",
            &text,
            true,
            false,
            old_revision,
        );
        drop(hot);
        let hot = fixture.open();
        let reader = hot.reader().unwrap();
        let (local, journal): (String, String) = reader
            .query_row(
                "SELECT s.txt,j.payload FROM samples s JOIN export_journal j ON s.seq=j.seq",
                (),
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert!(local == text, "full public value was modified");
        assert!(
            journal == payload,
            "opaque public export prefix was modified"
        );
        let count: i64 = reader
            .query_row("SELECT COUNT(*) FROM redactions", (), |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }
}

#[test]
fn a_truncated_orphan_is_redacted_without_pinning_or_resurrecting_source_data() {
    // No full source remains: both received and pending prefixes are uncertain.
    for published in [false, true] {
        let fixture = Fixture::new();
        let hot = fixture.open();
        seed(
            &hot,
            "fixture:sensor/description",
            &"x".repeat(5_000),
            false,
            published,
            true,
        );
        {
            let writer = hot.writer();
            let writer = writer.lock().unwrap();
            if published {
                writer
                    .execute_batch(
                        "UPDATE archive_ack SET durable_upto=1,published_upto=1,generation=7",
                    )
                    .unwrap();
            }
        }
        drop(hot);
        let hot = fixture.open();
        assert_tombstone(&hot, true);
        let reader = hot.reader().unwrap();
        let pending: i64 = reader
            .query_row("SELECT COUNT(*) FROM outbox", (), |r| r.get(0))
            .unwrap();
        assert_eq!(pending, i64::from(u8::from(!published)));
        let at: Option<i64> = reader
            .query_row("SELECT published_at FROM export_journal", (), |r| r.get(0))
            .unwrap();
        assert_eq!(at, published.then_some(7_000));
    }
}

#[test]
fn an_untruncated_orphan_is_checked_as_a_complete_value() {
    // Removing the orphan text check would retain a code after its sample was purged.
    let fixture = Fixture::new();
    let token = fixture.token();
    let hot = fixture.open();
    seed(
        &hot,
        "fixture:panel/action",
        &format!(r#"{{"pin":"{token}"}}"#),
        false,
        false,
        true,
    );
    drop(hot);
    let hot = fixture.open();
    assert_tombstone(&hot, false);
    assert!(!fixture.contains(&token));
}

#[test]
fn reopening_after_logical_cleanup_still_rebuilds_the_old_revision_file() {
    // Advancing the revision at DELETE/COMMIT would skip physical repair on restart.
    let fixture = Fixture::new();
    let token = fixture.token();
    let text = format!("{token}{}{token}", "x".repeat(24_000));
    let hot = fixture.open();
    seed(&hot, "fixture:panel/settings.pin", &text, true, false, true);
    {
        // The durable boundary immediately after logical cleanup, before replacement.
        let writer = hot.writer();
        let mut writer = writer.lock().unwrap();
        let tx = writer.transaction().unwrap();
        tx.execute_batch("DELETE FROM samples; DELETE FROM catalog; INSERT INTO redactions VALUES(1,'fixture:panel/settings.pin',1000,0,0)").unwrap();
        let tombstone = r#"{"type":"sample","seq":1,"point":"fixture:panel/settings.pin","ts":1000,"kind":"z","num":null,"txt":null}"#;
        tx.execute(
            "UPDATE export_journal SET payload=?1,truncated=0",
            (tombstone,),
        )
        .unwrap();
        tx.commit().unwrap();
    }
    drop(hot);
    assert!(
        fixture.contains(&token),
        "fixture needs private freed pages"
    );
    let hot = fixture.open();
    assert_tombstone(&hot, false);
    assert!(
        !fixture.contains(&token),
        "restart skipped physical cleanup"
    );
}
