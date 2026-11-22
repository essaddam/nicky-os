//! Owned children, bounded restart and cooperative Unix shutdown. No command replay.
use anyhow::{Context as _, Result, ensure};
use moli_modules::plan::Boot;
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
#[path = "recovery.rs"]
mod recovery;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdout, Command},
    task::JoinHandle,
};
#[derive(Debug)]
pub struct Owned {
    child: Child,
    core: bool,
    broker: bool,
    reader: Option<JoinHandle<()>>,
    pub exited: bool,
    executable: PathBuf,
    args: Vec<String>,
    boot: Boot,
    attempts: u8,
    restart_at: Option<tokio::time::Instant>,
    environment: Option<(String, std::ffi::OsString)>,
}
async fn bounded_line(reader: &mut BufReader<ChildStdout>) -> Result<Option<String>> {
    let mut line = Vec::new();
    loop {
        let mut byte = [0u8];
        let n = reader.read(&mut byte).await?;
        if n == 0 {
            return if line.is_empty() {
                Ok(None)
            } else {
                Err(anyhow::anyhow!("truncated child line"))
            };
        }
        if byte[0] == b'\n' {
            return Ok(Some(String::from_utf8_lossy(&line).into_owned()));
        }
        // Keep memory bounded but skip the excess: one oversized line must
        // neither fail startup nor stop the drain.
        if line.len() < 4096 {
            line.push(byte[0]);
        }
    }
}
pub async fn start(executable: &Path, args: &[&str], boot: &Boot, core: bool) -> Result<Owned> {
    start_command(executable, args, boot, core, None).await
}
#[cfg(feature = "contract-test")]
pub async fn start_with_environment(
    executable: &Path,
    args: &[&str],
    boot: &Boot,
    core: bool,
    name: &str,
    value: &std::ffi::OsStr,
) -> Result<Owned> {
    start_command(executable, args, boot, core, Some((name, value))).await
}
async fn start_command(
    executable: &Path,
    args: &[&str],
    boot: &Boot,
    core: bool,
    environment: Option<(&str, &std::ffi::OsStr)>,
) -> Result<Owned> {
    let mut command = Command::new(executable);
    command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .kill_on_drop(false);
    if let Some((name, value)) = environment {
        command.env(name, value);
    }
    let child = command.spawn()?;
    // Own the handle before every subsequent fallible write/read or await.
    let mut owned = Owned {
        child,
        core,
        broker: matches!(boot, Boot::Broker { .. }),
        reader: None,
        exited: false,
        executable: executable.to_path_buf(),
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        boot: boot.clone(),
        attempts: 0,
        restart_at: None,
        environment: environment.map(|(name, value)| (name.to_owned(), value.to_owned())),
    };
    let startup = async {
        let mut stdin = owned.child.stdin.take().context("child stdin")?;
        let bytes = serde_json::to_vec(boot)?;
        ensure!(bytes.len() <= 65536, "bootstrap bound");
        stdin.write_all(&bytes).await?;
        stdin.shutdown().await?;
        drop(stdin);
        let mut reader = BufReader::new(owned.child.stdout.take().context("child stdout")?);
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let line = bounded_line(&mut reader)
                    .await?
                    .context("child exited before readiness")?;
                if line.starts_with("MOLI_V7_READY ") {
                    return Ok::<_, anyhow::Error>(());
                }
            }
        })
        .await??;
        Ok::<_, anyhow::Error>(reader)
    }
    .await;
    match startup {
        Ok(mut reader) => {
            owned.reader = Some(tokio::spawn(async move {
                // Discard, never stop: a stalled pipe would block or EPIPE the child.
                let _ = tokio::io::copy(&mut reader, &mut tokio::io::sink()).await;
            }));
            println!(
                "MOLI_V7_CHILD {}",
                serde_json::json!({"role":if core{"core"}else if owned.broker{"broker"}else{"host"},"pid":owned.child.id()})
            );
            Ok(owned)
        }
        Err(error) => {
            let cleanup = stop(std::slice::from_mut(&mut owned)).await;
            cleanup?;
            Err(error)
        }
    }
}
pub async fn monitor(
    children: &mut [Owned],
    stop: &tokio_util::sync::CancellationToken,
) -> Result<()> {
    recovery::monitor(children, stop).await
}

async fn stop_one(child: &mut Owned) -> Result<()> {
    if child.exited {
        return Ok(());
    }
    if child.child.try_wait()?.is_some() {
        child.exited = true;
        return Ok(());
    }
    #[cfg(unix)]
    if let Some(raw) = child.child.id()
        && let Some(pid) = rustix::process::Pid::from_raw(i32::try_from(raw)?)
        && rustix::process::kill_process(pid, rustix::process::Signal::TERM).is_err()
    {
        eprintln!(
            "phase=StopIncomplete {}",
            moli_i18n::tr!("modules.stop_incomplete")
        );
    }
    #[cfg(not(unix))]
    eprintln!(
        "phase=StopIncomplete {}",
        moli_i18n::tr!("modules.stop_incomplete")
    );
    if let Ok(status) = tokio::time::timeout(Duration::from_secs(5), child.child.wait()).await {
        status?;
    } else {
        eprintln!(
            "phase=StopIncomplete {}",
            moli_i18n::tr!("modules.stop_incomplete")
        );
        child.child.wait().await?;
    }
    child.exited = true;
    Ok(())
}
pub async fn stop(children: &mut [Owned]) -> Result<()> {
    // Drain hosts, then the durable core, and the broker last so acquired
    // results can still cross their owned links. No SIGKILL to meet a budget.
    let mut error = None;
    for phase in 0..3 {
        for child in children.iter_mut().rev() {
            let selected = match phase {
                0 => !child.core && !child.broker,
                1 => child.core,
                _ => child.broker,
            };
            if selected && let Err(failed) = stop_one(child).await {
                error = Some(failed);
            }
        }
    }
    for child in children.iter_mut() {
        if let Some(mut reader) = child.reader.take()
            && let Err(failed) = (&mut reader).await
        {
            error = Some(failed.into());
        }
    }
    if let Some(error) = error {
        return Err(error);
    }
    Ok(())
}

pub fn signals(stop: tokio_util::sync::CancellationToken) -> Result<JoinHandle<()>> {
    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        let mut interrupt =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;
        Ok(tokio::spawn(async move {
            tokio::select! {_ = terminate.recv()=>stop.cancel(),_ = interrupt.recv()=>stop.cancel(),() = stop.cancelled()=>{}}
        }))
    }
    #[cfg(not(unix))]
    {
        let _ = stop;
        Err(anyhow::anyhow!("cooperative supervision requires Unix"))
    }
}

#[cfg(all(test, unix))]
mod output_tests {
    use super::*;

    #[tokio::test]
    async fn oversized_lines_neither_fail_startup_nor_stop_the_drain() {
        // Any serialisable bootstrap: the shell child discards stdin.
        let boot = Boot::Broker {
            port: 0,
            peers: vec![],
        };
        // 10 KB line before readiness, then 256 KB without newline after it:
        // more than a pipe buffer, so a stopped drain blocks or kills the child.
        let script = "cat >/dev/null; head -c 10000 /dev/zero | tr '\\0' x; echo; \
            echo MOLI_V7_READY long; head -c 262144 /dev/zero | tr '\\0' y; echo; \
            echo done; exit 0";
        let mut child = start_command(Path::new("/bin/sh"), &["-c", script], &boot, true, None)
            .await
            .unwrap();
        let status = tokio::time::timeout(Duration::from_secs(5), child.child.wait())
            .await
            .expect("child blocked on a stalled drain")
            .unwrap();
        assert!(status.success(), "child output failed: {status}");
        child.exited = true;
        stop(std::slice::from_mut(&mut child)).await.unwrap();
    }
}
