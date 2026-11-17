use super::{AUTHORS, PER_AUTHOR, PER_AUTHOR_WINDOW, TOPIC, reader};
use anyhow::{Result, anyhow, ensure};
use moli_courtier::{Publication, Publisher};
use serde::Serialize;
use std::{
    sync::{
        Arc, Condvar, Mutex,
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    thread::{self, JoinHandle},
    time::Instant,
};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Default, Serialize)]
pub struct WriterReport {
    pub attempts: usize,
    pub admitted: usize,
    pub refused: usize,
    pub closed: usize,
    pub credits_received: usize,
    pub fault: Option<String>,
}
#[derive(Debug, Default)]
struct Start {
    open: Mutex<bool>,
    changed: Condvar,
}
impl Start {
    fn release(&self) {
        *self
            .open
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = true;
        self.changed.notify_all();
    }
    fn wait(&self, due: Instant, stop: &CancellationToken) -> Result<()> {
        let remaining = due
            .checked_duration_since(Instant::now())
            .ok_or_else(|| anyhow!("start deadline"))?;
        let guard = self.open.lock().map_err(|_| anyhow!("start poisoned"))?;
        let (guard, _) = self
            .changed
            .wait_timeout_while(guard, remaining, |open| !*open && !stop.is_cancelled())
            .map_err(|_| anyhow!("start poisoned"))?;
        ensure!(
            *guard && !stop.is_cancelled() && Instant::now() < due,
            "start cancelled/deadline"
        );
        Ok(())
    }
}
fn credit(receiver: &Receiver<()>, due: Instant, stop: &CancellationToken) -> Result<()> {
    ensure!(!stop.is_cancelled(), "writer cancelled");
    let remaining = due
        .checked_duration_since(Instant::now())
        .ok_or_else(|| anyhow!("credit deadline"))?;
    receiver
        .recv_timeout(remaining)
        .map_err(|_| anyhow!("credit disconnected/deadline"))?;
    ensure!(
        !stop.is_cancelled() && Instant::now() < due,
        "credit cancelled/deadline"
    );
    Ok(())
}
fn produce(
    writer: usize,
    publisher: &Publisher,
    receiver: &Receiver<()>,
    gate: &Start,
    due: Instant,
    stop: &CancellationToken,
) -> WriterReport {
    let mut report = WriterReport::default();
    let outcome = (|| -> Result<()> {
        gate.wait(due, stop)?;
        for sequence in 0..PER_AUTHOR {
            ensure!(
                !stop.is_cancelled() && Instant::now() < due,
                "writer cancelled/deadline"
            );
            if sequence >= PER_AUTHOR_WINDOW {
                credit(receiver, due, stop)?;
                report.credits_received += 1;
            }
            let bytes = reader::body(writer, sequence);
            report.attempts += 1;
            match publisher.admit(TOPIC, &bytes, false) {
                Publication::Admitted => report.admitted += 1,
                Publication::Refused => {
                    report.refused += 1;
                    return Err(anyhow!("refused without retry"));
                }
                Publication::Closed => {
                    report.closed += 1;
                    return Err(anyhow!("closed without retry"));
                }
            }
        }
        for _ in 0..PER_AUTHOR_WINDOW {
            credit(receiver, due, stop)?;
            report.credits_received += 1;
        }
        Ok(())
    })();
    if let Err(error) = outcome {
        report.fault = Some(error.to_string());
        stop.cancel();
    }
    report
}
#[derive(Debug)]
pub struct Writers {
    handles: Vec<JoinHandle<WriterReport>>,
    credits: Vec<SyncSender<()>>,
    gate: Arc<Start>,
    stop: CancellationToken,
}
impl Writers {
    pub fn spawn(publisher: &Publisher, due: Instant, stop: CancellationToken) -> Result<Self> {
        let mut group = Self {
            handles: Vec::with_capacity(AUTHORS),
            credits: Vec::with_capacity(AUTHORS),
            gate: Arc::default(),
            stop,
        };
        for writer in 0..AUTHORS {
            let (sender, receiver) = sync_channel(PER_AUTHOR_WINDOW);
            group.credits.push(sender);
            let publisher = publisher.clone();
            let gate = group.gate.clone();
            let token = group.stop.clone();
            let handle = thread::Builder::new()
                .name(format!("constant-writer-{writer}"))
                .spawn(move || produce(writer, &publisher, &receiver, &gate, due, &token))?;
            group.handles.push(handle);
        }
        group.gate.release();
        Ok(group)
    }
    pub fn received(&self, writer: usize) -> Result<()> {
        self.credits[writer]
            .try_send(())
            .map_err(|_| anyhow!("credit overflow/disconnected"))
    }
    fn abort(&mut self) {
        self.stop.cancel();
        self.credits.clear();
        self.gate.release();
    }
    pub fn join(&mut self, received_all: bool) -> Vec<Option<WriterReport>> {
        if !received_all {
            self.abort();
        }
        let reports = self
            .handles
            .drain(..)
            .map(|handle| handle.join().ok())
            .collect();
        self.credits.clear();
        reports
    }
}
impl Drop for Writers {
    fn drop(&mut self) {
        self.abort();
        for handle in self.handles.drain(..) {
            let _ = handle.join();
        }
    }
}
