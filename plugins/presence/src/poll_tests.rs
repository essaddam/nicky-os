//! Synthetic read results against the real Hub; no ARP file or network access.
use super::*;
use moli_core::{DeviceId, InstanceId, PointId, Value};
use moli_runtime::{Hub, HubOptions, spawn_driver};
use std::io::{Error, ErrorKind};
use std::sync::{Arc, Mutex};

struct Probe<F> {
    hub: Hub,
    check: F,
    done: Mutex<Option<tokio::sync::oneshot::Sender<std::thread::Result<()>>>>,
}

impl<F> Driver for Probe<F>
where
    F: Fn(&DriverCtx, &Hub) + Send + Sync + 'static,
{
    fn kind(&self) -> &'static str {
        "presence"
    }

    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                (self.check)(ctx, &self.hub);
            }));
            if let Some(done) = self.done.lock().unwrap().take() {
                let _ = done.send(result);
            }
            ctx.cancelled().await;
            Ok(())
        })
    }
}

async fn with_probe(check: impl Fn(&DriverCtx, &Hub) + Send + Sync + 'static) {
    let hub = Hub::new(HubOptions::default()).unwrap();
    let (done, ready) = tokio::sync::oneshot::channel();
    // The token's type is not re-exported by runtime; infer it without a
    // dependency added solely to name that type in this test fixture.
    #[allow(clippy::default_trait_access)]
    let task = spawn_driver(
        &hub,
        InstanceId::from("presence_test"),
        Arc::new(Probe {
            hub: hub.clone(),
            check,
            done: Mutex::new(Some(done)),
        }),
        Default::default(),
    );
    let result = tokio::time::timeout(Duration::from_secs(2), ready).await;
    task.abort();
    if let Err(error) = task.await
        && error.is_panic()
    {
        std::panic::resume_unwind(error.into_panic());
    }
    if let Err(panic) = result.unwrap().unwrap() {
        std::panic::resume_unwind(panic);
    }
}

fn config() -> Config {
    Config {
        network: "192.168.1.0/24".into(),
        every: 60,
        away_after: 10,
        people: vec![Person {
            id: "person".into(),
            name: "Fixture person".into(),
            macs: vec!["aa:bb:cc:dd:ee:ff".into()],
        }],
        machines: vec![Machine {
            id: "pc".into(),
            name: "Fixture machine".into(),
            ip: Ipv4Addr::new(192, 168, 1, 20),
        }],
    }
}

fn present() -> String {
    "IP address HW type Flags HW address Mask Device\n\
        192.168.1.20 0x1 0x2 aa:bb:cc:dd:ee:ff * test0\n"
        .into()
}

fn failed(kind: ErrorKind) -> std::io::Result<String> {
    Err(Error::new(kind, "synthetic ARP read failure"))
}

fn point(ctx: &DriverCtx, device: &str, key: &str) -> PointId {
    PointId::new(&ctx.device_id(device), key)
}

fn assert_stale(hub: &Hub, id: &DeviceId, key: &str, before: &moli_core::Sample) {
    let current = hub.state(&PointId::new(id, key)).unwrap();
    assert_eq!(
        current.value, before.value,
        "outage time must not become absence"
    );
    assert_eq!(
        current.ts, before.ts,
        "uncertainty must not refresh the observation"
    );
    assert_eq!(hub.device(id).unwrap().online, Some(false));
}

async fn read_failure(kind: ErrorKind) {
    with_probe(move |ctx, hub| {
        let start = Instant::now();
        let mut poll = Poll::new(&config(), ctx, start);
        poll.observe(ctx, Ok(present()), start);
        let before: Vec<_> = [("person", "home"), ("pc", "online")]
            .into_iter()
            .map(|(id, key)| {
                (
                    ctx.device_id(id),
                    key,
                    hub.state(&point(ctx, id, key)).unwrap(),
                )
            })
            .collect();
        for seconds in [60, 1200, 7200] {
            poll.observe(ctx, failed(kind), start + Duration::from_secs(seconds));
            for (id, key, sample) in &before {
                assert_stale(hub, id, key, sample);
            }
        }
    })
    .await;
}

#[tokio::test]
async fn a_refused_arp_read_keeps_the_last_presence_stale() {
    read_failure(ErrorKind::PermissionDenied).await;
}

#[tokio::test]
async fn a_missing_arp_table_is_unavailable_instead_of_empty() {
    read_failure(ErrorKind::NotFound).await;
}

#[tokio::test]
async fn a_failed_first_read_does_not_invent_an_initial_absence() {
    with_probe(|ctx, hub| {
        let start = Instant::now();
        let mut poll = Poll::new(&config(), ctx, start);
        for seconds in [0, 1200] {
            poll.observe(
                ctx,
                failed(ErrorKind::NotFound),
                start + Duration::from_secs(seconds),
            );
            for (device, key) in [("person", "home"), ("pc", "online")] {
                assert!(hub.state(&point(ctx, device, key)).is_none());
                assert_eq!(
                    hub.device(&ctx.device_id(device)).unwrap().online,
                    Some(false)
                );
            }
        }
        poll.observe(ctx, Ok(String::new()), start + Duration::from_secs(1800));
        for (device, key) in [("person", "home"), ("pc", "online")] {
            assert!(
                hub.state(&point(ctx, device, key)).is_none(),
                "failed startup must not age absence"
            );
            assert_eq!(
                hub.device(&ctx.device_id(device)).unwrap().online,
                Some(false)
            );
        }
        poll.observe(ctx, Ok(String::new()), start + Duration::from_secs(1925));
        assert_eq!(
            hub.state(&point(ctx, "pc", "online")).unwrap().value,
            Value::Bool(false)
        );
        assert!(hub.state(&point(ctx, "person", "home")).is_none());
        poll.observe(ctx, Ok(String::new()), start + Duration::from_secs(2400));
        assert_eq!(
            hub.state(&point(ctx, "person", "home")).unwrap().value,
            Value::Bool(false)
        );
    })
    .await;
}

#[tokio::test]
async fn a_fresh_read_restores_availability_after_failure() {
    with_probe(|ctx, hub| {
        let start = Instant::now();
        let mut poll = Poll::new(&config(), ctx, start);
        poll.observe(ctx, Ok(String::new()), start + Duration::from_secs(600));
        poll.observe(
            ctx,
            failed(ErrorKind::PermissionDenied),
            start + Duration::from_secs(700),
        );
        poll.observe(ctx, Ok(present()), start + Duration::from_secs(1800));
        for (device, key) in [("person", "home"), ("pc", "online")] {
            assert_eq!(
                hub.state(&point(ctx, device, key)).unwrap().value,
                Value::Bool(true)
            );
            assert_eq!(
                hub.device(&ctx.device_id(device)).unwrap().online,
                Some(true)
            );
        }
    })
    .await;
}

#[tokio::test]
async fn a_real_empty_read_keeps_the_normal_away_delay() {
    with_probe(|ctx, hub| {
        let start = Instant::now();
        let mut poll = Poll::new(&config(), ctx, start);
        poll.observe(ctx, Ok(present()), start);
        for (seconds, home, online) in [
            (124, true, true),
            (125, true, false),
            (599, true, false),
            (600, false, false),
        ] {
            poll.observe(ctx, Ok(String::new()), start + Duration::from_secs(seconds));
            for (device, key, expected) in [("person", "home", home), ("pc", "online", online)] {
                assert_eq!(
                    hub.state(&point(ctx, device, key)).unwrap().value,
                    Value::Bool(expected)
                );
                assert_eq!(
                    hub.device(&ctx.device_id(device)).unwrap().online,
                    Some(true)
                );
            }
        }
    })
    .await;
}

async fn recovery_grace(device: &'static str, key: &'static str, delay_s: u64) {
    with_probe(move |ctx, hub| {
        let start = Instant::now();
        let mut poll = Poll::new(&config(), ctx, start);
        poll.observe(ctx, Ok(present()), start);
        let id = ctx.device_id(device);
        let before = hub.state(&point(ctx, device, key)).unwrap();
        for seconds in [60, 1200] {
            poll.observe(
                ctx,
                failed(ErrorKind::PermissionDenied),
                start + Duration::from_secs(seconds),
            );
            assert_stale(hub, &id, key, &before);
        }
        let resumed = start + Duration::from_secs(1800);
        poll.observe(ctx, Ok(String::new()), resumed);
        assert_stale(hub, &id, key, &before);
        poll.observe(
            ctx,
            Ok(String::new()),
            resumed + Duration::from_secs(delay_s - 1),
        );
        assert_stale(hub, &id, key, &before);
        poll.observe(
            ctx,
            Ok(String::new()),
            resumed + Duration::from_secs(delay_s),
        );
        assert_eq!(
            hub.state(&point(ctx, device, key)).unwrap().value,
            Value::Bool(false)
        );
        assert_eq!(hub.device(&id).unwrap().online, Some(true));
    })
    .await;
}

#[tokio::test]
async fn a_phone_gets_a_full_away_delay_after_a_long_outage() {
    recovery_grace("person", "home", 600).await;
}

#[tokio::test]
async fn a_machine_gets_a_full_off_delay_after_a_long_outage() {
    recovery_grace("pc", "online", 125).await;
}

#[tokio::test]
async fn another_outage_during_grace_invalidates_the_partial_delay() {
    with_probe(|ctx, hub| {
        let start = Instant::now();
        let mut poll = Poll::new(&config(), ctx, start);
        poll.observe(ctx, Ok(present()), start);
        let before: Vec<_> = [("person", "home"), ("pc", "online")]
            .into_iter()
            .map(|(id, key)| {
                (
                    ctx.device_id(id),
                    key,
                    hub.state(&point(ctx, id, key)).unwrap(),
                )
            })
            .collect();
        poll.observe(
            ctx,
            failed(ErrorKind::NotFound),
            start + Duration::from_secs(1000),
        );
        poll.observe(ctx, Ok(String::new()), start + Duration::from_secs(1200));
        poll.observe(
            ctx,
            failed(ErrorKind::PermissionDenied),
            start + Duration::from_secs(1260),
        );
        poll.observe(ctx, Ok(String::new()), start + Duration::from_secs(2400));
        poll.observe(ctx, Ok(String::new()), start + Duration::from_secs(2524));
        for (id, key, sample) in &before {
            assert_stale(hub, id, key, sample);
        }
        poll.observe(ctx, Ok(String::new()), start + Duration::from_secs(2525));
        assert_eq!(
            hub.state(&point(ctx, "pc", "online")).unwrap().value,
            Value::Bool(false)
        );
        assert_stale(hub, &ctx.device_id("person"), "home", &before[0].2);
        poll.observe(ctx, Ok(String::new()), start + Duration::from_secs(2999));
        assert_stale(hub, &ctx.device_id("person"), "home", &before[0].2);
        poll.observe(ctx, Ok(String::new()), start + Duration::from_secs(3000));
        assert_eq!(
            hub.state(&point(ctx, "person", "home")).unwrap().value,
            Value::Bool(false)
        );
    })
    .await;
}
