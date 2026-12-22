use super::{Owned, start_command, stop};
use anyhow::{Result, bail};
use std::time::Duration;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

/// Lifetime budget: a successful start never resets a crash loop's allowance.
const MAX_RESTARTS: u8 = 3;

fn schedule(child: &mut Owned) -> bool {
    if child.attempts >= MAX_RESTARTS {
        println!(
            "MOLI_V7_FAILURE {}",
            serde_json::json!({
                "role": role(child), "owner": owner_id(child), "attempts": child.attempts, "state": "failed"
            })
        );
        child.restart_at = None;
        return false;
    }
    let delay = Duration::from_secs(1u64 << child.attempts);
    child.attempts += 1;
    child.restart_at = Some(Instant::now() + delay);
    println!(
        "MOLI_V7_RESTART {}",
        serde_json::json!({
            "role": role(child), "owner": owner_id(child), "attempt": child.attempts, "delay_ms": delay.as_millis()
        })
    );
    true
}

fn role(child: &Owned) -> &'static str {
    if child.broker {
        "broker"
    } else if child.core {
        "core"
    } else {
        "host"
    }
}

fn owner_id(child: &Owned) -> &str {
    match &child.boot {
        moli_modules::plan::Boot::Host { plan, .. } => &plan.id,
        _ => role(child),
    }
}

async fn restart(child: &mut Owned) -> Result<()> {
    if let Some(reader) = child.reader.take() {
        reader.await?;
    }
    let args: Vec<_> = child.args.iter().map(String::as_str).collect();
    let environment = child
        .environment
        .as_ref()
        .map(|(name, value)| (name.as_str(), value.as_os_str()));
    let mut replacement = start_command(
        &child.executable,
        &args,
        &child.boot,
        child.core,
        environment,
    )
    .await?;
    replacement.attempts = child.attempts;
    *child = replacement;
    Ok(())
}

pub(super) async fn monitor(children: &mut [Owned], stop_token: &CancellationToken) -> Result<()> {
    let mut tick = tokio::time::interval(Duration::from_millis(100));
    // A broker or core loss invalidates every connection. Rebuild the fixed
    // plan in startup order, after collecting its old children and queues.
    let mut plan_retry: Option<(usize, Instant)> = None;
    loop {
        tokio::select! { biased;
            () = stop_token.cancelled() => return Ok(()),
            _ = tick.tick() => {}
        }
        if let Some((cause, due)) = plan_retry {
            if Instant::now() < due {
                continue;
            }
            let mut failure = None;
            for (index, child) in children.iter_mut().enumerate() {
                if stop_token.is_cancelled() {
                    return Ok(());
                }
                if restart(child).await.is_err() {
                    failure = Some(index);
                    break;
                }
            }
            if let Some(index) = failure {
                stop(children).await?;
                if !schedule(&mut children[cause]) {
                    bail!("V7 plan restart budget exhausted");
                }
                println!(
                    "MOLI_V7_START_FAILED {}",
                    serde_json::json!({"role":role(&children[index])})
                );
                plan_retry = Some((cause, children[cause].restart_at.expect("scheduled")));
            } else {
                plan_retry = None;
            }
            continue;
        }
        let mut plan_loss = None;
        for (index, child) in children.iter_mut().enumerate() {
            if child.exited {
                continue;
            }
            if let Some(status) = child.child.try_wait()? {
                child.exited = true;
                println!(
                    "MOLI_V7_EXIT {}",
                    serde_json::json!({"role":role(child),"owner":owner_id(child),"success":status.success(),"core":child.core})
                );
                if child.core || child.broker {
                    // Prefer the broker as root cause if both exited at once.
                    if plan_loss.is_none() || child.broker {
                        plan_loss = Some(index);
                    }
                } else {
                    schedule(child);
                }
            }
        }
        if let Some(cause) = plan_loss {
            stop(children).await?;
            if !schedule(&mut children[cause]) {
                bail!("V7 plan restart budget exhausted");
            }
            plan_retry = Some((cause, children[cause].restart_at.expect("scheduled")));
            continue;
        }
        for child in children
            .iter_mut()
            .filter(|child| !child.core && !child.broker)
        {
            if child.exited && child.restart_at.is_some_and(|due| Instant::now() >= due) {
                if stop_token.is_cancelled() {
                    return Ok(());
                }
                if restart(child).await.is_err() {
                    schedule(child);
                }
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use moli_modules::plan::{Boot, Layout, Mode};
    fn boot() -> Boot {
        Boot::Core {
            facade_credentials: None,
            port: None,
            credentials: None,
            layout: Layout {
                mode: Mode::Merged,
                modules: vec![],
                groups: vec![],
            },
            services: None,
        }
    }

    #[tokio::test]
    async fn a_repeated_crash_exhausts_the_lifetime_budget_and_stops() {
        let child = start_command(
            std::path::Path::new("/bin/sh"),
            &["-c", "cat >/dev/null; echo MOLI_V7_READY crash; exit 1"],
            &boot(),
            true,
            None,
        )
        .await
        .unwrap();
        let mut children = [child];
        let started = Instant::now();
        let result = tokio::time::timeout(
            Duration::from_secs(12),
            monitor(&mut children, &CancellationToken::new()),
        )
        .await
        .unwrap();
        assert!(result.is_err());
        assert_eq!(children[0].attempts, MAX_RESTARTS);
        assert!(children[0].exited && children[0].restart_at.is_none());
        assert!(started.elapsed() >= Duration::from_secs(7));
        stop(&mut children).await.unwrap();
    }

    #[tokio::test]
    async fn shutdown_cancels_backoff_without_starting_a_replacement() {
        let child = start_command(
            std::path::Path::new("/bin/sh"),
            &["-c", "cat >/dev/null; echo MOLI_V7_READY crash; exit 1"],
            &boot(),
            true,
            None,
        )
        .await
        .unwrap();
        let mut children = [child];
        let stop_token = CancellationToken::new();
        let cancel = stop_token.clone();
        let timer = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(250)).await;
            cancel.cancel();
        });
        monitor(&mut children, &stop_token).await.unwrap();
        timer.await.unwrap();
        assert_eq!(children[0].attempts, 1);
        assert!(children[0].exited);
        stop(&mut children).await.unwrap();
    }
}
