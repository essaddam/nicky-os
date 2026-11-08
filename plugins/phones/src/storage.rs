//! Private registry files: restrictive creation, then atomic replacement.
use ring::rand::{SecureRandom as _, SystemRandom};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

fn restrict(file: &File) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    let _ = file;
    Ok(())
}

fn restrict_path(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn restrict_legacy(path: &Path) -> io::Result<()> {
    let legacy = path.with_extension("json.tmp");
    match fs::symlink_metadata(&legacy) {
        // The old name is never reused or followed if it is a symbolic link.
        Ok(metadata) if metadata.is_file() => restrict_path(&legacy),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

pub(super) fn open(path: &Path) -> io::Result<Option<File>> {
    restrict_legacy(path)?;
    match fs::metadata(path) {
        Ok(metadata) => {
            if !metadata.is_file() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "registry is not a file",
                ));
            }
            // Restore owner access too, including an existing mode 000 file.
            restrict_path(path)?;
            let file = File::open(path)?;
            restrict(&file)?;
            Ok(Some(file))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub(super) fn temporary(path: &Path) -> io::Result<(PathBuf, File)> {
    let mut nonce = [0; 16];
    SystemRandom::new()
        .fill(&mut nonce)
        .map_err(|_| io::Error::other("private temporary name unavailable"))?;
    let temporary = path.with_extension(format!("json.{}.tmp", super::hex(&nonce)));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(&temporary)?;
    if let Err(error) = restrict(&file) {
        drop(file);
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    Ok((temporary, file))
}

pub(super) fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    restrict_legacy(path)?;
    let (temporary, mut file) = temporary(path)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}
