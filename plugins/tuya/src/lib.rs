//! Tuya Wi-Fi devices, local first: no cloud once imported, except for
//! what never listens on the LAN (battery sensors, devices behind a
//! gateway), read from the household's cloud project when its keys are
//! there (`cloud`).
//!
//! `moli-os tuya import` reads, once, what the Tuya cloud knows (device
//! list, data points, local keys — through the account Home Assistant
//! already uses) and files it: keys in the encrypted secret store, the rest
//! in `data/tuya.json`. From then on each device is reached on the LAN
//! (TCP 6668); addresses and protocol versions come from the device file,
//! the devices' own UDP broadcasts, or, when those are not heard, from
//! asking the listeners of the home network with each key (`seek`).

pub mod cloud;
mod device;
pub mod model;
#[cfg(test)]
mod order_tests;
mod orders;
pub mod protocol;
mod seek;

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use moli_core::DeviceId;
use moli_runtime::{BoxFuture, Driver, DriverCtx};
use serde::Deserialize;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, watch};

use device::{Address, Link, Up};
pub use model::{DeviceFile, Dp, DpKind, TuyaDevice};
use orders::Order;
use protocol::Version;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Written by `moli-os tuya import`.
    #[serde(default = "default_file")]
    pub devices_file: PathBuf,
    /// Listen to the devices' broadcasts for their address and version.
    #[serde(default = "yes")]
    pub discovery: bool,
    /// Look for the devices still without an address on the home network
    /// (the /24 of the known ones), with their keys.
    #[serde(default = "yes")]
    pub seek: bool,
    /// The cloud project's keys (Access ID then Secret, a line each), put
    /// there by the start script from the vault. Missing or empty: no cloud.
    #[serde(default = "default_cloud_keys")]
    pub cloud_keys: PathBuf,
    /// Where the Tuya account lives: `eu` (Central Europe), `eu-west`, `us`…
    #[serde(default = "default_region")]
    pub cloud_region: String,
}

fn default_cloud_keys() -> PathBuf {
    PathBuf::from("/run/secrets/tuya-cloud")
}

fn default_region() -> String {
    "eu".into()
}

fn default_file() -> PathBuf {
    PathBuf::from("data/tuya.json")
}

fn yes() -> bool {
    true
}

/// Secret name of a device's local key.
#[must_use]
pub fn key_name(device_id: &str) -> String {
    format!("key-{device_id}")
}

#[derive(Debug)]
pub struct Tuya {
    config: Config,
}

impl Tuya {
    #[must_use]
    pub fn new(config: Config) -> Self {
        Self { config }
    }
}

impl Driver for Tuya {
    fn kind(&self) -> &'static str {
        "tuya"
    }

    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(run(&self.config, ctx))
    }
}

fn parse_key(key: &str) -> Option<[u8; 16]> {
    <[u8; 16]>::try_from(key.as_bytes()).ok()
}

async fn run(config: &Config, ctx: &mut DriverCtx) -> anyhow::Result<()> {
    run_owner(config, ctx, &Fixture::default()).await
}

#[derive(Clone, Default)]
struct Fixture {
    #[cfg(test)]
    wire: Option<Arc<order_tests::Wire>>,
}

impl Fixture {
    async fn file(&self, config: &Config) -> std::io::Result<Vec<u8>> {
        #[cfg(test)]
        {
            let _ = config;
            self.wire
                .as_ref()
                .expect("fixture before file")
                .file()
                .await
        }
        #[cfg(not(test))]
        {
            tokio::fs::read(&config.devices_file).await
        }
    }

    async fn next(&self, ctx: &mut DriverCtx) -> Option<moli_runtime::CommandRequest> {
        #[cfg(test)]
        {
            tokio::select! { biased; () = self.wire.as_ref().expect("fixture before receive").stop.notified() => {
                self.wire.as_ref().expect("fixture stop observer").stop_consumed.add_permits(1);
                None
            }, command = ctx.next_command() => command }
        }
        #[cfg(not(test))]
        {
            ctx.next_command().await
        }
    }

    async fn changed(&self) {
        #[cfg(test)]
        self.wire
            .as_ref()
            .expect("fixture before Up wake")
            .wake
            .notified()
            .await;
        #[cfg(not(test))]
        std::future::pending::<()>().await;
    }
}

fn fixture_allowed(fixture: &Fixture, config: &Config) -> bool {
    #[cfg(not(test))]
    let _ = fixture;
    #[cfg(test)]
    {
        fixture.wire.is_some() && !config.discovery && !config.seek
    }
    #[cfg(not(test))]
    {
        let _ = config;
        true
    }
}
fn fixture_local_key(fixture: &Fixture, ctx: &DriverCtx, id: &str) -> Option<String> {
    #[cfg(not(test))]
    let _ = fixture;
    #[cfg(test)]
    {
        let _ = ctx;
        fixture.wire.as_ref()?.key(id)
    }
    #[cfg(not(test))]
    {
        ctx.secret(&key_name(id))
    }
}
fn fixture_received(fixture: &Fixture, command: &moli_runtime::CommandRequest) {
    #[cfg(not(test))]
    let _ = fixture;
    #[cfg(test)]
    fixture
        .wire
        .as_ref()
        .expect("fixture before command")
        .received(command);
    #[cfg(not(test))]
    let _ = command;
}
fn fixture_up_ready(fixture: &Fixture) -> bool {
    #[cfg(not(test))]
    let _ = fixture;
    #[cfg(test)]
    {
        !fixture
            .wire
            .as_ref()
            .expect("fixture before Up")
            .hold_up
            .load(std::sync::atomic::Ordering::Acquire)
    }
    #[cfg(not(test))]
    {
        true
    }
}
fn fixture_cloud<'a>(
    fixture: &'a Fixture,
    config: &'a Config,
) -> BoxFuture<'a, Option<cloud::Keys>> {
    let _ = fixture;
    #[cfg(test)]
    {
        let _ = config;
        Box::pin(std::future::ready(None))
    }
    #[cfg(not(test))]
    {
        Box::pin(async move {
            tokio::fs::read_to_string(&config.cloud_keys)
                .await
                .ok()
                .and_then(|text| cloud::Keys::parse(&text))
        })
    }
}

#[cfg(test)]
async fn run_fixture(
    config: &Config,
    ctx: &mut DriverCtx,
    wire: Arc<order_tests::Wire>,
) -> anyhow::Result<()> {
    let result = run_owner(
        config,
        ctx,
        &Fixture {
            wire: Some(Arc::clone(&wire)),
        },
    )
    .await;
    wire.returned
        .store(true, std::sync::atomic::Ordering::Release);
    result
}

async fn run_owner(config: &Config, ctx: &mut DriverCtx, fixture: &Fixture) -> anyhow::Result<()> {
    anyhow::ensure!(
        fixture_allowed(fixture, config),
        "test fixture required before I/O"
    );
    let endpoints = Arc::new(orders::Endpoints::default());
    #[cfg(test)]
    fixture
        .wire
        .as_ref()
        .expect("endpoint owner")
        .endpoints(&endpoints);
    let Some((file, keys)) = initialize(config, ctx, fixture).await? else {
        return Ok(());
    };
    let (stopping, stopped) = watch::channel(false);
    #[cfg(not(test))]
    let up_capacity = 256;
    #[cfg(test)]
    let up_capacity = fixture
        .wire
        .as_ref()
        .expect("fixture before channels")
        .up_capacity;
    let (up_tx, mut up) = mpsc::channel::<Up>(up_capacity);
    #[cfg(not(test))]
    let mut tasks = tokio::task::JoinSet::new();
    #[cfg(test)]
    let mut tasks =
        order_tests::LinkTasks::new(Arc::clone(fixture.wire.as_ref().expect("Link task owner")));
    #[cfg(not(test))]
    let mut background = tokio::task::JoinSet::new();
    #[cfg(test)]
    let mut background =
        order_tests::LinkTasks::new(Arc::clone(fixture.wire.as_ref().expect("background owner")));
    let build = Construction {
        ctx,
        fixture,
        up: &up_tx,
        stopped: &stopped,
        endpoints: &endpoints,
        cloud: keys.is_some(),
    };
    let Loaded {
        mut orders,
        addresses,
        wanted,
        devices,
        missing_keys,
        watched,
        silent_seen,
    } = configure(file, &build, &mut tasks);
    // Keys given later in the dashboard: a restart takes them.
    let await_keys = keys.is_none() && silent_seen;
    if let Some(keys) = keys {
        start_cloud(
            config,
            keys,
            watched,
            up_tx.clone(),
            &mut background,
            stopped.clone(),
        );
    }
    drop(up_tx);
    if missing_keys > 0 {
        tracing::warn!(instance = %ctx.instance(), missing_keys, "tuya devices without a local key are skipped (re-run the import)");
    }
    locate(
        config,
        &devices,
        addresses,
        wanted,
        &mut background,
        Arc::clone(&endpoints),
        stopped.clone(),
    );
    ctx.ready();
    #[cfg(test)]
    fixture
        .wire
        .as_ref()
        .expect("fixture ready")
        .ready
        .store(true, std::sync::atomic::Ordering::Release);
    tracing::info!(instance = %ctx.instance(), devices = devices.len(), "tuya devices loaded");

    let state = Serving {
        up: &mut up,
        targets: &mut orders,
        devices: &devices,
        await_keys,
        tasks: &mut tasks,
        background: &mut background,
        stopping: &stopping,
    };
    let keys_came = serve(ctx, fixture, state).await?;
    if keys_came {
        anyhow::bail!(moli_i18n::tr!("pilotes.tuya.cles_cloud"));
    }
    Ok(())
}

struct Construction<'a> {
    ctx: &'a DriverCtx,
    fixture: &'a Fixture,
    up: &'a mpsc::Sender<Up>,
    stopped: &'a watch::Receiver<bool>,
    endpoints: &'a Arc<orders::Endpoints>,
    cloud: bool,
}
#[derive(Default)]
struct Loaded {
    orders: HashMap<DeviceId, Target>,
    addresses: HashMap<String, Arc<watch::Sender<Address>>>,
    wanted: Vec<seek::Wanted>,
    devices: Vec<(DeviceId, Arc<TuyaDevice>)>,
    missing_keys: usize,
    watched: cloud::Watched,
    silent_seen: bool,
}
impl Loaded {
    fn local(
        &mut self,
        dev: TuyaDevice,
        build: &Construction<'_>,
        tasks: &mut tokio::task::JoinSet<()>,
    ) {
        let Some(key) = fixture_local_key(build.fixture, build.ctx, &dev.id)
            .as_deref()
            .and_then(parse_key)
        else {
            self.missing_keys += 1;
            return;
        };
        let device = dev.device(build.ctx.instance());
        let id = device.id.clone();
        build.ctx.upsert_device(device);
        let dev = Arc::new(dev);
        let start = dev
            .ip
            .clone()
            .map(|ip| (ip, dev.version.unwrap_or(Version::V33)));
        let (addr_tx, addr_rx) = watch::channel(Address::new(start));
        let addr_tx = Arc::new(addr_tx);
        if dev.ip.is_none() {
            self.wanted.push(seek::Wanted {
                id: dev.id.clone(),
                name: dev.name.trim().to_owned(),
                key,
                address: Arc::clone(&addr_tx),
            });
        }
        #[cfg(test)]
        let test_wire = build.fixture.wire.as_ref().and_then(|w| w.node(&dev.id));
        #[cfg(test)]
        build
            .fixture
            .wire
            .as_ref()
            .expect("fixture before address")
            .address(
                &dev.id,
                Arc::clone(&addr_tx),
                dev.ip.is_some() && dev.version.is_some(),
            );
        let (order_tx, order_rx) = mpsc::channel(8);
        let index = self.devices.len();
        self.addresses.insert(dev.id.clone(), Arc::clone(&addr_tx));
        let ready = Arc::new(AtomicBool::new(false));
        let incarnation = Arc::new(AtomicU64::new(1));
        self.orders.insert(
            id.clone(),
            Target {
                index,
                sender: order_tx,
                credits: orders::credits(),
                address: Arc::clone(&addr_tx),
                ready: Arc::clone(&ready),
                incarnation: Arc::clone(&incarnation),
            },
        );
        self.devices.push((id, Arc::clone(&dev)));
        tasks.spawn(
            Link {
                index,
                device: dev,
                key,
                address: addr_rx,
                orders: order_rx,
                up: build.up.clone(),
                stopping: build.stopped.clone(),
                ready,
                incarnation,
                endpoints: Arc::clone(build.endpoints),
                publisher: build.ctx.media_publisher(),
                #[cfg(test)]
                observer: build.fixture.wire.clone(),
                #[cfg(test)]
                wire: test_wire,
            }
            .run(),
        );
    }
}
fn configure(
    file: DeviceFile,
    build: &Construction<'_>,
    tasks: &mut tokio::task::JoinSet<()>,
) -> Loaded {
    let mut loaded = Loaded::default();
    for dev in file.devices {
        let silent = dev.gateway.is_some()
            || (dev.ip.is_none() && cloud::SLEEPY.contains(&dev.category.as_str()));
        loaded.silent_seen |= silent;
        if silent && build.cloud {
            let device = dev.device(build.ctx.instance());
            let id = device.id.clone();
            build.ctx.upsert_device(device);
            let dev = Arc::new(dev);
            loaded
                .watched
                .insert(dev.id.clone(), (loaded.devices.len(), Arc::clone(&dev)));
            loaded.devices.push((id, dev));
            continue;
        }
        if dev.gateway.is_none() {
            loaded.local(dev, build, tasks);
        }
    }
    loaded
}

struct Target {
    index: usize,
    sender: mpsc::Sender<Order>,
    credits: Arc<tokio::sync::Semaphore>,
    address: Arc<watch::Sender<Address>>,
    ready: Arc<AtomicBool>,
    incarnation: Arc<AtomicU64>,
}

async fn initialize(
    config: &Config,
    ctx: &mut DriverCtx,
    fixture: &Fixture,
) -> anyhow::Result<Option<(DeviceFile, Option<cloud::Keys>)>> {
    let read = fixture.file(config);
    tokio::pin!(read);
    let bytes = loop {
        tokio::select! {
            command = fixture.next(ctx) => {
                let Some(command) = command else { return Ok(None) };
                fixture_received(fixture, &command); command.reply(Err(orders::unsent()));
            }
            result = &mut read => break result,
        }
    };
    let file = match bytes {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            ctx.wait_for(moli_i18n::tr!(
                "pilotes.tuya.aucun_appareil",
                file = config.devices_file.display()
            ));
            while let Some(command) = fixture.next(ctx).await {
                fixture_received(fixture, &command);
                command.reply(Err(orders::unsent()));
            }
            return Ok(None);
        }
        Err(error) => return Err(error.into()),
    };
    let cloud = fixture_cloud(fixture, config);
    tokio::pin!(cloud);
    let keys = loop {
        tokio::select! {
            command = fixture.next(ctx) => {
                let Some(command) = command else { return Ok(None) };
                fixture_received(fixture, &command); command.reply(Err(orders::unsent()));
            }
            keys = &mut cloud => break keys.or_else(|| stored_keys(ctx)),
        }
    };
    Ok(Some((file, keys)))
}

/// The cloud keys a person gave in the dashboard, filed under this driver.
fn stored_keys(ctx: &DriverCtx) -> Option<cloud::Keys> {
    let id = ctx.secret(cloud::STORED_ID)?;
    let secret = ctx.secret(cloud::STORED_SECRET)?;
    cloud::Keys::new(&id, &secret)
}

/// Orders go to the devices, what they say goes to the hub, until the end.
/// Returns whether cloud keys arrived meanwhile (then the driver restarts).
struct Serving<'a> {
    up: &'a mut mpsc::Receiver<Up>,
    targets: &'a mut HashMap<DeviceId, Target>,
    devices: &'a [(DeviceId, Arc<TuyaDevice>)],
    await_keys: bool,
    tasks: &'a mut tokio::task::JoinSet<()>,
    background: &'a mut tokio::task::JoinSet<()>,
    stopping: &'a watch::Sender<bool>,
}
async fn serve(ctx: &mut DriverCtx, fixture: &Fixture, state: Serving<'_>) -> anyhow::Result<bool> {
    let Serving {
        up,
        targets,
        devices,
        await_keys,
        tasks,
        background,
        stopping,
    } = state;
    let mut look = tokio::time::interval(std::time::Duration::from_secs(20));
    let mut closing = false;
    let mut keys_came = false;
    let mut up_open = true;
    let mut failed = None;
    let mut epochs = vec![0; devices.len()];
    loop {
        #[cfg(test)]
        fixture.wire.as_ref().expect("Up turn observer").up_turn();
        if closing && tasks.is_empty() && background.is_empty() {
            while let Ok(message) = up.try_recv() {
                publish(ctx, devices, message, fixture, &mut epochs);
            }
            break;
        }
        tokio::select! {
            _ = look.tick(), if await_keys && !closing => {
                if stored_keys(ctx).is_some() { keys_came = true; closing = true; }
            }
            command = fixture.next(ctx), if !closing => match command {
                Some(command) => { fixture_received(fixture, &command); dispatch(command, targets, devices, fixture); }
                None => closing = true,
            },
            () = fixture.changed() => {},
            message = up.recv(), if up_open && fixture_up_ready(fixture) => match message {
                Some(message) => publish(ctx, devices, message, fixture, &mut epochs),
                None => up_open = false,
            },
            done = tasks.join_next(), if !tasks.is_empty() => {
                if let Some(Err(error)) = done { failed = Some(error.to_string()); closing = true; }
            }
            done = background.join_next(), if !background.is_empty() => {
                if let Some(Err(error)) = done && !error.is_cancelled() { failed = Some(error.to_string()); closing = true; }
            }
        }
        if closing {
            targets.clear();
            stopping.send_replace(true);
        }
    }
    if let Some(error) = failed {
        anyhow::bail!(error);
    }
    Ok(keys_came)
}

fn publish(
    ctx: &DriverCtx,
    devices: &[(DeviceId, Arc<TuyaDevice>)],
    message: Up,
    fixture: &Fixture,
    epochs: &mut [u64],
) {
    let (index, values, online, ack) = match message {
        Up::State(index, values) => (index, values, None, None),
        Up::Online(index, online) => (index, Vec::new(), Some(online), None),
        Up::Local(local) => {
            #[cfg(test)]
            fixture
                .wire
                .as_ref()
                .expect("raw epoch observer")
                .local_epoch(local.epoch, local.online, &local.values);
            if local.epoch < epochs[local.index] {
                ctx.set_availability(&devices[local.index].0, false);
                tracing::warn!("stale Tuya publication epoch refused");
                let _ = local.published.send(false);
                return;
            }
            epochs[local.index] = local.epoch;
            (
                local.index,
                local.values,
                local.online,
                Some(local.published),
            )
        }
    };
    let id = &devices[index].0;
    if let Some(online) = online {
        ctx.set_availability(id, online);
    }
    for (key, value) in values {
        #[cfg(test)]
        let publication = fixture
            .wire
            .as_ref()
            .expect("Up publication observer")
            .publication_before(id, &key, &value);
        ctx.set_state(id, &key, value);
        #[cfg(test)]
        fixture
            .wire
            .as_ref()
            .expect("Up publication observer")
            .publication_after(publication);
    }
    #[cfg(not(test))]
    let _ = fixture;
    if let Some(ack) = ack {
        let _ = ack.send(true);
    }
}

/// Follows, through the cloud, the devices that never speak on the LAN.
fn start_cloud(
    config: &Config,
    keys: cloud::Keys,
    watched: cloud::Watched,
    up: mpsc::Sender<Up>,
    tasks: &mut tokio::task::JoinSet<()>,
    mut stopped: watch::Receiver<bool>,
) {
    if watched.is_empty() {
        return;
    }
    if let Some(region) = cloud::Region::named(&config.cloud_region) {
        tasks.spawn(async move {
            tokio::select! {
                () = cloud::watch(keys, region, watched, up) => {},
                () = wait_stop(&mut stopped) => {},
            }
        });
    } else {
        tracing::warn!(region = %config.cloud_region, "tuya cloud: unknown region");
    }
}

/// Starts what finds the devices' addresses: their broadcasts, and the
/// search by key for those still without one.
fn locate(
    config: &Config,
    devices: &[(DeviceId, Arc<TuyaDevice>)],
    addresses: HashMap<String, Arc<watch::Sender<Address>>>,
    wanted: Vec<seek::Wanted>,
    tasks: &mut tokio::task::JoinSet<()>,
    endpoints: Arc<orders::Endpoints>,
    stopped: watch::Receiver<bool>,
) {
    // The network is the one the known devices are on.
    let known: HashSet<Ipv4Addr> = devices
        .iter()
        .filter_map(|(_, d)| d.ip.as_deref()?.parse().ok())
        .collect();
    if config.seek
        && !wanted.is_empty()
        && let Some(first) = known.iter().min()
    {
        tasks.spawn(seek::seek(
            seek::neighbours(*first),
            wanted,
            known.clone(),
            endpoints,
            stopped.clone(),
        ));
    }
    if config.discovery {
        let pinned: HashMap<String, bool> = devices
            .iter()
            .map(|(_, d)| (d.id.clone(), d.ip.is_some() && d.version.is_some()))
            .collect();
        tasks.spawn(discover(addresses, pinned, stopped));
    }
}

/// Hands a command to its device's link; the reply comes from the link.
fn dispatch(
    command: moli_runtime::CommandRequest,
    targets: &HashMap<DeviceId, Target>,
    devices: &[(DeviceId, Arc<TuyaDevice>)],
    fixture: &Fixture,
) {
    let Some(target) = targets.get(&command.device.id) else {
        let message = if devices.iter().any(|(id, _)| *id == command.device.id) {
            moli_i18n::tr!("pilotes.tuya.lecture_seule_cloud")
        } else {
            moli_i18n::tr!("pilotes.tuya.appareil_inconnu")
        };
        command.reply(Err(message));
        return;
    };
    let raw = devices[target.index]
        .1
        .dp_by_code(&command.key)
        .and_then(|dp| Some((dp.id, dp.encode(&command.value)?)));
    let Some((dp, raw)) = raw else {
        let message = moli_i18n::tr!("pilotes.tuya.ne_se_regle_pas", point = command.key);
        command.reply(Err(message));
        return;
    };
    let incarnation = target.incarnation.load(Ordering::Acquire);
    if !target.ready.load(Ordering::Acquire) {
        command.reply(Err(orders::unsent()));
        return;
    }
    let Ok(credit) = Arc::clone(&target.credits).try_acquire_owned() else {
        command.reply(Err(moli_i18n::tr!("pilotes.tuya.occupe")));
        return;
    };
    let mut dps = serde_json::Map::new();
    dps.insert(dp.to_string(), raw);
    let order = Order::new(
        command,
        dps,
        credit,
        target.address.borrow().generation,
        incarnation,
    );
    #[cfg(test)]
    let order = order.observed(
        fixture
            .wire
            .as_ref()
            .expect("retained order observer")
            .bridge(),
    );
    #[cfg(not(test))]
    let _ = fixture;
    if !order.ready()
        || !target.ready.load(Ordering::Acquire)
        || target.incarnation.load(Ordering::Acquire) != incarnation
    {
        order.request.reply(Err(orders::unsent()));
        return;
    }
    if let Err(error) = target.sender.try_send(order) {
        error.into_inner().request.reply(Err(orders::unsent()));
    }
}

/// Listens to the devices' broadcasts (3.1–3.3 on 6666/6667, 3.4+ also on
/// 7000) and keeps every device's address and version up to date. Devices
/// with both pinned in the file are left alone. Anyone can broadcast: a
/// device is never spoken to in an older version than it proved, or than
/// its file says (`device::Floor`).
async fn discover(
    addresses: HashMap<String, Arc<watch::Sender<Address>>>,
    pinned: HashMap<String, bool>,
    mut stopped: watch::Receiver<bool>,
) {
    let mut sockets = Vec::new();
    for port in [6666u16, 6667, 7000] {
        match broadcast_socket(port) {
            Ok(socket) => sockets.push(socket),
            Err(e) => tracing::warn!(port, error = %e, "tuya discovery port unavailable"),
        }
    }
    if sockets.is_empty() {
        // Keep the senders: links go on with the addresses they have.
        wait_stop(&mut stopped).await;
        return;
    }
    let mut listeners = tokio::task::JoinSet::new();
    let (found_tx, mut found) = mpsc::channel::<(String, String, Version)>(64);
    for socket in sockets {
        let found_tx = found_tx.clone();
        listeners.spawn(async move {
            let mut buf = vec![0u8; 2048];
            loop {
                let Ok((n, from)) = socket.recv_from(&mut buf).await else {
                    return;
                };
                let Some(json) = protocol::open_broadcast(&buf[..n]) else {
                    continue;
                };
                let (Some(id), Some(version)) = (
                    json.get("gwId").and_then(|v| v.as_str()),
                    json.get("version")
                        .and_then(|v| v.as_str())
                        .and_then(Version::parse),
                ) else {
                    continue;
                };
                // Where the broadcast came from, not what it claims.
                let ip = from.ip().to_string();
                if found_tx.send((id.to_owned(), ip, version)).await.is_err() {
                    return;
                }
            }
        });
    }
    drop(found_tx);
    loop {
        tokio::select! {
            value = found.recv() => match value {
                Some((id, ip, version)) => apply_found(&addresses, &pinned, &id, &ip, version),
                None => break,
            },
            () = wait_stop(&mut stopped) => break,
        }
    }
    listeners.abort_all();
    while listeners.join_next().await.is_some() {}
}

fn apply_found(
    addresses: &HashMap<String, Arc<watch::Sender<Address>>>,
    pinned: &HashMap<String, bool>,
    id: &str,
    ip: &str,
    version: Version,
) {
    if pinned.get(id).copied().unwrap_or(false) {
        return;
    }
    if let Some(sender) = addresses.get(id) {
        sender.send_if_modified(|current| {
            let next = Some((ip.to_owned(), version));
            if current.endpoint == next {
                return false;
            }
            tracing::info!(device = id, ip, ?version, "tuya device found");
            current.set(next)
        });
    }
}

async fn wait_stop(stopped: &mut watch::Receiver<bool>) {
    while !*stopped.borrow() {
        if stopped.changed().await.is_err() {
            break;
        }
    }
}

/// Shared with anything else listening (Home Assistant's localtuya):
/// broadcasts reach every socket bound with SO_REUSEPORT.
fn broadcast_socket(port: u16) -> std::io::Result<UdpSocket> {
    let socket = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::DGRAM, None)?;
    socket.set_reuse_address(true)?;
    #[cfg(unix)]
    socket.set_reuse_port(true)?;
    socket.set_broadcast(true)?;
    socket.set_nonblocking(true)?;
    socket.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)).into())?;
    UdpSocket::from_std(socket.into())
}

// ---- import ------------------------------------------------------------------

/// What the import script sends: devices with their local key.
#[derive(Debug, Deserialize)]
pub struct ImportFile {
    pub devices: Vec<ImportDevice>,
}

#[derive(Deserialize)]
pub struct ImportDevice {
    #[serde(flatten)]
    pub device: TuyaDevice,
    #[serde(default)]
    pub local_key: Option<String>,
}

impl std::fmt::Debug for ImportDevice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImportDevice")
            .field("device", &self.device)
            .field("local_key", &self.local_key.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

/// The device file after an import, and the keys to store. Hand-edited
/// fields (`ip`, `version`, `room`) of known devices are kept.
#[must_use]
pub fn merge_import(
    import: ImportFile,
    existing: Option<DeviceFile>,
) -> (DeviceFile, Vec<(String, String)>) {
    let previous: HashMap<String, TuyaDevice> = existing
        .map(|f| f.devices.into_iter().map(|d| (d.id.clone(), d)).collect())
        .unwrap_or_default();
    let mut keys = Vec::new();
    let devices = import
        .devices
        .into_iter()
        .map(
            |ImportDevice {
                 mut device,
                 local_key,
             }| {
                if let Some(key) = local_key.filter(|k| parse_key(k).is_some()) {
                    keys.push((key_name(&device.id), key));
                }
                if let Some(old) = previous.get(&device.id) {
                    device.ip = device.ip.or_else(|| old.ip.clone());
                    device.version = device.version.or(old.version);
                    device.room = device.room.or_else(|| old.room.clone());
                }
                device
            },
        )
        .collect();
    (DeviceFile { devices }, keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_keep_hand_edits_and_separate_keys() {
        let import: ImportFile = serde_json::from_value(serde_json::json!({
            "devices": [
                { "id": "a", "name": "Salon", "local_key": "0123456789abcdef", "dps": [] },
                { "id": "b", "name": "Volet", "local_key": "short", "dps": [] },
            ]
        }))
        .unwrap();
        let existing =
            DeviceFile {
                devices: vec![serde_json::from_value(serde_json::json!({
                "id": "b", "name": "Volet", "room": "Chambre à coucher", "ip": "192.168.0.13"
            }))
            .unwrap()],
            };
        let (file, keys) = merge_import(import, Some(existing));
        assert_eq!(
            keys,
            vec![("key-a".to_owned(), "0123456789abcdef".to_owned())]
        );
        assert_eq!(file.devices[1].room.as_deref(), Some("Chambre à coucher"));
        assert_eq!(file.devices[1].ip.as_deref(), Some("192.168.0.13"));
        let text = serde_json::to_string(&file).unwrap();
        assert!(
            !text.contains("0123456789abcdef"),
            "no key in the device file"
        );
    }
}
