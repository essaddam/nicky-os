//! Exercise the real recorder with a purely in-process driver and bus.
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use moli_core::{
    Access, Device, EnumCodes, InstanceId, Kind, PointId, PointSpec, Semantic, Unit, Value,
};
use moli_history::{History, Options, StorageConfig};
use moli_runtime::{BoxFuture, Driver, DriverCtx, Hub, HubOptions, spawn_driver};
use moli_storage::{HotStore, Limits, StorageError};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

const POINT: &str = "fixture:probe/temperature";
static NEXT: AtomicU64 = AtomicU64::new(0);

struct Directory(PathBuf);

impl Drop for Directory {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

struct Thermometer(Arc<Notify>);

impl Driver for Thermometer {
    fn kind(&self) -> &'static str {
        "fixture"
    }

    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            ctx.ready();
            tokio::select! {
                () = ctx.cancelled() => return Ok(()),
                () = self.0.notified() => {}
            }
            let id = ctx.device_id("probe");
            ctx.upsert_device(Device {
                id: id.clone(),
                instance: ctx.instance().clone(),
                native_name: "Probe".into(),
                manufacturer: None,
                model: None,
                description: None,
                native_room: None,
                members: Vec::new(),
                points: vec![PointSpec {
                    key: "temperature".into(),
                    label: "Temperature".into(),
                    kind: Kind::Numeric {
                        min: None,
                        max: None,
                        step: None,
                    },
                    access: Access {
                        read: true,
                        write: false,
                    },
                    unit: Some(Unit::Celsius),
                    semantic: Semantic::Temperature,
                }],
            });
            ctx.set_state(&id, "temperature", Value::Float(20.0));
            ctx.cancelled().await;
            Ok(())
        })
    }
}

#[derive(Debug)]
struct Observation {
    family: String,
    unit: Option<String>,
    days: u32,
    value: f64,
}

async fn exercise(publish_before_start: bool) -> Observation {
    let dir = Directory(std::env::temp_dir().join(format!(
        "moli-hot-recorder-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )));
    std::fs::create_dir_all(&dir.0).unwrap();
    let hot = HotStore::open(&dir.0.join("moli.db"), "UTC", Limits::default()).unwrap();
    let hub = Hub::new(HubOptions::default()).unwrap();
    let drivers = CancellationToken::new();
    let publish = Arc::new(Notify::new());
    let driver = spawn_driver(
        &hub,
        InstanceId::from("fixture"),
        Arc::new(Thermometer(Arc::clone(&publish))),
        drivers.clone(),
    );
    if publish_before_start {
        publish.notify_one();
        tokio::time::timeout(Duration::from_secs(3), async {
            while hub.state(&PointId::from(POINT)).is_none() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
    }
    let (filter, retention) = toml::from_str::<StorageConfig>("[policy.climate]\ndays=90")
        .unwrap()
        .compile(30)
        .unwrap();
    let options = Options {
        path: dir.0.join("history.db"),
        filter,
        retention,
    };
    let recording = CancellationToken::new();
    let (history, recorder) =
        History::start_hot(&hub, &options, Arc::clone(&hot), recording.clone()).unwrap();
    if !publish_before_start {
        publish.notify_one();
    }
    let reader = hot.reader().unwrap();
    let observed = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let row = reader.query_row(
                "SELECT c.family,c.unit,r.days,s.num FROM catalog c JOIN samples s ON s.point_id=c.id JOIN retention r ON r.point_id=c.id WHERE c.point=?1 LIMIT 1",
                (POINT,), |r| Ok(Observation { family: r.get(0)?, unit: r.get(1)?, days: r.get(2)?, value: r.get(3)? }),
            );
            match row {
                Ok(value) => break Ok(value),
                Err(StorageError::NoRows) => tokio::time::sleep(Duration::from_millis(10)).await,
                Err(error) => break Err(error),
            }
        }
    }).await;
    // Always join the real recorder and driver before assertions, including a
    // failing metadata check. No arbitrary sleep stands in for a durable drain.
    recording.cancel();
    let stopped = tokio::time::timeout(Duration::from_secs(3), recorder).await;
    drivers.cancel();
    tokio::time::timeout(Duration::from_secs(3), driver)
        .await
        .unwrap()
        .unwrap();
    stopped.unwrap().unwrap().unwrap();
    let state: (bool, bool) = reader
        .query_row(
            "SELECT clean,suspended FROM retention_guard WHERE id=1",
            (),
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        state,
        (true, false),
        "a successful drain must keep a clean run"
    );
    assert!(
        !options.path.exists(),
        "the hot recorder opened a separate SQLite database"
    );
    let observed = observed.unwrap().unwrap();
    drop(reader);
    drop(history);
    drop(hot);
    observed
}

#[tokio::test]
async fn the_real_hot_recorder_writes_bus_values_and_drains_cleanly() {
    // Wiring the recorder to the wrong store or failing to drain loses this row.
    let observed = exercise(false).await;
    assert_eq!(observed.value, 20.0);
    assert_eq!(observed.days, 90);
}

#[tokio::test]
async fn a_device_known_at_start_keeps_its_family_and_unit_in_the_catalog() {
    // Recording only a bare point name loses the initial snapshot's metadata.
    let observed = exercise(true).await;
    assert_eq!(observed.family, "climate");
    assert_eq!(observed.unit.as_deref(), Some("°C"));
    assert_eq!(observed.days, 90);
}

#[tokio::test]
async fn a_device_published_after_start_keeps_its_family_and_unit_in_the_catalog() {
    // Ignoring DeviceUpserted leaves new live points classified as unknown.
    let observed = exercise(false).await;
    assert_eq!(observed.family, "climate");
    assert_eq!(observed.unit.as_deref(), Some("°C"));
    assert_eq!(observed.days, 90);
}

struct ReclassifyingProbe {
    change: Arc<Notify>,
    remove_unit: Arc<Notify>,
}
impl Driver for ReclassifyingProbe {
    fn kind(&self) -> &'static str {
        "fixture"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let id = ctx.device_id("probe");
            let mut descriptor = Device {
                id: id.clone(),
                instance: ctx.instance().clone(),
                native_name: "Probe".into(),
                manufacturer: None,
                model: None,
                description: None,
                native_room: None,
                members: vec![],
                points: vec![PointSpec {
                    key: "temperature".into(),
                    label: "Temperature".into(),
                    kind: Kind::Numeric {
                        min: None,
                        max: None,
                        step: None,
                    },
                    access: Access {
                        read: true,
                        write: false,
                    },
                    unit: Some(Unit::Celsius),
                    semantic: Semantic::Diagnostic,
                }],
            };
            ctx.upsert_device(descriptor.clone());
            ctx.set_state(&id, "temperature", Value::Float(20.0));
            ctx.ready();
            tokio::select! { ()=ctx.cancelled()=>return Ok(()), ()=self.change.notified()=>{} }
            descriptor.points[0].semantic = Semantic::Temperature;
            descriptor.points[0].unit = Some(Unit::Celsius);
            ctx.upsert_device(descriptor.clone()); // Deliberately no second sample.
            tokio::select! { ()=ctx.cancelled()=>return Ok(()), ()=self.remove_unit.notified()=>{} }
            descriptor.points[0].unit = None;
            ctx.upsert_device(descriptor);
            ctx.cancelled().await;
            Ok(())
        })
    }
}

#[tokio::test]
async fn changed_metadata_without_a_new_sample_updates_the_catalog_only() {
    let dir = Directory(std::env::temp_dir().join(format!(
        "moli-hot-description-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )));
    let hot = HotStore::open(&dir.0.join("moli.db"), "UTC", Limits::default()).unwrap();
    let hub = Hub::new(HubOptions::default()).unwrap();
    let change = Arc::new(Notify::new());
    let remove_unit = Arc::new(Notify::new());
    let drivers = CancellationToken::new();
    let driver = spawn_driver(
        &hub,
        InstanceId::from("fixture"),
        Arc::new(ReclassifyingProbe {
            change: change.clone(),
            remove_unit: remove_unit.clone(),
        }),
        drivers.clone(),
    );
    let (filter, retention) = toml::from_str::<StorageConfig>("[policy.climate]\ndays=90")
        .unwrap()
        .compile(30)
        .unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        while hub.state(&PointId::from(POINT)).is_none() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let recording = CancellationToken::new();
    let (history, recorder) = History::start_hot(
        &hub,
        &Options {
            path: dir.0.join("history.db"),
            filter,
            retention,
        },
        hot.clone(),
        recording.clone(),
    )
    .unwrap();
    let reader = hot.reader().unwrap();
    let catalog = || {
        reader.query_row(
            "SELECT family,unit FROM catalog WHERE point=?1",
            (POINT,),
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)),
        )
    };
    tokio::time::timeout(Duration::from_secs(3), async {
        while catalog().is_err() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(catalog().unwrap(), ("diagnostic".into(), Some("°C".into())));
    let before: (i64, i64) = stored_counts(&reader);
    change.notify_one();
    // The existing retention worker proves it consumed and durably drained the
    // changed descriptor, independently of the new catalog behavior under test.
    tokio::time::timeout(Duration::from_secs(3),async {loop {
        let days:u32=reader.query_row("SELECT days FROM retention r JOIN catalog c ON c.id=r.point_id WHERE c.point=?1",(POINT,),|r|r.get(0)).unwrap();
        if days==90 {break;} tokio::time::sleep(Duration::from_millis(5)).await;
    }}).await.unwrap();
    let changed = catalog().unwrap();
    let after_description: (i64, i64) = stored_counts(&reader);
    remove_unit.notify_one();
    let removed = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let current = catalog().unwrap();
            if current == ("climate".into(), None) {
                break current;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    recording.cancel();
    let stopped = recorder.await.unwrap();
    drivers.cancel();
    driver.await.unwrap();
    stopped.unwrap();
    let after: (i64, i64) = stored_counts(&reader);
    assert_eq!(
        before, after_description,
        "family metadata must not fabricate a sample or an export operation"
    );
    assert_eq!(
        after,
        (before.0 + 1, before.1 + 1),
        "a unit change legitimately invalidates the old numeric sample with Null (K1)"
    );
    drop(history);
    drop(reader);
    drop(hot);
    assert_eq!(changed, ("climate".into(), Some("°C".into())));
    assert_eq!(removed.unwrap(), ("climate".into(), None));
}

const MODE: &str = "fixture:appliance/mode";
struct Appliance;
impl Driver for Appliance {
    fn kind(&self) -> &'static str {
        "fixture"
    }
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let id = ctx.device_id("appliance");
            let mut codes = EnumCodes::empty();
            codes.insert(7);
            ctx.upsert_device(Device {
                id: id.clone(),
                instance: ctx.instance().clone(),
                native_name: "Appliance".into(),
                manufacturer: None,
                model: None,
                description: None,
                native_room: None,
                members: vec![],
                points: vec![PointSpec {
                    key: "mode".into(),
                    label: "Mode".into(),
                    kind: Kind::EnumCode {
                        catalogue: 1,
                        version: 1,
                        codes,
                    },
                    access: Access {
                        read: true,
                        write: false,
                    },
                    unit: None,
                    semantic: Semantic::Other,
                }],
            });
            ctx.set_state(&id, "mode", Value::EnumCode(7));
            ctx.ready();
            ctx.cancelled().await;
            Ok(())
        })
    }
}

#[tokio::test]
async fn a_code_known_at_start_is_recorded_without_suspending_retention() {
    // Refusing its kind in the journal would stop the whole recorder here.
    let dir = Directory(std::env::temp_dir().join(format!(
        "moli-hot-code-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )));
    let hot = HotStore::open(&dir.0.join("moli.db"), "UTC", Limits::default()).unwrap();
    let hub = Hub::new(HubOptions::default()).unwrap();
    let drivers = CancellationToken::new();
    let driver = spawn_driver(
        &hub,
        InstanceId::from("fixture"),
        Arc::new(Appliance),
        drivers.clone(),
    );
    tokio::time::timeout(Duration::from_secs(3), async {
        while hub.state(&PointId::from(MODE)).is_none() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let (filter, retention) = StorageConfig::default().compile(30).unwrap();
    let recording = CancellationToken::new();
    let (history, recorder) = History::start_hot(
        &hub,
        &Options {
            path: dir.0.join("history.db"),
            filter,
            retention,
        },
        hot.clone(),
        recording.clone(),
    )
    .unwrap();
    let reader = hot.reader().unwrap();
    let stored = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let row = reader.query_row(
                "SELECT s.kind,s.num,s.txt,c.family FROM samples s JOIN catalog c ON c.id=s.point_id WHERE c.point=?1",
                (MODE,),
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, f64>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                },
            );
            match row {
                Err(StorageError::NoRows) => tokio::time::sleep(Duration::from_millis(5)).await,
                other => break other,
            }
        }
    })
    .await;
    recording.cancel();
    let stopped = recorder.await.unwrap();
    drivers.cancel();
    driver.await.unwrap();
    stopped.unwrap();
    assert_eq!(
        stored.unwrap().unwrap(),
        ("e".into(), 7.0, None, "states".into())
    );
    let guard: (bool, bool) = reader
        .query_row(
            "SELECT clean,suspended FROM retention_guard WHERE id=1",
            (),
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(guard, (true, false));
    drop(history);
    drop(reader);
    drop(hot);
}

fn stored_counts(reader: &moli_storage::sql::Connection) -> (i64, i64) {
    reader
        .query_row(
            "SELECT next_seq,(SELECT COUNT(*) FROM samples) FROM meta",
            (),
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
}
