use anyhow::Result;
use moli_modules::{
    BoxFuture,
    services::{Provider, Request, Response, ServiceBoot, ServicePool, Services, serve},
    wire::nonce,
};
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::sync::{Notify, Semaphore};
use tokio_util::sync::CancellationToken;
struct Held {
    entered: Arc<Notify>,
    calls: Arc<AtomicUsize>,
    release: Arc<Semaphore>,
    fail: bool,
}
impl Provider for Held {
    fn call<'a>(&'a self, _: &'a str, _: Request) -> BoxFuture<'a, Result<Response>> {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::AcqRel);
            self.entered.notify_one();
            self.release.acquire().await.unwrap().forget();
            if self.fail {
                anyhow::bail!("synthetic durable failure");
            }
            Ok(Response::Ack)
        })
    }
}
fn held(fail: bool) -> (Arc<Held>, Arc<Notify>, Arc<Semaphore>, Arc<AtomicUsize>) {
    let entered = Arc::new(Notify::new());
    let release = Arc::new(Semaphore::new(0));
    let calls = Arc::new(AtomicUsize::new(0));
    (
        Arc::new(Held {
            entered: entered.clone(),
            calls: calls.clone(),
            release: release.clone(),
            fail,
        }),
        entered,
        release,
        calls,
    )
}
#[tokio::test(start_paused = true)]
async fn response_timeout_or_caller_departure_does_not_drop_admitted_work_or_its_credit() {
    for timeout in [false, true] {
        for fail in [false, true] {
            let (provider, entered, release, _) = held(fail);
            let stop = CancellationToken::new();
            let (pool, worker) = ServicePool::new(provider);
            let worker = tokio::spawn(worker.run(stop.clone()));
            let services = Services::local("sample", pool.clone());
            let caller = tokio::spawn(async move {
                services
                    .call(Request::StoreSecret {
                        name: "token".into(),
                        value: "synthetic".into(),
                    })
                    .await
            });
            entered.notified().await;
            if timeout {
                tokio::time::advance(Duration::from_secs(6)).await;
                assert!(caller.await.unwrap().is_err());
            } else {
                caller.abort();
                assert!(caller.await.unwrap_err().is_cancelled());
            }
            assert_eq!(pool.progress().in_flight, 1);
            assert_eq!(pool.progress().completed, 0);
            stop.cancel();
            tokio::task::yield_now().await;
            assert!(!worker.is_finished());
            release.add_permits(1);
            worker.await.unwrap().unwrap();
            assert_eq!(pool.progress().in_flight, 0);
            assert_eq!(pool.progress().completed, 1);
            assert_eq!(pool.progress().failed, u64::from(fail));
        }
    }
}
#[tokio::test]
async fn local_and_socket_clients_share_the_same_sixty_four_actual_work_credits() {
    for remote in [false, true] {
        let (provider, _, release, calls) = held(false);
        let stop = CancellationToken::new();
        let (pool, worker) = ServicePool::new(provider);
        let worker = tokio::spawn(worker.run(stop.clone()));
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let boot = ServiceBoot {
            port: listener.local_addr().unwrap().port(),
            tokens: BTreeMap::from([
                ("sample".into(), nonce().unwrap()),
                ("other".into(), nonce().unwrap()),
            ]),
        };
        let server = tokio::spawn(serve(listener, boot.clone(), pool.clone(), stop.clone()));
        let client = |id: &str| {
            if remote {
                Services::remote(id, &boot).unwrap()
            } else {
                Services::local(id, pool.clone())
            }
        };
        let mut callers = Vec::new();
        for index in 0..64 {
            let service = client(if index % 2 == 0 { "sample" } else { "other" });
            callers.push(tokio::spawn(
                async move { service.call(Request::Ready).await },
            ));
        }
        tokio::time::timeout(Duration::from_secs(3), async {
            while calls.load(Ordering::Acquire) < 64 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        for caller in callers {
            caller.abort();
            let _ = caller.await;
        }
        assert_eq!(pool.progress().in_flight, 64);
        let refused = tokio::time::timeout(
            Duration::from_secs(1),
            client("sample").call(Request::Ready),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(matches!(refused, Response::Busy));
        assert_eq!(calls.load(Ordering::Acquire), 64);
        stop.cancel();
        release.add_permits(64);
        server.await.unwrap().unwrap();
        worker.await.unwrap().unwrap();
        assert_eq!(pool.progress().completed, 64);
        assert_eq!(pool.progress().in_flight, 0);
    }
}
