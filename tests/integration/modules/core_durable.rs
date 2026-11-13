//! Opt-in true-core/image contract; no production datastore or test hook changed.
pub mod support;
use anyhow::{Result, ensure};
use std::fmt::Write as _;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
fn hash(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)?;
    ensure!(bytes.len() <= 256 * 1024 * 1024, "artifact hash bound");
    let mut output = String::with_capacity(64);
    for byte in ring::digest::digest(&ring::digest::SHA256, &bytes).as_ref() {
        write!(output, "{byte:02x}")?;
    }
    Ok(output)
}
fn image_contract() -> Result<()> {
    ensure!(
        std::env::var_os("MOLI_V7_BIN_DIR").as_deref() == Some(std::ffi::OsStr::new("/")),
        "run this harness inside the planned image with its actual root binaries"
    );
    let path = PathBuf::from(
        std::env::var_os("MOLI_V7_IMAGE_ATTESTATION")
            .ok_or_else(|| anyhow::anyhow!("allocated CID/image/binary attestation required"))?,
    );
    let bytes = std::fs::read(path)?;
    ensure!(bytes.len() <= 8192, "attestation bound");
    let identity: serde_json::Value = serde_json::from_slice(&bytes)?;
    let image = identity["image_id"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("image ID"))?;
    ensure!(
        image.starts_with("sha256:")
            && image.len() == 71
            && image[7..].bytes().all(|byte| byte.is_ascii_hexdigit()),
        "immutable image identity"
    );
    ensure!(
        identity["harness_sha256"] == hash(&std::env::current_exe()?)?,
        "new harness identity"
    );
    for name in ["moli-os", "moli-master", "moli-module-host"] {
        ensure!(
            identity["binaries"][name] == hash(&Path::new("/").join(name))?,
            "planned-image binary identity mismatch"
        );
    }
    // The allocating controller verifies this attestation against actual
    // CID.inspect/image/extracted bytes. Environment text alone is not proof.
    Ok(())
}
#[cfg(target_os = "linux")]
#[tokio::test]
async fn v7_t14_true_core_in_planned_image_finishes_its_admitted_sqlite_write_before_exit() {
    image_contract().expect("this opt-in target requires the actual planned image, not an old POC or arbitrary debug directory");
    let running = support::Assembly::durable().await;
    let database = running.directory().join("data/energy.db");
    let setup = running
        .request("GET", "/api/energy/periodic/durable_delta", "")
        .await;
    let (code, _, cursor) = setup.unwrap();
    let activated = cursor["activated_at"].as_u64().unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while moli_core::now_ms() <= activated {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let body=serde_json::json!({"kind":"delta_sample","producer":"synthetic_durable","delivery_sequence":1,"ts":moli_core::now_ms(),"kwh":0.3}).to_string();
    let lock = rusqlite::Connection::open(&database).unwrap();
    lock.execute_batch("BEGIN IMMEDIATE").unwrap();
    let port = running.port();
    let cookie = running.cookie().to_owned();
    let submitted = tokio::spawn(async move {
        support::http::request(
            port,
            &cookie,
            "POST",
            "/api/energy/periodic/durable_delta",
            &body,
        )
        .await
    });
    let mut held = false;
    let phase = held_during_shutdown(&running, &submitted, code, &mut held).await;
    // Always release the external synthetic lock; never cancel the admitted
    // HTTP/core writer to manufacture a timely stop or a passing assertion.
    let released = lock.execute_batch("ROLLBACK");
    drop(lock);
    let reply = submitted.await;
    let collected = running.collect_retaining();
    let (exit, directory) = collected
        .expect("true core collection remains owned; artifacts must not be deleted on failure");
    let durable = (|| -> Result<(u64, f64)> {
        let connection = rusqlite::Connection::open_with_flags(
            &database,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        let checkpoint: String = connection.query_row(
            "SELECT checkpoint FROM periodic_source WHERE meter='durable_delta'",
            [],
            |row| row.get(0),
        )?;
        let checkpoint: serde_json::Value = serde_json::from_str(&checkpoint)?;
        let sequence = checkpoint["operations"]["delivery"]["request"]["delivery_sequence"]
            .as_u64()
            .ok_or_else(|| anyhow::anyhow!("durable receipt absent"))?;
        let reducer: String = connection.query_row(
            "SELECT state FROM periodic_state WHERE meter='durable_delta'",
            [],
            |row| row.get(0),
        )?;
        let reducer: serde_json::Value = serde_json::from_str(&reducer)?;
        ensure!(
            reducer["snapshot"]["sequence"]
                == checkpoint["operations"]["delivery"]["receipt"]["state"]["sequence"],
            "durable reducer/receipt identity"
        );
        let quantity: f64 = connection.query_row(
            "SELECT SUM(consumed) FROM periodic_balance WHERE meter='durable_delta'",
            [],
            |row| row.get(0),
        )?;
        Ok((sequence, quantity))
    })();
    let response_ok = matches!(&reply, Ok(Ok((200, _, _))));
    let durable_ok = durable
        .as_ref()
        .is_ok_and(|(sequence, quantity)| *sequence == 1 && (*quantity - 0.3).abs() < 1e-9);
    let complete =
        phase.is_ok() && released.is_ok() && held && exit.success() && response_ok && durable_ok;
    let removed = if complete {
        std::fs::remove_dir_all(&directory)
    } else {
        eprintln!(
            "incomplete true-core image artifacts retained: {}",
            directory.display()
        );
        Ok(())
    };
    assert!(
        phase.is_ok(),
        "controlled admission/ownership phase: {phase:?}"
    );
    assert!(released.is_ok());
    assert!(held);
    assert!(exit.success());
    let response = reply.unwrap().unwrap();
    assert_eq!(response.0, 200);
    let (sequence, quantity) = durable.unwrap();
    assert_eq!(sequence, 1);
    assert!((quantity - 0.3).abs() < 1e-9);
    assert!(removed.is_ok());
}

type Submitted = tokio::task::JoinHandle<Result<(u16, String, serde_json::Value)>>;
async fn held_during_shutdown(
    running: &support::Assembly,
    submitted: &Submitted,
    owner_status: u16,
    held: &mut bool,
) -> Result<()> {
    let port = running.port();
    ensure!(owner_status == 200, "owner cursor");
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            ensure!(
                !submitted.is_finished(),
                "write ended before controlled admission"
            );
            let (status, _, _) = running
                .request("GET", "/api/energy/periodic/durable_delta", "")
                .await?;
            if status == 503 {
                return Ok::<_, anyhow::Error>(());
            }
            tokio::task::yield_now().await;
        }
    })
    .await??;
    running.request_stop()?;
    // TERM targets the master, which drains hosts before signalling core.
    // Keep SQL held until a fresh connection proves core stopped listening;
    // elapsed time and a live PID alone cannot witness core shutdown.
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            ensure!(
                !submitted.is_finished(),
                "write ended before core closed admission"
            );
            match tokio::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port)).await {
                Ok(stream) => drop(stream),
                Err(error) if error.kind() == std::io::ErrorKind::ConnectionRefused => {
                    return Ok::<_, anyhow::Error>(());
                }
                Err(error) => return Err(error.into()),
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await??;
    let core = running
        .children
        .iter()
        .find(|child| child["role"] == "core")
        .ok_or_else(|| anyhow::anyhow!("owned core"))?["pid"]
        .as_u64()
        .ok_or_else(|| anyhow::anyhow!("core PID"))?;
    let status = std::fs::read_to_string(format!("/proc/{core}/status"))?;
    let parent = status
        .lines()
        .find_map(|line| line.strip_prefix("PPid:"))
        .ok_or_else(|| anyhow::anyhow!("core parent"))?
        .trim()
        .parse::<u32>()?;
    ensure!(
        parent == running.child.id()
            && !status
                .lines()
                .any(|line| line.starts_with("State:") && line.contains('Z')),
        "core prematurely terminated"
    );
    ensure!(
        !submitted.is_finished(),
        "write ended before shutdown/held-write witness"
    );
    *held = true;
    Ok::<_, anyhow::Error>(())
}
