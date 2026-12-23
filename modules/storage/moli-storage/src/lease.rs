//! Keep the process lease while the database itself is closed for atomic replacement.
use std::fs::File;
#[cfg(unix)]
use std::fs::OpenOptions;
use std::path::Path;

use crate::StorageError;

#[cfg(unix)]
pub(crate) fn acquire(path: &Path) -> Result<File, StorageError> {
    let mut name = path.as_os_str().to_owned();
    name.push(".moli-writer-lease");
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(Path::new(&name))?;
    rustix::fs::flock(&file, rustix::fs::FlockOperation::NonBlockingLockExclusive)
        .map_err(std::io::Error::from)?;
    Ok(file)
}

#[cfg(not(unix))]
pub(crate) fn acquire(_path: &Path) -> Result<File, StorageError> {
    Err(StorageError::Invalid(
        "recent_writer_lease_unsupported".into(),
    ))
}
