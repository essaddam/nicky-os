//! Closed inventory and private filesystem operations shared by the transaction.

use std::fmt::Write as _;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail, ensure};
use ring::digest::{Context, SHA256};

/// The recent file is SQLite-compatible: with every writer excluded, it is
/// copied and checked exactly like the two others.
pub(super) const RECENT: &str = "moli.db";
pub(super) const DATABASES: [&str; 3] = ["history.db", "energy.db", RECENT];
pub(super) const FILES: [&str; 29] = [
    "moli.toml",
    "plan.json",
    "phones.json",
    "secrets.enc",
    "labels.toml",
    "home.json",
    "tuya.json",
    "automations.json",
    "automation-runs.jsonl",
    "button-occurrences.json",
    "automation-occurrences.json",
    "helper-counters.json",
    "helper-datetimes.json",
    "helper-timers.json",
    "dependencies.json",
    "migration.json",
    "durations.json",
    "journal.jsonl",
    "journal.jsonl.1",
    "state.json",
    "trusted-profiles.toml",
    "perf.jsonl",
    "bench.json",
    "assistant-exchanges.jsonl",
    "alarm.json",
    "alarm-profiles.json",
    "people.json",
    "settings.json",
    "assistant.json",
];

pub(super) fn known_name(name: &str) -> bool {
    fixed_name(name)
        || name
            .strip_prefix("plan/")
            .is_some_and(moli_api::plan_image_name_ok)
}

pub(super) fn fixed_name(name: &str) -> bool {
    FILES.contains(&name) || DATABASES.contains(&name)
}

pub(super) fn metadata(path: &Path) -> anyhow::Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => {
            Err(error).with_context(|| moli_i18n::tr!("backup.path", path = path.display()))
        }
    }
}

pub(super) fn directory(path: &Path) -> anyhow::Result<()> {
    ensure!(
        metadata(path)?.is_some_and(|m| m.is_dir()),
        "{}",
        moli_i18n::tr!("backup.path", path = path.display())
    );
    Ok(())
}

pub(super) fn regular(path: &Path) -> anyhow::Result<()> {
    ensure!(
        metadata(path)?.is_some_and(|m| m.is_file()),
        "{}",
        moli_i18n::tr!("backup.path", path = path.display())
    );
    Ok(())
}

pub(super) fn open_read(path: &Path) -> anyhow::Result<File> {
    regular(path)?;
    #[cfg(unix)]
    {
        use rustix::fs::{Mode, OFlags, open};
        Ok(File::from(open(
            path,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )?))
    }
    #[cfg(not(unix))]
    {
        Ok(File::open(path)?)
    }
}

pub(super) fn private_dir(path: &Path) -> anyhow::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)?;
    Ok(())
}

pub(super) fn create_file(path: &Path) -> anyhow::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    Ok(options.open(path)?)
}

pub(super) fn sync_dir(path: &Path) -> anyhow::Result<()> {
    File::open(path)?.sync_all()?;
    Ok(())
}

pub(super) fn private_file(path: &Path) -> anyhow::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    let _ = path;
    Ok(())
}

pub(super) fn digest(path: &Path) -> anyhow::Result<(u64, String)> {
    let mut source = open_read(path)?;
    let mut hash = Context::new(&SHA256);
    let mut size = 0;
    let mut bytes = [0_u8; 8192];
    loop {
        let read = source.read(&mut bytes)?;
        if read == 0 {
            break;
        }
        hash.update(&bytes[..read]);
        size += read as u64;
    }
    let mut hex = String::with_capacity(64);
    for byte in hash.finish().as_ref() {
        let _ = write!(hex, "{byte:02x}");
    }
    Ok((size, hex))
}

pub(super) fn copy(source: &Path, target: &Path) -> anyhow::Result<()> {
    let mut source = open_read(source)?;
    let mut target = create_file(target)?;
    std::io::copy(&mut source, &mut target)?;
    target.sync_all()?;
    Ok(())
}

pub(super) fn write(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let mut file = create_file(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

pub(super) fn resolved(path: &Path) -> anyhow::Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    if metadata(&absolute)?.is_some() {
        ensure!(
            !fs::symlink_metadata(&absolute)?.is_symlink(),
            "{}",
            moli_i18n::tr!("backup.path", path = path.display())
        );
        return Ok(absolute.canonicalize()?);
    }
    let parent = absolute
        .parent()
        .context(moli_i18n::tr!("backup.path", path = path.display()))?;
    let name = absolute
        .file_name()
        .context(moli_i18n::tr!("backup.path", path = path.display()))?;
    Ok(resolved(parent)?.join(name))
}

pub(super) fn separate(data: &Path, archive: &Path) -> anyhow::Result<()> {
    let data = resolved(data)?;
    let archive = resolved(archive)?;
    ensure!(
        !data.starts_with(&archive) && !archive.starts_with(&data),
        "{}",
        moli_i18n::tr!("backup.overlap")
    );
    Ok(())
}

pub(super) struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(parent: &Path, prefix: &str) -> anyhow::Result<Self> {
        use ring::rand::SecureRandom as _;
        let mut random = [0_u8; 16];
        ring::rand::SystemRandom::new()
            .fill(&mut random)
            .map_err(|_| anyhow::anyhow!(moli_i18n::tr!("backup.random")))?;
        let id = u128::from_le_bytes(random);
        let path = parent.join(format!(".moli-{prefix}-{id:032x}"));
        private_dir(&path)?;
        Ok(Self(path))
    }
    pub fn keep(self) -> PathBuf {
        let path = self.0.clone();
        std::mem::forget(self);
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(super) fn source_names(root: &Path) -> anyhow::Result<Vec<String>> {
    directory(root)?;
    let mut names = Vec::new();
    for name in FILES.into_iter().chain(DATABASES) {
        if metadata(&root.join(name))?.is_some() {
            regular(&root.join(name))?;
            names.push(name.to_owned());
        }
    }
    let plan = root.join("plan");
    if metadata(&plan)?.is_some() {
        directory(&plan)?;
        for entry in fs::read_dir(plan)? {
            let entry = entry?;
            if let Some(name) = entry
                .file_name()
                .to_str()
                .filter(|n| moli_api::plan_image_name_ok(n))
            {
                regular(&entry.path())?;
                names.push(format!("plan/{name}"));
            }
        }
    }
    names.sort();
    Ok(names)
}

pub(super) fn archive_names(root: &Path) -> anyhow::Result<Vec<String>> {
    directory(root)?;
    let mut names = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!(moli_i18n::tr!("backup.invalid")))?;
        if name == "manifest.json" {
            regular(&entry.path())?;
        } else if name == "plan" {
            directory(&entry.path())?;
            for image in fs::read_dir(entry.path())? {
                let image = image?;
                let name = image
                    .file_name()
                    .into_string()
                    .map_err(|_| anyhow::anyhow!(moli_i18n::tr!("backup.invalid")))?;
                ensure!(
                    moli_api::plan_image_name_ok(&name),
                    "{}",
                    moli_i18n::tr!("backup.invalid")
                );
                regular(&image.path())?;
                names.push(format!("plan/{name}"));
            }
        } else if known_name(&name) {
            regular(&entry.path())?;
            names.push(name);
        } else {
            bail!("{}", moli_i18n::tr!("backup.invalid"));
        }
    }
    names.sort();
    Ok(names)
}
