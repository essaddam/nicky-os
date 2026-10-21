//! Re-execute only this fixture's worker, wait for a durable barrier, then kill it.
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
static NEXT: AtomicU64 = AtomicU64::new(0);
pub struct Directory(pub PathBuf);
impl Directory {
    pub fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "moli-c2-kill-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}
pub struct Worker(Child);
impl Worker {
    pub fn start(phase: &str, directory: &Path) -> Self {
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "crash_worker", "--nocapture", "--test-threads=1"])
            .env_clear()
            .env("MOLI_C2_CRASH_PHASE", phase)
            .env("MOLI_C2_CRASH_DIR", directory)
            .env("TURSO_TMPDIR", directory)
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let mut worker = Self(child);
        let deadline = Instant::now() + Duration::from_secs(10);
        while !directory.join("barrier").exists() {
            if let Some(status) = worker.0.try_wait().unwrap() {
                panic!("crash worker exited before its barrier: {status}");
            }
            assert!(
                Instant::now() < deadline,
                "crash worker never reached its barrier"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        worker
    }
    pub fn kill(&mut self) {
        self.0.kill().unwrap();
        let status = self.0.wait().unwrap();
        assert!(!status.success());
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt as _;
            assert_eq!(status.signal(), Some(9));
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
pub fn phase() -> Option<(String, PathBuf)> {
    Some((
        std::env::var("MOLI_C2_CRASH_PHASE").ok()?,
        std::env::var_os("MOLI_C2_CRASH_DIR")?.into(),
    ))
}
pub fn barrier(directory: &Path) -> ! {
    let marker = directory.join("barrier");
    std::fs::write(&marker, b"ready").unwrap();
    std::fs::File::open(marker).unwrap().sync_all().unwrap();
    loop {
        std::thread::park();
    }
}
