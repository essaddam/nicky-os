//! Stable-inode leases: writers share, offline maintenance excludes them all.

use std::fs::File;
use std::path::{Path, PathBuf};

use anyhow::ensure;

use super::files::{directory, metadata, private_dir};

pub(super) const LOCK: &str = ".moli-storage.lock";
pub(super) const MARKER: &str = ".moli-restore-in-progress";

pub struct StorageLease {
    _file: File,
    pub(super) root: PathBuf,
}

impl StorageLease {
    /// A process holding this lease may write, but cannot run during maintenance.
    pub fn writer(root: &Path) -> anyhow::Result<Self> {
        Self::acquire(root, false)
    }

    pub(super) fn exclusive(root: &Path) -> anyhow::Result<Self> {
        Self::acquire(root, true)
    }

    fn acquire(root: &Path, exclusive: bool) -> anyhow::Result<Self> {
        if metadata(root)?.is_none() {
            std::fs::create_dir_all(
                root.parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(Path::new(".")),
            )?;
            private_dir(root)?;
        }
        directory(root)?;
        #[cfg(unix)]
        let file = {
            use rustix::fs::{FlockOperation, Mode, OFlags, flock, open};
            let fd = open(
                root.join(LOCK),
                OFlags::RDWR
                    | OFlags::CREATE
                    | OFlags::NOFOLLOW
                    | OFlags::CLOEXEC
                    | OFlags::NONBLOCK,
                Mode::RUSR | Mode::WUSR,
            )?;
            let file = File::from(fd);
            ensure!(
                file.metadata()?.is_file(),
                "{}",
                moli_i18n::tr!("backup.invalid")
            );
            let operation = if exclusive {
                FlockOperation::NonBlockingLockExclusive
            } else {
                FlockOperation::NonBlockingLockShared
            };
            flock(&file, operation)
                .map_err(|_| anyhow::anyhow!(moli_i18n::tr!("backup.active")))?;
            file
        };
        #[cfg(not(unix))]
        let file: File = {
            let _ = exclusive;
            anyhow::bail!("{}", moli_i18n::tr!("backup.platform"));
        };
        ensure!(
            metadata(&root.join(MARKER))?.is_none(),
            "{}",
            moli_i18n::tr!("backup.interrupted", path = root.display())
        );
        Ok(Self {
            _file: file,
            root: root.canonicalize()?,
        })
    }

    /// Config was read before taking the lease: never start with a stale guard.
    pub fn covers(&self, root: &Path) -> anyhow::Result<bool> {
        Ok(super::files::resolved(root)? == self.root)
    }
}
