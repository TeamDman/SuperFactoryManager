use super::apply_staged::apply_staged;
use super::inspection::inspect;
use super::output_paths::absolute_root;
use super::output_paths::inspect_root;
use super::output_paths::nearest_existing_parent;
use super::projected_artifact::ProjectedArtifact;
use super::projection_identity::ProjectionIdentity;
use super::sync_identity::SyncIdentity;
use super::sync_mode::SyncMode;
use super::sync_report::SyncReport;
use super::validate_artifacts::validate_artifacts;
use crate::source_projection::provenance::ProjectedFileProvenance;
use crate::source_projection::provenance::ProjectionProvenance;
use crate::source_projection::provenance::sha256;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use std::collections::BTreeMap;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

/// Synchronize a target/preset's complete desired file set into its own root.
///
/// An existing manifest owns only the paths it lists. A new output path that
/// collides with an unowned file is never adopted, even if its bytes match.
/// Files removed from the desired set are reported as stale and never deleted.
/// A maintainer can delete such a file explicitly, then use `Reconcile` to
/// remove its provenance entry without deleting or overwriting anything else.
/// This operation is not a concurrency protocol for editors that write during
/// the final filesystem replacement window.
///
/// # Errors
///
/// Rejects unsafe paths, different manifest identities, edited generated
/// files, unexpected missing outputs, stale outputs, unowned collisions, and failed I/O. No
/// destination file is changed until all input and ownership checks pass.
pub fn sync_projection(
    destination_root: &Path,
    identity: &ProjectionIdentity,
    artifacts: &BTreeMap<String, ProjectedArtifact>,
    mode: SyncMode,
) -> Result<SyncReport> {
    sync_owned_projection(
        destination_root,
        SyncIdentity::Legacy(identity),
        artifacts,
        mode,
    )
}

fn sync_owned_projection(
    destination_root: &Path,
    identity: SyncIdentity<'_>,
    artifacts: &BTreeMap<String, ProjectedArtifact>,
    mode: SyncMode,
) -> Result<SyncReport> {
    identity.validate()?;
    validate_artifacts(artifacts)?;
    let destination_root = absolute_root(destination_root)?;
    inspect_root(&destination_root)?;

    let desired = desired_manifest(identity, artifacts);
    let desired_bytes = desired.to_json()?.into_bytes();
    let reconcile = mode == SyncMode::Reconcile;
    let first = inspect(
        &destination_root,
        identity,
        artifacts,
        &desired_bytes,
        reconcile,
    )?;

    match mode {
        SyncMode::DryRun => return Ok(first.report),
        SyncMode::Check => {
            ensure!(
                !first.report.needs_write(),
                "source projection is out of date: create [{}], update [{}], manifest_changed={}",
                first.report.created.join(", "),
                first.report.updated.join(", "),
                first.report.manifest_changed
            );
            return Ok(first.report);
        }
        SyncMode::Apply if !first.report.needs_write() => return Ok(first.report),
        SyncMode::Apply => {}
        SyncMode::Reconcile => {
            ensure!(
                first.report.created.is_empty() && first.report.updated.is_empty(),
                "reconciliation may only accept already-matching generated edits; create/update the remaining outputs with a separate sync"
            );
            if !first.report.manifest_changed {
                return Ok(first.report);
            }
        }
    }

    // Stage on the destination volume so each installed file can be renamed
    // into place. The stage is outside the destination root.
    let stage_parent = nearest_existing_parent(&destination_root)?;
    let stage = tempfile::Builder::new()
        .prefix(".sfm-source-projection-stage-")
        .tempdir_in(stage_parent)
        .wrap_err("could not create source projection staging directory")?;
    for path in first.report.created.iter().chain(&first.report.updated) {
        let staged = stage.path().join("files").join(path);
        let output_stage_directory = staged
            .parent()
            .ok_or_else(|| eyre::eyre!("generated output '{path}' has no staging parent"))?;
        fs::create_dir_all(output_stage_directory)?;
        let artifact = artifacts.get(path).ok_or_else(|| {
            eyre::eyre!("generated output '{path}' disappeared from the input set")
        })?;
        fs::write(&staged, &artifact.output_bytes)
            .wrap_err_with(|| format!("could not stage generated file '{path}'"))?;
        // The standalone Gradle project must remain executable on Unix. The
        // staged file is renamed into place, so its mode is the output mode.
        #[cfg(unix)]
        if path == "gradlew" {
            fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))
                .wrap_err("could not make generated Gradle wrapper executable")?;
        }
    }
    let staged_manifest = stage.path().join("manifest.json");
    fs::write(&staged_manifest, &desired_bytes)
        .wrap_err("could not stage source projection manifest")?;

    // A contributor could edit an output while staging runs. Repeat all
    // ownership checks before changing any destination file.
    let second = inspect(
        &destination_root,
        identity,
        artifacts,
        &desired_bytes,
        reconcile,
    )?;
    ensure!(
        second.report == first.report
            && second.previous_manifest_bytes == first.previous_manifest_bytes,
        "source projection changed while staging; no destination file was written"
    );

    apply_staged(
        &destination_root,
        artifacts,
        &first,
        stage,
        &staged_manifest,
    )?;
    Ok(first.report)
}

fn desired_manifest(
    identity: SyncIdentity<'_>,
    artifacts: &BTreeMap<String, ProjectedArtifact>,
) -> ProjectionProvenance {
    let mut manifest = match identity {
        SyncIdentity::Legacy(identity) => ProjectionProvenance::new(
            &identity.target_id,
            &identity.minecraft_version,
            &identity.preset_id,
            &identity.preset_definition_identity,
        ),
    };
    for (path, artifact) in artifacts {
        manifest.files.insert(
            path.clone(),
            ProjectedFileProvenance {
                related_references: artifact.related_references.clone(),
                source_path: artifact.source_path.clone(),
                source_sha256: sha256(&artifact.source_bytes),
                overlay: artifact.overlay.clone(),
                output_sha256: sha256(&artifact.output_bytes),
            },
        );
    }
    manifest
}

/// Kept inside each projected root. A different preset must use a different root.
pub const MANIFEST_FILE: &str = ".sfm-source-projection-manifest.json";
