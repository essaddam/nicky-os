//! In-volume restore transaction. A durable fence survives a failed rollback.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use anyhow::{Context as _, ensure};

use super::files::{self, DATABASES, FILES, RECENT, Scratch};
use super::format;
use super::lease::{MARKER, StorageLease};

fn parent(root: &Path, name: &str) -> anyhow::Result<()> {
    if let Some((dir, _)) = name.split_once('/') {
        let path = root.join(dir);
        if files::metadata(&path)?.is_none() {
            files::private_dir(&path)?;
        }
        files::directory(&path)?;
    }
    Ok(())
}

fn sync(root: &Path) -> anyhow::Result<()> {
    for dir in ["plan", "recordings"] {
        if files::metadata(&root.join(dir))?.is_some() {
            files::sync_dir(&root.join(dir))?;
        }
    }
    files::sync_dir(root)
}

/// Current authorities AND their old recovery files, never the master key.
fn existing(root: &Path) -> anyhow::Result<Vec<String>> {
    if files::metadata(root)?.is_none() {
        return Ok(Vec::new());
    }
    files::directory(root)?;
    let mut candidates: BTreeSet<String> = FILES
        .into_iter()
        .chain(DATABASES)
        .map(str::to_owned)
        .collect();
    for name in FILES.into_iter().chain(DATABASES) {
        for suffix in [".bak", ".tmp", ".new", ".business-tmp"] {
            candidates.insert(format!("{name}{suffix}"));
            candidates.insert(
                Path::new(name)
                    .with_extension(&suffix[1..])
                    .to_string_lossy()
                    .into_owned(),
            );
        }
    }
    // An interrupted privacy repair leaves its own copy of the recent file.
    let repair = format!("{RECENT}.privacy.tmp");
    for db in DATABASES.map(str::to_owned).into_iter().chain([repair]) {
        candidates.insert(format!("{db}-wal"));
        candidates.insert(format!("{db}-shm"));
        candidates.insert(db);
    }
    // Restoring an older 'until' must never re-enable diagnostic recording.
    if files::metadata(&root.join("recordings"))?.is_some() {
        files::directory(&root.join("recordings"))?;
        candidates.insert("recordings/settings.json".into());
    }
    if files::metadata(&root.join("plan"))?.is_some() {
        files::directory(&root.join("plan"))?;
        for entry in fs::read_dir(root.join("plan"))? {
            let entry = entry?;
            if let Some(name) = entry
                .file_name()
                .to_str()
                .filter(|n| moli_api::plan_image_name_ok(n))
            {
                candidates.insert(format!("plan/{name}"));
            }
        }
    }
    let mut result = Vec::new();
    for name in candidates {
        if files::metadata(&root.join(&name))?.is_some() {
            files::regular(&root.join(&name))?;
            result.push(name);
        }
    }
    Ok(result)
}

fn prepare(
    data_dir: &Path,
    dir: &Path,
    manifest: &format::Manifest,
    checkpoint: &mut impl FnMut(&str) -> anyhow::Result<()>,
) -> anyhow::Result<Scratch> {
    let stage = Scratch::new(data_dir, "restore-stage")?;
    for name in manifest.files.keys() {
        parent(&stage.0, name)?;
        checkpoint("write")?;
        files::copy(&dir.join(name), &stage.0.join(name))?;
        manifest.check_file(&stage.0, name)?;
    }
    sync(&stage.0)?;
    checkpoint("prepared")?;
    Ok(stage)
}

pub(super) fn restore(
    data_dir: &Path,
    dir: &Path,
    force: bool,
    mut checkpoint: impl FnMut(&str) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    // No writes or lock-file creation until the entire archive and target pass.
    files::separate(data_dir, dir)?;
    let manifest = format::verify(dir)?;
    let previous = existing(data_dir)?;
    ensure!(
        force || previous.is_empty(),
        "{}",
        moli_i18n::tr!("backup.force")
    );
    let _lease = StorageLease::exclusive(data_dir)?;
    // Close the preflight/acquisition race with participating writers.
    let previous = existing(data_dir)?;
    ensure!(
        force || previous.is_empty(),
        "{}",
        moli_i18n::tr!("backup.force")
    );
    let stage = prepare(data_dir, dir, &manifest, &mut checkpoint)?;
    let rollback = Scratch::new(data_dir, "restore-previous")?;
    let marker = data_dir.join(MARKER);
    files::write(
        &marker,
        &serde_json::to_vec(&serde_json::json!({
            "format": 1, "previous": previous, "incoming": manifest.files.keys().collect::<Vec<_>>(),
            "stage": stage.0.file_name().map(|s| s.to_string_lossy()), "rollback": rollback.0.file_name().map(|s| s.to_string_lossy()),
        }))?,
    )?;
    // From here, keep both scratch folders if rollback cannot be completed.
    let mut moved = Vec::new();
    let mut installed = Vec::new();
    let publication = (|| {
        files::sync_dir(data_dir)?;
        for name in &previous {
            parent(&rollback.0, name)?;
            checkpoint("displace")?;
            fs::rename(data_dir.join(name), rollback.0.join(name))?;
            moved.push(name.clone());
        }
        sync(&rollback.0)?;
        checkpoint("displaced")?;
        for name in manifest.files.keys() {
            parent(data_dir, name)?;
            checkpoint("publish")?;
            fs::rename(stage.0.join(name), data_dir.join(name))?;
            installed.push(name.clone());
        }
        checkpoint("sync")?;
        sync(data_dir)?;
        checkpoint("commit")?;
        fs::remove_file(&marker)?;
        Ok::<_, anyhow::Error>(())
    })();
    if let Err(error) = publication {
        let recovery = (|| {
            checkpoint("rollback")?;
            for name in &installed {
                fs::remove_file(data_dir.join(name))?;
            }
            for name in &moved {
                fs::rename(rollback.0.join(name), data_dir.join(name))?;
            }
            sync(data_dir)?;
            fs::remove_file(&marker)?;
            files::sync_dir(data_dir)?;
            Ok::<_, anyhow::Error>(())
        })();
        if let Err(recovery) = recovery {
            let saved = rollback.keep();
            let prepared = stage.keep();
            // Even a failure removing/syncing the marker must fence startup.
            if files::metadata(&marker)?.is_none() {
                files::write(&marker, b"interrupted rollback")?;
                files::sync_dir(data_dir)?;
            }
            return Err(error).context(moli_i18n::tr!(
                "backup.rollback",
                path = saved.display(),
                stage = prepared.display(),
                error = recovery
            ));
        }
        return Err(error).context(moli_i18n::tr!("backup.reverted"));
    }
    // The whole new set is now visible. If this last sync fails, retain the
    // previous set for the operator; never start another partial rollback.
    if let Err(error) = files::sync_dir(data_dir) {
        let saved = rollback.keep();
        return Err(error).context(moli_i18n::tr!("backup.durability", path = saved.display()));
    }
    // Scratch cleanup cannot change the published generation or its WAL state.
    drop(rollback);
    println!(
        "{}",
        moli_i18n::tr!(
            "backup.restored",
            count = manifest.files.len(),
            path = data_dir.display(),
            taken = manifest.taken_ms
        )
    );
    Ok(())
}
