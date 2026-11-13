use super::*;
use moli_modules::services::Services;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
#[tokio::test]
async fn private_vault_writes_are_durable_scoped_and_not_debuggable() {
    let dir = std::env::temp_dir().join(format!(
        "moli-module-services-{}",
        moli_modules::wire::nonce().unwrap()
    ));
    std::fs::create_dir(&dir).unwrap();
    let options = crate::HubOptions {
        secrets: Some((
            dir.join("secrets.enc"),
            crate::secrets::MasterKey::new("07".repeat(32)),
        )),
        ..Default::default()
    };
    let hub = Hub::new(options.clone()).unwrap();
    let stop = tokio_util::sync::CancellationToken::new();
    let (pool, worker) =
        moli_modules::services::ServicePool::new(Arc::new(HubServices::new(hub.clone())));
    let worker = tokio::spawn(worker.run(stop.clone()));
    let own = Services::local("sample", pool.clone());
    let foreign = Services::local("other", pool);
    assert!(matches!(
        own.call(Request::StoreSecret {
            name: "token".into(),
            value: "synthetic-token".into()
        })
        .await
        .unwrap(),
        Response::Ack
    ));
    assert!(matches!(
        foreign
            .call(Request::Secret {
                name: "token".into()
            })
            .await
            .unwrap(),
        Response::Secret { value: None }
    ));
    let reopened = Hub::new(options).unwrap();
    assert_eq!(
        reopened
            .secret(&InstanceId::from("sample"), "token")
            .as_deref(),
        Some("synthetic-token")
    );
    let result = own
        .call(Request::Secret {
            name: "token".into(),
        })
        .await
        .unwrap();
    assert!(!format!("{result:?}").contains("synthetic-token"));
    assert!(matches!(
        own.call(Request::ForgetSecret {
            name: "token".into()
        })
        .await
        .unwrap(),
        Response::Ack
    ));
    assert_eq!(hub.secret(&InstanceId::from("sample"), "token"), None);
    stop.cancel();
    worker.await.unwrap().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}
#[tokio::test]
async fn http_is_one_bounded_request_with_no_redirect_or_retry() {
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut bytes = vec![0; 4096];
        let count = stream.read(&mut bytes).await.unwrap();
        assert!(
            std::str::from_utf8(&bytes[..count])
                .unwrap()
                .starts_with("GET /fixture ")
        );
        stream.write_all(b"HTTP/1.1 302 Found\r\nLocation: /must-not-follow\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok").await.unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(100), listener.accept())
                .await
                .is_err()
        );
    });
    let hub = Hub::new(crate::HubOptions::default()).unwrap();
    let stop = tokio_util::sync::CancellationToken::new();
    let (pool, worker) = moli_modules::services::ServicePool::new(Arc::new(HubServices::new(hub)));
    let worker = tokio::spawn(worker.run(stop.clone()));
    let services = Services::local("sample", pool);
    let result = services
        .call(Request::Http {
            url: format!("http://127.0.0.1:{port}/fixture"),
            method: "GET".into(),
            headers: std::collections::BTreeMap::new(),
            body: vec![],
            timeout_ms: 1000,
            expires_ms: moli_core::now_ms() + 2000,
            command: None,
        })
        .await
        .unwrap();
    assert!(matches!(result,Response::Http{status:302,body} if body == b"ok"));
    server.await.unwrap();
    stop.cancel();
    worker.await.unwrap().unwrap();
}

struct HeldVault {
    inner: HubServices,
    entered: Arc<tokio::sync::Notify>,
    release: Arc<tokio::sync::Notify>,
}
impl Provider for HeldVault {
    fn call<'a>(&'a self, module: &'a str, request: Request) -> BoxFuture<'a, Result<Response>> {
        Box::pin(async move {
            self.entered.notify_one();
            self.release.notified().await;
            self.inner.call(module, request).await
        })
    }
}
#[tokio::test(start_paused = true)]
async fn timed_out_or_abandoned_vault_call_is_owned_through_real_commit_or_io_failure() {
    for timeout in [false, true] {
        for fail in [false, true] {
            let dir = std::env::temp_dir().join(format!(
                "moli-owned-vault-{}",
                moli_modules::wire::nonce().unwrap()
            ));
            std::fs::create_dir(&dir).unwrap();
            let options = crate::HubOptions {
                secrets: Some((
                    dir.join("secrets.enc"),
                    crate::secrets::MasterKey::new("07".repeat(32)),
                )),
                ..Default::default()
            };
            let hub = Hub::new(options.clone()).unwrap();
            let entered = Arc::new(tokio::sync::Notify::new());
            let release = Arc::new(tokio::sync::Notify::new());
            let provider = Arc::new(HeldVault {
                inner: HubServices::new(hub.clone()),
                entered: entered.clone(),
                release: release.clone(),
            });
            let (pool, worker) = moli_modules::services::ServicePool::new(provider);
            let stop = tokio_util::sync::CancellationToken::new();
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
                let _ = caller.await;
            }
            if fail {
                std::fs::remove_dir(&dir).unwrap();
                std::fs::write(&dir, b"synthetic obstruction").unwrap();
            }
            stop.cancel();
            tokio::task::yield_now().await;
            assert!(!worker.is_finished());
            assert_eq!(pool.progress().in_flight, 1);
            release.notify_one();
            worker.await.unwrap().unwrap();
            assert_eq!(pool.progress().in_flight, 0);
            assert_eq!(pool.progress().completed, 1);
            assert_eq!(pool.progress().failed, u64::from(fail));
            if fail {
                assert_eq!(hub.secret(&InstanceId::from("sample"), "token"), None);
                std::fs::remove_file(&dir).unwrap();
            } else {
                let reopened = Hub::new(options).unwrap();
                assert_eq!(
                    reopened
                        .secret(&InstanceId::from("sample"), "token")
                        .as_deref(),
                    Some("synthetic")
                );
                std::fs::remove_dir_all(&dir).unwrap();
            }
        }
    }
}
