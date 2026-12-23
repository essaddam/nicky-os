//! A new, verified standalone snapshot, published without replacing an existing file.
use crate::{HotStore, StorageError};
use ring::rand::{SecureRandom as _, SystemRandom};
use std::fs::{DirBuilder, File};
use std::path::{Path, PathBuf};
use std::sync::PoisonError;

struct Staging(PathBuf);
impl Staging {
    fn new(parent: &Path) -> Result<Self, StorageError> {
        let mut bytes = [0_u8; 16];
        SystemRandom::new()
            .fill(&mut bytes)
            .map_err(|_| StorageError::Invalid("snapshot_entropy_unavailable".into()))?;
        let path = parent.join(format!(
            ".moli-snapshot-{:032x}",
            u128::from_ne_bytes(bytes)
        ));
        let mut builder = DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            builder.mode(0o700);
        }
        builder.create(&path)?;
        Ok(Self(path))
    }
    fn file(&self) -> PathBuf {
        self.0.join("moli.db")
    }
}
impl Drop for Staging {
    fn drop(&mut self) {
        for name in ["moli.db", "moli.db-wal", "moli.db-shm"] {
            let _ = std::fs::remove_file(self.0.join(name));
        }
        let _ = std::fs::remove_dir(&self.0);
    }
}
impl HotStore {
    /// Only the process holding the writer may snapshot a live recent database.
    pub fn snapshot(&self, target: &Path) -> Result<(), StorageError> {
        let parent = target
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let staging = Staging::new(parent)?;
        let staged = staging.file();
        let filename = staged
            .to_str()
            .ok_or_else(|| StorageError::Invalid("snapshot_path_not_unicode".into()))?;
        {
            let writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
            // Turso accepts a literal only; quote it as data, never as an SQL fragment.
            writer.execute_batch(&format!("VACUUM INTO '{}'", filename.replace('\'', "''")))?;
        }
        let file = File::open(&staged)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        file.sync_all()?;
        let check = rusqlite::Connection::open_with_flags(
            &staged,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        let integrity: String = check.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
        if integrity != "ok" {
            return Err(StorageError::Invalid("snapshot_integrity_failed".into()));
        }
        drop(check);
        // Both names are on the same volume; hard_link atomically refuses any existing target.
        std::fs::hard_link(&staged, target)?;
        File::open(parent)?.sync_all()?;
        Ok(())
    }
}
