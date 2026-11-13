//! Opt-in lifecycle witness only. Not a shipped service or alternate core.
use anyhow::{Result, ensure};
use tokio::io::AsyncReadExt;
#[cfg(unix)]
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let mut bytes = Vec::new();
    tokio::io::stdin()
        .take(65537)
        .read_to_end(&mut bytes)
        .await?;
    ensure!(bytes.len() <= 65536, "bootstrap bound");
    let boot: moli_modules::plan::Boot = serde_json::from_slice(&bytes)?;
    ensure!(
        matches!(boot, moli_modules::plan::Boot::Core { .. }),
        "core witness role required"
    );
    let root = std::path::PathBuf::from(
        std::env::var_os("MOLI_V7_WRITE_WITNESS")
            .ok_or_else(|| anyhow::anyhow!("private test directory required"))?,
    );
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    // Own the admitted job before announcing readiness. The pause is a
    // synthetic admission barrier; the actual atomic writer is unchanged.
    let write_root = root.clone();
    let writer = tokio::spawn(async move {
        loop {
            if tokio::fs::try_exists(write_root.join("release")).await? {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let file = moli_runtime::StateFile::new(Some(write_root.join("business.json")), 1024);
        file.write(&serde_json::json!({"committed":1}))
            .await
            .map_err(anyhow::Error::from)
    });
    tokio::fs::write(root.join("admitted"), b"owned").await?;
    println!("MOLI_V7_READY core-write-witness");
    term.recv().await;
    tokio::fs::write(root.join("stop_requested"), b"owned").await?;
    writer.await??;
    Ok(())
}

#[cfg(not(unix))]
fn main() {
    panic!("Unix-only owned-process contract fixture");
}
