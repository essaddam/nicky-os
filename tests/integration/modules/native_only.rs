//! Native-only process lifetime: no ported module owns the private service sender.
use super::support;
use anyhow::{Context as _, Result, ensure};
use moli_modules::{fixtures::synthetic::Synthetic, wire::nonce};
use serde_json::{Value, json};
use std::{
    fs::File,
    path::PathBuf,
    process::{Child, Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

struct NativeOnly {
    child: Child,
    directory: PathBuf,
    port: u16,
    collected: bool,
}
impl NativeOnly {
    fn start(mode: &str) -> Result<Self> {
        let bins = PathBuf::from(
            std::env::var_os("MOLI_V7_BIN_DIR")
                .context("allocated product binary directory required")?,
        );
        for binary in ["moli-os", "moli-master", "moli-module-host"] {
            ensure!(bins.join(binary).is_file(), "missing allocated {binary}");
        }
        let directory = std::env::temp_dir().join(format!("moli-native-only-{mode}-{}", nonce()?));
        std::fs::create_dir(&directory)?;
        eprintln!("NATIVE_ONLY_ARTIFACTS {mode} {}", directory.display());
        let port = std::net::TcpListener::bind("127.0.0.1:0")?
            .local_addr()?
            .port();
        let mut device = serde_json::to_value(Synthetic::new("native_only").device("device"))?;
        device["state"] = json!({"on":false});
        let fixture = directory.join("native.json");
        std::fs::write(&fixture, serde_json::to_vec(&json!({"devices":[device]}))?)?;
        let data = toml::Value::String(directory.join("data").to_string_lossy().into_owned());
        let fixture = toml::Value::String(fixture.to_string_lossy().into_owned());
        let config = directory.join("moli.toml");
        std::fs::write(
            &config,
            format!(
                "[server]\nlisten='127.0.0.1:{port}'\ndata_dir={data}\ndemo=true\nworker_threads=1\n\
             [modules]\nmode='{mode}'\nmodules=[]\ngroups=[]\n\
             [[driver]]\nid='native_only'\nkind='demo'\n[driver.options]\nfixture={fixture}\n"
            ),
        )?;
        let output = File::create(directory.join("process.log"))?;
        let child = Command::new(bins.join("moli-os"))
            .arg("--config")
            .arg(config)
            .arg("serve")
            .env_remove("MOLI_MASTER_KEY")
            .env_remove("MOLI_MASTER_KEY_FILE")
            .env("MOLI_UI_PIN", "482915")
            .stdin(Stdio::null())
            .stdout(Stdio::from(output.try_clone()?))
            .stderr(Stdio::from(output))
            .spawn()?;
        Ok(Self {
            child,
            directory,
            port,
            collected: false,
        })
    }

    fn check_lifetime(&mut self) -> Result<()> {
        ensure!(
            self.child.try_wait()?.is_none(),
            "owned master exited before Stop"
        );
        self.check_log(false)
    }
    fn check_log(&self, require_core: bool) -> Result<()> {
        let bytes = std::fs::read(self.directory.join("process.log"))?;
        let output = String::from_utf8_lossy(&bytes);
        for marker in [
            "MOLI_V7_EXIT ",
            "MOLI_V7_RESTART ",
            "MOLI_V7_FAILURE ",
            "MOLI_V7_START_FAILED ",
        ] {
            ensure!(
                !output.contains(marker),
                "unexpected process lifecycle marker: {marker}"
            );
        }
        let cores = output
            .split_inclusive('\n')
            .filter(|line| line.ends_with('\n'))
            .filter_map(|line| line.strip_prefix("MOLI_V7_CHILD "))
            .map(serde_json::from_str::<Value>)
            .collect::<std::result::Result<Vec<_>, _>>()?
            .iter()
            .filter(|child| child["role"] == "core")
            .count();
        ensure!(cores <= 1, "core was replaced during native-only startup");
        ensure!(
            !require_core || cores == 1,
            "exactly one owned core must be recorded"
        );
        // The core's journal must cross the master (#179): stderr, not the
        // protocol pipe. Only the supervised core emits this line.
        ensure!(
            !require_core || output.contains("moli-os ready"),
            "core journal not visible under the master"
        );
        Ok(())
    }

    async fn observe(&mut self) -> Result<()> {
        let start = Instant::now();
        loop {
            self.check_lifetime()?;
            if let Ok((code, _, health)) =
                support::http::request(self.port, "", "GET", "/api/health", "").await
            {
                ensure!(
                    code == 200 && health["name"] == "moli-os",
                    "invalid health response"
                );
                break;
            }
            ensure!(
                start.elapsed() < Duration::from_secs(15),
                "native-only health deadline"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let (code, headers, _) =
            support::http::request(self.port, "", "POST", "/api/session", r#"{"pin":"482915"}"#)
                .await?;
        ensure!(code == 200, "synthetic PIN session failed");
        let cookie = headers
            .lines()
            .find_map(|line| {
                line.strip_prefix("set-cookie: ")
                    .or_else(|| line.strip_prefix("Set-Cookie: "))
            })
            .context("missing synthetic PIN cookie")?
            .split(';')
            .next()
            .context("empty PIN cookie")?;
        let mut observed_at = None;
        loop {
            self.check_lifetime()?;
            let (code, _, devices) =
                support::http::request(self.port, cookie, "GET", "/api/devices", "").await?;
            ensure!(code == 200, "devices request failed");
            let sample = support::state_point(&devices, "native_only:device/on");
            // Demo may evolve after its initial fixture; lifetime needs a live
            // typed observation, while the P1/P2 matrix checks sample fidelity.
            if sample.is_some_and(Value::is_boolean) {
                let since = observed_at.get_or_insert_with(Instant::now);
                if since.elapsed() >= Duration::from_secs(2) {
                    return Ok(());
                }
            } else {
                ensure!(observed_at.is_none(), "acquired native boolean disappeared");
            }
            ensure!(
                start.elapsed() < Duration::from_secs(15),
                "native-only state deadline"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    fn collect(&mut self) -> Result<ExitStatus> {
        #[cfg(unix)]
        if self.child.try_wait()?.is_none() {
            let pid = rustix::process::Pid::from_raw(i32::try_from(self.child.id())?)
                .context("invalid owned master PID")?;
            rustix::process::kill_process(pid, rustix::process::Signal::TERM)?;
        }
        #[cfg(not(unix))]
        anyhow::bail!("Unix process contract required");
        let status = self.child.wait()?;
        self.collected = true;
        Ok(status)
    }
}
impl Drop for NativeOnly {
    fn drop(&mut self) {
        if !self.collected {
            if let Err(error) = self.collect() {
                eprintln!("native-only cleanup failed: {error:#}");
            }
            eprintln!(
                "native-only artifacts retained: {}",
                self.directory.display()
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn native_only_demo_keeps_service_worker_until_normal_stop_in_three_topologies() {
    let mut failures = Vec::new();
    for mode in ["merged", "grouped", "isolated"] {
        let mut running = NativeOnly::start(mode).unwrap();
        let observation = tokio::time::timeout(Duration::from_secs(15), running.observe()).await;
        // Always collect the owned master and its children before any assertion.
        let collected = running.collect();
        let lifetime = running.check_log(true);
        let valid = matches!(&observation, Ok(Ok(())))
            && collected.as_ref().is_ok_and(ExitStatus::success)
            && lifetime.is_ok();
        std::fs::write(running.directory.join("result.txt"), format!(
            "mode={mode}\nobservation={observation:?}\ncollection={collected:?}\nlifetime={lifetime:?}\n"
        )).unwrap();
        if !valid {
            failures.push(format!("{mode}: {}", running.directory.display()));
        }
    }
    assert!(
        failures.is_empty(),
        "native-only lifetime failures: {failures:?}"
    );
}
