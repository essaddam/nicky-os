//! Shared admission and ownership of private service operations.
use super::services::{Provider, Request, Response};
use anyhow::Result;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use tokio::{
    sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot},
    task::JoinSet,
};
use tokio_util::sync::CancellationToken;
const CAPACITY: usize = 64;
struct Job {
    module: String,
    request: Request,
    reply: oneshot::Sender<Result<Response>>,
    credit: OwnedSemaphorePermit,
}
#[derive(Default)]
struct Counts {
    completed: AtomicU64,
    failed: AtomicU64,
}
/// One pool is shared by all module capabilities and the socket listener.
#[derive(Clone)]
pub struct ServicePool {
    queue: mpsc::Sender<Job>,
    credits: Arc<Semaphore>,
    counts: Arc<Counts>,
}
/// The application must own and harvest this worker, including at shutdown.
pub struct ServiceWorker {
    receiver: mpsc::Receiver<Job>,
    provider: Arc<dyn Provider>,
    counts: Arc<Counts>,
}
#[derive(Clone, Copy, Debug)]
pub struct Progress {
    pub in_flight: usize,
    pub completed: u64,
    pub failed: u64,
}
impl ServicePool {
    pub fn new(provider: Arc<dyn Provider>) -> (Self, ServiceWorker) {
        let (queue, receiver) = mpsc::channel(CAPACITY);
        let credits = Arc::new(Semaphore::new(CAPACITY));
        let counts = Arc::new(Counts::default());
        (
            Self {
                queue,
                credits,
                counts: counts.clone(),
            },
            ServiceWorker {
                receiver,
                provider,
                counts,
            },
        )
    }
    pub fn progress(&self) -> Progress {
        Progress {
            in_flight: CAPACITY - self.credits.available_permits(),
            completed: self.counts.completed.load(Ordering::Acquire),
            failed: self.counts.failed.load(Ordering::Acquire),
        }
    }
    pub(crate) async fn call(&self, module: &str, request: Request) -> Result<Response> {
        let Ok(credit) = self.credits.clone().try_acquire_owned() else {
            return Ok(Response::Busy);
        };
        let (reply, answer) = oneshot::channel();
        if self
            .queue
            .try_send(Job {
                module: module.to_owned(),
                request,
                reply,
                credit,
            })
            .is_err()
        {
            return Ok(Response::Busy);
        }
        answer
            .await
            .map_err(|_| anyhow::anyhow!("service worker closed"))?
    }
}
impl ServiceWorker {
    pub async fn run(mut self, stop: CancellationToken) -> Result<()> {
        let mut tasks = JoinSet::new();
        let mut closing = false;
        let mut drained = false;
        let mut failed = false;
        loop {
            if drained && tasks.is_empty() {
                anyhow::ensure!(!failed, "service operation panicked");
                return Ok(());
            }
            tokio::select! {biased;
                ()=stop.cancelled(),if !closing=>{self.receiver.close();closing=true;},
                joined=tasks.join_next(),if !tasks.is_empty()=>{if joined.is_some_and(|result|result.is_err()){failed=true;self.receiver.close();closing=true;self.counts.failed.fetch_add(1,Ordering::AcqRel);self.counts.completed.fetch_add(1,Ordering::AcqRel);}},
                job=self.receiver.recv(),if !drained=>match job {
                    None=>drained=true,
                    Some(job)=>{
                        let provider=self.provider.clone();let counts=self.counts.clone();
                        tasks.spawn(async move {
                            let Job{module,request,reply,credit}=job;
                            // No response deadline surrounds the admitted operation.
                            // Caller departure drops only its waiter, never this work.
                            let result=provider.call(&module,request).await;
                            if result.is_err() || matches!(result,Ok(Response::Failed{..})){counts.failed.fetch_add(1,Ordering::AcqRel);}
                            counts.completed.fetch_add(1,Ordering::AcqRel);
                            let _=reply.send(result);drop(credit);
                        });
                    }
                }
            }
        }
    }
}
impl std::fmt::Debug for ServicePool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServicePool")
            .field("progress", &self.progress())
            .finish_non_exhaustive()
    }
}
impl std::fmt::Debug for ServiceWorker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServiceWorker").finish_non_exhaustive()
    }
}
