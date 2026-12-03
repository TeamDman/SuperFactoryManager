use super::applied_file::AppliedFile;
use super::inspection::Inspection;
use super::output_paths::inspect_output_parents;
use super::projected_artifact::ProjectedArtifact;
use super::read_output::read_regular_file_if_present;
use super::sync_projection::MANIFEST_FILE;
use crate::source_projection::provenance::sha256;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::mem::forget;
use std::path::Path;
use std::path::PathBuf;

pub(super) fn apply_staged(
    root: &Path,
    artifacts: &BTreeMap<String, ProjectedArtifact>,
    inspection: &Inspection,
    stage: tempfile::TempDir,
    staged_manifest: &Path,
) -> Result<()> {
    let mut paths: Vec<&String> = inspection
        .report
        .created
        .iter()
        .chain(&inspection.report.updated)
        .collect();
    paths.sort();
    let mut applied = Vec::new();
    let write_result: Result<()> = (|| {
        for (index, path) in paths.iter().enumerate() {
            let destination = root.join(path);
            let expected_old = inspection
                .previous
                .as_ref()
                .and_then(|manifest| manifest.files.get(*path))
                .map(|entry| entry.output_sha256.as_str());
            write_one(
                root,
                path,
                &destination,
                &stage.path().join("files").join(path),
                stage.path().join("backup").join(index.to_string()),
                expected_old,
                &mut applied,
            )?;
            ensure!(
                sha256(&fs::read(&destination)?) == sha256(&artifacts[*path].output_bytes),
                "generated output '{path}' did not match staged bytes after writing"
            );
        }
        if inspection.report.manifest_changed {
            let manifest_path = root.join(MANIFEST_FILE);
            let actual = read_regular_file_if_present(&manifest_path)?;
            ensure!(
                actual == inspection.previous_manifest_bytes,
                "source projection manifest changed during apply"
            );
            let previous_manifest_hash = inspection
                .previous_manifest_bytes
                .as_ref()
                .map(|bytes| sha256(bytes));
            write_one(
                root,
                MANIFEST_FILE,
                &manifest_path,
                staged_manifest,
                stage.path().join("backup").join("manifest"),
                previous_manifest_hash.as_deref(),
                &mut applied,
            )?;
        }
        Ok(())
    })();
    if let Err(error) = write_result {
        let rollback_errors = rollback(&applied);
        if rollback_errors.is_empty() {
            return Err(error.wrap_err("source projection apply failed and was rolled back"));
        }
        // Backups must survive if a filesystem error also blocks rollback.
        let stage_path = stage.path().to_path_buf();
        // The caller owns TempDir, so it will otherwise delete recovery data.
        // Preserve backups by copying them to a retained sibling before return.
        let retained = stage_path.with_extension("recovery");
        if fs::rename(&stage_path, &retained).is_ok() {
            return Err(error.wrap_err(format!(
                "source projection rollback failed: {}; backups retained at '{}'",
                rollback_errors.join("; "),
                retained.display()
            )));
        }
        forget(stage);
        return Err(error.wrap_err(format!(
            "source projection rollback failed: {}; inspect staging directory '{}' immediately",
            rollback_errors.join("; "),
            stage_path.display()
        )));
    }
    Ok(())
}

fn write_one(
    root: &Path,
    relative_path: &str,
    destination: &Path,
    staged: &Path,
    backup: PathBuf,
    expected_old_hash: Option<&str>,
    applied: &mut Vec<AppliedFile>,
) -> Result<()> {
    inspect_output_parents(root, relative_path)?;
    let actual = read_regular_file_if_present(destination)?;
    match (actual.as_deref(), expected_old_hash) {
        (Some(bytes), Some(expected)) if sha256(bytes) == expected => {}
        (None, None) => {}
        _ => {
            bail!("generated output '{relative_path}' changed during apply");
        }
    }
    fs::create_dir_all(
        destination
            .parent()
            .ok_or_else(|| eyre::eyre!("generated output {relative_path} has no parent"))?,
    )?;
    let staged_hash = sha256(&fs::read(staged)?);
    let previous_backup = if actual.is_some() {
        fs::create_dir_all(
            backup
                .parent()
                .ok_or_else(|| eyre::eyre!("staged backup has no parent: {}", backup.display()))?,
        )?;
        fs::rename(destination, &backup)
            .wrap_err_with(|| format!("could not back up generated output '{relative_path}'"))?;
        Some(backup)
    } else {
        None
    };
    applied.push(AppliedFile {
        destination: destination.to_path_buf(),
        backup: previous_backup,
        installed_hash: None,
    });
    let applied_file = applied.last_mut().ok_or_else(|| {
        eyre::eyre!("generated output write was not retained in the rollback journal")
    })?;
    fs::rename(staged, destination)
        .wrap_err_with(|| format!("could not install staged output '{relative_path}'"))?;
    applied_file.installed_hash = Some(staged_hash);
    Ok(())
}

fn rollback(applied: &[AppliedFile]) -> Vec<String> {
    let mut errors = Vec::new();
    for entry in applied.iter().rev() {
        match fs::symlink_metadata(&entry.destination) {
            Ok(_) => {
                let Some(installed_hash) = &entry.installed_hash else {
                    errors.push(format!(
                        "{} was occupied before the staged file landed",
                        entry.destination.display()
                    ));
                    continue;
                };
                let actual = match read_regular_file_if_present(&entry.destination) {
                    Ok(Some(bytes)) => bytes,
                    Ok(None) => unreachable!("metadata reported a present file"),
                    Err(error) => {
                        errors.push(format!("{}: {error}", entry.destination.display()));
                        continue;
                    }
                };
                if sha256(&actual) != *installed_hash {
                    errors.push(format!(
                        "{} changed after installation; preserving it and its backup",
                        entry.destination.display()
                    ));
                    continue;
                }
                if let Err(error) = fs::remove_file(&entry.destination) {
                    errors.push(format!("{}: {error}", entry.destination.display()));
                    continue;
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => {
                errors.push(format!("{}: {error}", entry.destination.display()));
                continue;
            }
        }
        if let Some(backup) = &entry.backup
            && let Err(error) = fs::rename(backup, &entry.destination)
        {
            errors.push(format!("{}: {error}", entry.destination.display()));
        }
    }
    errors
}
