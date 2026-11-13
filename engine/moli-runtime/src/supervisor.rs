//! Driver supervision: a failing or panicking driver never takes the core
//! down; it is restarted with exponential backoff and its status is public.

use std::any::Any;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::FutureExt;
use moli_core::{DriverStatus, InstanceId};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::{Driver, DriverCtx, DriverShutdown, Hub};

const BACKOFF_MIN: Duration = Duration::from_secs(1);
const BACKOFF_MAX: Duration = Duration::from_secs(60);
/// A run lasting this long is considered healthy and resets the backoff.
const HEALTHY_RUN: Duration = Duration::from_secs(60);

/// Registers `driver` under `instance` and runs it until `cancel` fires.
pub fn spawn_driver(
    hub: &Hub,
    instance: InstanceId,
    driver: Arc<dyn Driver>,
    cancel: CancellationToken,
) -> JoinHandle<()> {
    let commands = hub.register_driver(&instance, driver.kind(), driver.integration());
    let mut ctx = DriverCtx::new(hub.clone(), instance.clone(), commands, cancel.clone());
    let grace = driver.shutdown_grace();
    ctx.configure_shutdown(grace);
    let shutdown = ctx.shutdown_signal();
    let hub = hub.clone();
    tokio::spawn(async move {
        let mut backoff = BACKOFF_MIN;
        let mut ran = false;
        loop {
            if grace.is_some() && cancel.is_cancelled() {
                ctx.close_commands_on_shutdown();
                if !ran {
                    ctx.shutdown_collected();
                }
                break;
            }
            if grace.is_some() {
                ctx.reset_shutdown_progress();
            }
            hub.set_driver_status(&instance, DriverStatus::Starting);
            let started = Instant::now();
            ran = true;
            let outcome = if grace.is_some() {
                let Some(outcome) =
                    cooperative_run(&*driver, &mut ctx, &shutdown, &hub, &instance, &cancel).await
                else {
                    break;
                };
                outcome
            } else {
                // Legacy drivers keep exactly their original drop-on-cancel path.
                tokio::select! {
                    () = cancel.cancelled() => break,
                    outcome = AssertUnwindSafe(driver.run(&mut ctx)).catch_unwind() => outcome,
                }
            };
            let error = match outcome {
                Ok(Ok(())) => "driver stopped unexpectedly".to_owned(),
                Ok(Err(e)) => format!("{e:#}"),
                Err(panic) => format!("panic: {}", panic_message(&*panic)),
            };
            if started.elapsed() >= HEALTHY_RUN {
                backoff = BACKOFF_MIN;
            }
            // Nothing queued now may run after the restart, and its devices
            // stop pretending to be reachable.
            ctx.drain("driver restarting");
            hub.mark_instance_offline(&instance);
            tracing::warn!(%instance, %error, retry_in = ?backoff, "driver failed");
            hub.set_driver_status(
                &instance,
                DriverStatus::Backoff {
                    error,
                    retry_in_ms: u64::try_from(backoff.as_millis()).unwrap_or(u64::MAX),
                },
            );
            tokio::select! {
                () = cancel.cancelled() => break,
                () = tokio::time::sleep(backoff) => {}
            }
            backoff = (backoff * 2).min(BACKOFF_MAX);
        }
        if grace.is_some() && !shutdown.collected() {
            // A panicking/non-cooperating opt-in owner has not proved a join.
            // Retain the supervisor and report the fault instead of certifying it.
            shutdown.mark_incomplete(&instance, false);
            std::future::pending::<()>().await;
        }
        ctx.drain("driver stopped");
        hub.mark_instance_offline(&instance);
        hub.set_driver_status(&instance, DriverStatus::Stopped);
    })
}

type RunOutcome = std::thread::Result<anyhow::Result<()>>;

async fn cooperative_run(
    driver: &dyn Driver,
    ctx: &mut DriverCtx,
    shutdown: &DriverShutdown,
    hub: &Hub,
    instance: &InstanceId,
    cancel: &CancellationToken,
) -> Option<RunOutcome> {
    let mut run = Box::pin(AssertUnwindSafe(driver.run(ctx)).catch_unwind());
    let outcome = tokio::select! {
        biased;
        () = cancel.cancelled() => {
            let deadline = shutdown.deadline().expect("cooperative shutdown budget missing");
            hub.mark_instance_offline(instance);
            tokio::select! {
                biased;
                outcome = &mut run => outcome,
                () = tokio::time::sleep_until(deadline.into()) => {
                    shutdown.mark_incomplete(instance, true);
                    // Deadline is diagnostic only: keep polling this SAME future.
                    run.await
                }
            }
        }
        outcome = &mut run => outcome,
    };
    if !cancel.is_cancelled() {
        return Some(outcome);
    }
    hub.mark_instance_offline(instance);
    if shutdown.deadline().is_some_and(|by| Instant::now() >= by) {
        shutdown.mark_incomplete(instance, false);
    }
    if outcome.is_err() || !shutdown.collected() {
        shutdown.mark_incomplete(instance, false);
        tracing::error!(%instance, phase="UncollectedRun", "cooperative owner did not acknowledge collection");
        std::future::pending::<()>().await;
    }
    None
}

fn panic_message(panic: &(dyn Any + Send)) -> &str {
    panic
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("unknown")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tokio::sync::Semaphore;

    struct Legacy {
        entered: Semaphore,
        dropped: Arc<AtomicBool>,
    }
    struct Witness(Arc<AtomicBool>);
    impl Drop for Witness {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }
    impl Driver for Legacy {
        fn kind(&self) -> &'static str {
            "fixture"
        }
        fn run<'a>(&'a self, _: &'a mut DriverCtx) -> crate::BoxFuture<'a, anyhow::Result<()>> {
            Box::pin(async move {
                let _witness = Witness(Arc::clone(&self.dropped));
                self.entered.add_permits(1);
                std::future::pending().await
            })
        }
    }

    #[tokio::test]
    async fn legacy_cancel_keeps_default_drop_without_cooperative_wait() {
        let hub = Hub::new(crate::HubOptions::default()).unwrap();
        let dropped = Arc::new(AtomicBool::new(false));
        let driver = Arc::new(Legacy {
            entered: Semaphore::new(0),
            dropped: Arc::clone(&dropped),
        });
        let default = driver.shutdown_grace();
        let cancel = CancellationToken::new();
        let mut task = spawn_driver(
            &hub,
            InstanceId::from("fixture"),
            driver.clone(),
            cancel.clone(),
        );
        let entered = tokio::time::timeout(Duration::from_secs(2), driver.entered.acquire())
            .await
            .is_ok_and(|result| result.is_ok());
        cancel.cancel();
        let joined =
            if let Ok(result) = tokio::time::timeout(Duration::from_secs(2), &mut task).await {
                result.is_ok()
            } else {
                task.abort();
                let _ = task.await;
                false
            };
        assert!(entered && joined && default.is_none() && dropped.load(Ordering::Acquire));
        assert!(
            hub.snapshot()
                .drivers
                .iter()
                .any(|d| d.status == DriverStatus::Stopped)
        );
    }
}
