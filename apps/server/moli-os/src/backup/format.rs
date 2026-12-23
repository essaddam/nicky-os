//! Format 2: a complete inventory, strict decoding and streaming content hashes.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read as _;
use std::path::Path;

use anyhow::{Context as _, ensure};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{MapAccess, Visitor},
};

use super::files::{self, DATABASES, FILES, RECENT};
use super::lease::StorageLease;

const FORMAT: u32 = 2;
const CONSISTENCY: &str = "exclusive-storage-lease-v1";
const MAX_MANIFEST: u64 = 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Manifest {
    format: u32,
    moli_os: String,
    pub taken_ms: u64,
    consistency: String,
    #[serde(deserialize_with = "unique_map")]
    pub files: BTreeMap<String, u64>,
    #[serde(deserialize_with = "unique_map")]
    sha256: BTreeMap<String, String>,
    absent: Vec<String>,
}

fn unique_map<'de, D, T>(deserializer: D) -> Result<BTreeMap<String, T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Unique<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Unique<T> {
        type Value = BTreeMap<String, T>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("unique file names")
        }
        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
            let mut result = BTreeMap::new();
            while let Some((name, entry)) = map.next_entry::<String, T>()? {
                if result.insert(name, entry).is_some() {
                    return Err(serde::de::Error::custom(moli_i18n::tr!("backup.invalid")));
                }
            }
            Ok(result)
        }
    }
    deserializer.deserialize_map(Unique(std::marker::PhantomData))
}

impl Manifest {
    pub fn check_file(&self, root: &Path, name: &str) -> anyhow::Result<()> {
        let (size, hash) = files::digest(&root.join(name))?;
        ensure!(
            self.files.get(name) == Some(&size) && self.sha256.get(name) == Some(&hash),
            "{}",
            moli_i18n::tr!("backup.damaged", name = name)
        );
        Ok(())
    }

    fn validate(&self) -> anyhow::Result<()> {
        ensure!(
            self.format == FORMAT && self.consistency == CONSISTENCY && self.taken_ms > 0,
            "{}",
            moli_i18n::tr!("backup.invalid")
        );
        ensure!(
            self.moli_os == env!("CARGO_PKG_VERSION"),
            "{}",
            moli_i18n::tr!("backup.version", version = &self.moli_os)
        );
        ensure!(
            self.files.keys().eq(self.sha256.keys()),
            "{}",
            moli_i18n::tr!("backup.invalid")
        );
        ensure!(
            self.files.keys().all(|n| files::known_name(n)),
            "{}",
            moli_i18n::tr!("backup.invalid")
        );
        ensure!(
            self.sha256.values().all(|s| s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())),
            "{}",
            moli_i18n::tr!("backup.invalid")
        );
        let mut inventory = BTreeSet::new();
        for name in &self.absent {
            ensure!(
                files::fixed_name(name) && inventory.insert(name.as_str()),
                "{}",
                moli_i18n::tr!("backup.invalid")
            );
        }
        for name in self.files.keys().filter(|n| files::fixed_name(n)) {
            ensure!(
                inventory.insert(name.as_str()),
                "{}",
                moli_i18n::tr!("backup.invalid")
            );
        }
        // The recent file joined this inventory later and is only named when
        // saved: any other omission is a damaged manifest.
        let missing = FILES.len() + DATABASES.len() - inventory.len();
        ensure!(
            missing == 0 || (missing == 1 && !inventory.contains(RECENT)),
            "{}",
            moli_i18n::tr!("backup.invalid")
        );
        Ok(())
    }
}

/// Entire preflight is read-only, including SQLite's immutable read connection.
pub(super) fn verify(dir: &Path) -> anyhow::Result<Manifest> {
    files::directory(dir)?;
    let mut raw = Vec::new();
    files::open_read(&dir.join("manifest.json"))?
        .take(MAX_MANIFEST + 1)
        .read_to_end(&mut raw)?;
    ensure!(
        raw.len() as u64 <= MAX_MANIFEST,
        "{}",
        moli_i18n::tr!("backup.invalid")
    );
    let manifest: Manifest =
        serde_json::from_slice(&raw).context(moli_i18n::tr!("backup.invalid"))?;
    manifest.validate()?;
    ensure!(
        files::archive_names(dir)?.iter().eq(manifest.files.keys()),
        "{}",
        moli_i18n::tr!("backup.invalid")
    );
    for name in manifest.files.keys() {
        manifest.check_file(dir, name)?;
        if DATABASES.contains(&name.as_str()) {
            check_database(&dir.join(name))?;
        }
    }
    Ok(manifest)
}

fn check_database(path: &Path) -> anyhow::Result<()> {
    use std::fmt::Write as _;
    // Percent-encode even '?' and '#': the path must not choose URI options.
    let absolute = path.canonicalize()?;
    let mut uri = String::from("file:");
    for byte in absolute.as_os_str().as_encoded_bytes() {
        let _ = write!(uri, "%{byte:02X}");
    }
    uri.push_str("?immutable=1");
    let db = rusqlite::Connection::open_with_flags(
        uri,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
    )?;
    let result: String = db.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    ensure!(
        result == "ok",
        "{}",
        moli_i18n::tr!("backup.database", path = path.display())
    );
    Ok(())
}

fn source_fingerprint(data: &Path) -> anyhow::Result<BTreeMap<String, (u64, String)>> {
    let mut names = files::source_names(data)?;
    // Committed pages can still be in a WAL after a stopped/crashed process.
    // SHM is a disposable lock index that SQLite itself may create while reading.
    for db in DATABASES {
        let name = format!("{db}-wal");
        if files::metadata(&data.join(&name))?.is_some_and(|m| m.len() > 0) {
            names.push(name);
        }
    }
    names
        .into_iter()
        .map(|n| Ok((n.clone(), files::digest(&data.join(&n))?)))
        .collect()
}

fn preflight_destination(data_dir: &Path, dir: &Path) -> anyhow::Result<()> {
    let source = files::resolved(data_dir)?;
    let destination = files::resolved(dir)?;
    ensure!(
        !source.starts_with(&destination),
        "{}",
        moli_i18n::tr!("backup.overlap")
    );
    if let Ok(relative) = destination.strip_prefix(&source) {
        let first = relative
            .components()
            .next()
            .context(moli_i18n::tr!("backup.overlap"))?;
        let first = first.as_os_str().to_string_lossy();
        ensure!(
            first != "plan" && !files::fixed_name(&first),
            "{}",
            moli_i18n::tr!("backup.overlap")
        );
    }
    files::directory(data_dir)?;
    if files::metadata(dir)?.is_some() {
        files::directory(dir)?;
        ensure!(
            fs::read_dir(dir)?.next().is_none(),
            "{}",
            moli_i18n::tr!("backup.empty")
        );
    }
    Ok(())
}

pub(super) fn take(data_dir: &Path, dir: &Path) -> anyhow::Result<()> {
    preflight_destination(data_dir, dir)?;
    let _lease = StorageLease::exclusive(data_dir)?;
    let names = files::source_names(data_dir)?;
    // Keep every read connection alive through the final comparison. Closing
    // SQLite's last connection can checkpoint/delete an existing WAL, even
    // though the snapshot command did not change the logical source contents.
    let databases: BTreeMap<_, _> = DATABASES
        .into_iter()
        .filter(|n| names.iter().any(|present| present == n))
        .map(|name| {
            Ok((
                name,
                rusqlite::Connection::open_with_flags(
                    data_dir.join(name),
                    rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
                        | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
                )?,
            ))
        })
        .collect::<anyhow::Result<_>>()?;
    let before = source_fingerprint(data_dir)?;
    let parent = dir
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let stage = files::Scratch::new(parent, "backup")?;
    let mut manifest = Manifest {
        format: FORMAT,
        moli_os: env!("CARGO_PKG_VERSION").into(),
        taken_ms: moli_core::now_ms(),
        consistency: CONSISTENCY.into(),
        files: BTreeMap::new(),
        sha256: BTreeMap::new(),
        // Never listed when absent: a house that keeps SQLite writes exactly the
        // inventory the version before the recent file reads, and can go back.
        absent: FILES
            .into_iter()
            .chain(DATABASES)
            .filter(|n| *n != RECENT && !names.iter().any(|present| present == n))
            .map(str::to_owned)
            .collect(),
    };
    for name in names {
        let target = stage.0.join(&name);
        if name.starts_with("plan/") && !stage.0.join("plan").exists() {
            files::private_dir(&stage.0.join("plan"))?;
        }
        if DATABASES.contains(&name.as_str()) {
            let db = databases
                .get(name.as_str())
                .context(moli_i18n::tr!("backup.invalid"))?;
            db.execute(
                "VACUUM INTO ?1",
                [target.to_str().context(moli_i18n::tr!("backup.invalid"))?],
            )?;
            files::private_file(&target)?;
            files::open_read(&target)?.sync_all()?;
            check_database(&target)?;
        } else {
            files::copy(&data_dir.join(&name), &target)?;
        }
        let (size, hash) = files::digest(&target)?;
        manifest.files.insert(name.clone(), size);
        manifest.sha256.insert(name, hash);
    }
    ensure!(
        source_fingerprint(data_dir)? == before,
        "{}",
        moli_i18n::tr!("backup.changed")
    );
    files::write(
        &stage.0.join("manifest.json"),
        &serde_json::to_vec_pretty(&manifest)?,
    )?;
    if stage.0.join("plan").exists() {
        files::sync_dir(&stage.0.join("plan"))?;
    }
    files::sync_dir(&stage.0)?;
    verify(&stage.0)?;
    fs::rename(&stage.0, dir)?;
    files::sync_dir(parent)?;
    println!(
        "{}",
        moli_i18n::tr!(
            "backup.saved",
            count = manifest.files.len(),
            path = dir.display()
        )
    );
    Ok(())
}
