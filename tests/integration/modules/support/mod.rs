pub mod http;
pub mod transit;
pub mod ws;
use serde_json::Value;
use std::{
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::Duration,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
// Readiness follows the descriptor, not a property of one integration.
// Occurrences have no stored value; availability is checked by the fault tests.
fn device_state_ready(row: &Value) -> bool {
    let (Some(points), Some(state)) = (row["points"].as_array(), row["state"].as_object()) else {
        return false;
    };
    points.iter().all(|point| {
        match point["access"]["read"].as_bool() {
            Some(false) => return true,
            Some(true) => {}
            None => return false,
        }
        let Ok(kind) = serde_json::from_value::<moli_core::Kind>(point["kind"].clone()) else {
            return false;
        };
        kind.is_occurrence()
            || point["key"].as_str().is_some_and(|key| {
                state
                    .get(key)
                    .is_some_and(|sample| sample.get("value").is_some())
            })
    })
}

pub struct Assembly {
    pub child: Child,
    pub children: Vec<Value>,
    reader: Option<std::thread::JoinHandle<()>>,
    lines: Option<mpsc::Receiver<String>>,
    dir: PathBuf,
    port: u16,
    cookie: String,
    collected: bool,
}
impl Assembly {
    pub async fn start(mode: moli_modules::plan::Mode) -> Self {
        Self::start_options(mode, true, false, "ariston").await
    }
    pub async fn disabled() -> Self {
        Self::start_options(moli_modules::plan::Mode::Merged, false, false, "ariston").await
    }
    pub async fn durable() -> Self {
        Self::start_options(moli_modules::plan::Mode::Grouped, true, true, "ariston").await
    }
    pub async fn synthetic(mode: moli_modules::plan::Mode) -> Self {
        Self::start_options(mode, true, false, "synthetic").await
    }
    async fn start_options(
        mode: moli_modules::plan::Mode,
        enabled: bool,
        durable: bool,
        second_kind: &str,
    ) -> Self {
        let bins = PathBuf::from(
            std::env::var_os("MOLI_V7_BIN_DIR")
                .expect("allocated product binary directory required"),
        );
        for name in ["moli-os", "moli-master", "moli-module-host"] {
            assert!(bins.join(name).is_file());
        }
        let dir = std::env::temp_dir().join(format!(
            "moli-v7-assembly-{}",
            moli_modules::wire::nonce().unwrap()
        ));
        std::fs::create_dir(&dir).unwrap();
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = socket.local_addr().unwrap().port();
        drop(socket);
        let mode = match mode {
            moli_modules::plan::Mode::Merged => "merged",
            moli_modules::plan::Mode::Grouped => "grouped",
            moli_modules::plan::Mode::Isolated => "isolated",
        };
        let data = toml::Value::String(dir.join("data").to_string_lossy().into_owned());
        let config = format!(
            "[server]\nlisten='127.0.0.1:{port}'\ndata_dir={data}\n[modules]\nmode='{mode}'\n[[modules.modules]]\nid='fixture_one'\nkind='ariston'\nsource_ref='synthetic_one'\nenabled={enabled}\n[[modules.modules]]\nid='fixture_two'\nkind='{second_kind}'\nsource_ref='synthetic_two'\nenabled={enabled}\n[[modules.groups]]\nid='shared'\nmodules=['fixture_one','fixture_two']\n"
        );
        let config = if durable {
            config.replace("[modules]", "[energy]\n[[energy.periodic]]\nid='durable_delta'\nname='Synthetic durable delta'\ncycle='day'\n[energy.periodic.delta]\nproducer='synthetic_durable'\n\n[modules]")
        } else {
            config
        };
        std::fs::write(dir.join("moli.toml"), config).unwrap();
        let child = Command::new(bins.join("moli-os"))
            .args(["--config", dir.join("moli.toml").to_str().unwrap(), "serve"])
            .env_remove("MOLI_MASTER_KEY")
            .env_remove("MOLI_MASTER_KEY_FILE")
            .env("MOLI_UI_PIN", "482915")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let mut assembly = Self {
            child,
            children: Vec::new(),
            reader: None,
            lines: None,
            dir,
            port,
            cookie: String::new(),
            collected: false,
        };
        assembly.start_reader();
        let count = if enabled {
            match mode {
                "merged" => 1,
                "grouped" => 3,
                _ => 4,
            }
        } else {
            1
        };
        let started = std::time::Instant::now();
        while assembly.children.len() < count {
            assert!(
                started.elapsed() < Duration::from_secs(15),
                "master readiness deadline"
            );
            let line = match assembly
                .lines
                .as_ref()
                .unwrap()
                .recv_timeout(Duration::from_secs(1))
            {
                Ok(line) => line,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(error) => panic!("master readiness stream: {error}"),
            };
            if let Some(json) = line.strip_prefix("MOLI_V7_CHILD ") {
                assembly.children.push(serde_json::from_str(json).unwrap());
            }
        }
        assembly.login().await;
        if enabled {
            let _ = assembly.devices().await;
        }
        assembly
    }
    fn start_reader(&mut self) {
        let mut output = self.child.stdout.take().unwrap();
        let (send, receive) = mpsc::sync_channel(64);
        self.reader = Some(std::thread::spawn(move || {
            use std::io::Read;
            let mut line = Vec::new();
            let mut byte = [0u8];
            while output.read(&mut byte).unwrap_or(0) == 1 {
                if byte[0] == b'\n' {
                    if let Ok(text) = String::from_utf8(std::mem::take(&mut line))
                        && send.send(text).is_err()
                    {
                        break;
                    }
                } else {
                    if line.len() >= 4096 {
                        break;
                    }
                    line.push(byte[0]);
                }
            }
        }));
        self.lines = Some(receive);
    }
    pub async fn login(&mut self) {
        let body = r#"{"pin":"482915"}"#;
        let mut stream = tokio::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, self.port))
            .await
            .unwrap();
        stream.write_all(format!("POST /api/session HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",self.port,body.len()).as_bytes()).await.unwrap();
        let mut bytes = Vec::new();
        tokio::time::timeout(
            Duration::from_secs(3),
            stream.take(8192).read_to_end(&mut bytes),
        )
        .await
        .unwrap()
        .unwrap();
        let text = String::from_utf8(bytes).unwrap();
        self.cookie = text
            .lines()
            .find_map(|line| {
                line.strip_prefix("set-cookie: ")
                    .or_else(|| line.strip_prefix("Set-Cookie: "))
            })
            .expect("synthetic PIN session")
            .split(';')
            .next()
            .unwrap()
            .into();
    }
    pub fn port(&self) -> u16 {
        self.port
    }
    pub fn cookie(&self) -> &str {
        &self.cookie
    }
    pub fn directory(&self) -> &std::path::Path {
        &self.dir
    }
    pub async fn observer(&self) -> anyhow::Result<ws::Observer> {
        tokio::time::timeout(
            Duration::from_secs(10),
            ws::Observer::open(self.port, &self.cookie, &["fixture_one", "fixture_two"]),
        )
        .await?
    }
    pub async fn request(
        &self,
        method: &str,
        path: &str,
        body: &str,
    ) -> anyhow::Result<(u16, String, Value)> {
        http::request(self.port, &self.cookie, method, path, body).await
    }
    pub async fn get(&self, path: &str) -> Value {
        let mut stream = tokio::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, self.port))
            .await
            .unwrap();
        stream.write_all(format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nCookie: {}\r\nConnection: close\r\n\r\n",self.port,self.cookie).as_bytes()).await.unwrap();
        let mut bytes = Vec::new();
        tokio::time::timeout(
            Duration::from_secs(3),
            stream.take(1024 * 1024).read_to_end(&mut bytes),
        )
        .await
        .unwrap()
        .unwrap();
        let text = String::from_utf8(bytes).unwrap();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        assert!(head.starts_with("HTTP/1.1 200"));
        serde_json::from_str(body).unwrap()
    }
    pub async fn devices(&self) -> Value {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let data = self.get("/api/devices").await;
                let rows = data
                    .get("devices")
                    .expect("the devices endpoint returns a Snapshot")
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|row| {
                        matches!(
                            row["instance"].as_str(),
                            Some("fixture_one" | "fixture_two")
                        )
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                if rows.len() == 2 && rows.iter().all(device_state_ready) {
                    return Value::Array(rows);
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap()
    }
    pub async fn wait_unavailable(&self) -> Value {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let data = self.devices().await;
                if data
                    .as_array()
                    .is_some_and(|rows| rows.iter().any(|row| row["online"] == false))
                {
                    return data;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap()
    }
    pub async fn restarted(&mut self, role: &str, previous: u64) -> Value {
        tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                while let Ok(line) = self.lines.as_ref().unwrap().try_recv() {
                    if let Some(json) = line.strip_prefix("MOLI_V7_CHILD ") {
                        let child: Value = serde_json::from_str(json).unwrap();
                        self.children.push(child.clone());
                        if child["role"] == role && child["pid"] != previous {
                            return child;
                        }
                    }
                }
                assert!(
                    self.child.try_wait().unwrap().is_none(),
                    "master exited during recovery"
                );
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("bounded process recovery")
    }
    pub async fn healthy_again(&mut self) -> Value {
        // A core restart drops owner sessions. Reauthenticate on the new core.
        tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                if let Ok(stream) =
                    tokio::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, self.port)).await
                {
                    drop(stream);
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        self.login().await;
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let data = self.devices().await;
                if data
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|device| device["online"] == true)
                {
                    return data;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("fixtures recover availability")
    }
    pub fn signal_owned(&self, pid: u64) {
        self.signal_owned_role(pid, "host");
    }
    pub fn signal_owned_role(&self, pid: u64, role: &str) {
        assert!(
            self.children
                .iter()
                .any(|child| child["pid"] == pid && child["role"] == role)
        );
        #[cfg(target_os = "linux")]
        {
            let descriptor = rustix::process::pidfd_open(
                rustix::process::Pid::from_raw(i32::try_from(pid).unwrap()).unwrap(),
                rustix::process::PidfdFlags::empty(),
            )
            .unwrap();
            let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
            let parent = status
                .lines()
                .find_map(|line| line.strip_prefix("PPid:"))
                .unwrap()
                .trim()
                .parse::<u32>()
                .unwrap();
            assert_eq!(parent, self.child.id());
            assert_eq!(
                std::fs::read_link(format!("/proc/{pid}/exe"))
                    .unwrap()
                    .file_name()
                    .unwrap(),
                if role == "core" {
                    "moli-os"
                } else {
                    "moli-module-host"
                }
            );
            rustix::process::pidfd_send_signal(&descriptor, rustix::process::Signal::KILL).unwrap();
        }
        #[cfg(not(target_os = "linux"))]
        panic!("owned-grandchild fault witness requires Linux pidfd");
    }
    pub fn request_stop(&self) -> anyhow::Result<()> {
        #[cfg(unix)]
        {
            let pid = rustix::process::Pid::from_raw(i32::try_from(self.child.id())?)
                .ok_or_else(|| anyhow::anyhow!("invalid owned master PID"))?;
            rustix::process::kill_process(pid, rustix::process::Signal::TERM)?;
            Ok(())
        }
        #[cfg(not(unix))]
        {
            Err(anyhow::anyhow!("Unix process contract required"))
        }
    }
    fn collect(&mut self) -> std::io::Result<std::process::ExitStatus> {
        #[cfg(unix)]
        if self.child.try_wait()?.is_none()
            && let Some(pid) =
                rustix::process::Pid::from_raw(i32::try_from(self.child.id()).unwrap())
        {
            let _ = rustix::process::kill_process(pid, rustix::process::Signal::TERM);
        }
        let status = self.child.wait()?;
        self.collected = true;
        self.lines.take();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
        Ok(status)
    }
    pub fn collect_retaining(mut self) -> std::io::Result<(std::process::ExitStatus, PathBuf)> {
        let status = self.collect()?;
        Ok((status, self.dir.clone()))
    }
    pub fn stop(mut self) {
        let status = self.collect().unwrap();
        std::fs::remove_dir_all(&self.dir).unwrap();
        assert!(status.success());
    }
}
impl Drop for Assembly {
    fn drop(&mut self) {
        if !self.collected {
            let _ = self.collect();
            eprintln!(
                "synthetic failure artifacts retained: {}",
                self.dir.display()
            );
        }
    }
}
pub fn canonical(value: &Value) -> Vec<Value> {
    let mut rows=value.as_array().unwrap().iter().map(|device|serde_json::json!({"id":device["id"],"instance":device["instance"],"points":device["points"].as_array().unwrap().iter().map(|point|serde_json::json!({"key":point["key"],"kind":point["kind"],"catalogue":point["catalogue"],"version":point["version"],"codes":point["codes"],"value":device["state"][point["key"].as_str().unwrap()]["value"]})).collect::<Vec<_>>()})).collect::<Vec<_>>();
    rows.sort_by_key(|row| row["id"].as_str().unwrap().to_owned());
    rows
}

impl std::fmt::Debug for Assembly {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Assembly").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod readiness_tests {
    use super::*;
    async fn observed_device(kind: &str) -> Value {
        let mut module = moli_modules::ModuleContext::new(
            moli_modules::Module {
                id: "readiness".into(),
                kind: kind.into(),
                enabled: true,
                source_ref: "fixture".into(),
            },
            moli_modules::wire::nonce().unwrap(),
        )
        .unwrap();
        let device = module.description().unwrap().devices.remove(0);
        let mut row = serde_json::to_value(device).unwrap();
        let mut state = serde_json::Map::new();
        for frame in module.observations(0).await.unwrap() {
            if let moli_modules::wire::Frame::Observe { point, value, .. } = frame {
                let (_, key) = point.split().unwrap();
                state.insert(key.to_owned(), serde_json::json!({"value":value,"ts":0}));
            }
        }
        row["state"] = Value::Object(state);
        row["online"] = Value::Bool(false);
        row
    }
    #[tokio::test]
    async fn readiness_accepts_observed_devices_from_both_public_fixture_types() {
        for kind in ["ariston", "synthetic"] {
            let row = observed_device(kind).await;
            assert!(
                device_state_ready(&row),
                "declared observed values must suffice for {kind}"
            );
        }
    }
    #[tokio::test]
    async fn readiness_waits_for_each_declared_value_without_requiring_occurrence_state() {
        let mut row = observed_device("synthetic").await;
        assert!(row["state"].get("press").is_none());
        assert!(device_state_ready(&row));
        let sample = row["state"]
            .as_object_mut()
            .unwrap()
            .remove("color.x")
            .unwrap();
        assert!(!device_state_ready(&row));
        row["state"]["color.x"] = sample;
        row["state"]["on"]["value"] = Value::Null;
        assert!(
            device_state_ready(&row),
            "an observed unknown is not a missing sample"
        );
        row["state"]["on"] = serde_json::json!({"ts":0});
        assert!(!device_state_ready(&row));
    }
}
