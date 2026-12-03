use super::output_paths::inspect_output_parents;
use super::output_paths::inspect_root;
use super::projected_artifact::ProjectedArtifact;
use super::read_output::read_manifest_if_present;
use super::read_output::read_regular_file_if_present;
use super::sync_identity::SyncIdentity;
use super::sync_projection::MANIFEST_FILE;
use super::sync_report::SyncReport;
use super::validate_previous_manifest::validate_previous_manifest;
use crate::source_projection::provenance::ProjectionProvenance;
use crate::source_projection::provenance::sha256;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use std::collections::BTreeMap;
use std::path::Path;
use std::str::from_utf8;

pub(super) struct Inspection {
    pub(super) report: SyncReport,
    pub(super) previous: Option<ProjectionProvenance>,
    pub(super) previous_manifest_bytes: Option<Vec<u8>>,
}

pub(super) fn inspect(
    root: &Path,
    identity: SyncIdentity<'_>,
    artifacts: &BTreeMap<String, ProjectedArtifact>,
    desired_bytes: &[u8],
    reconcile: bool,
) -> Result<Inspection> {
    inspect_root(root)?;
    let manifest_path = root.join(MANIFEST_FILE);
    let previous_manifest_bytes = read_manifest_if_present(&manifest_path)?;
    let previous = if let Some(bytes) = &previous_manifest_bytes {
        let text = from_utf8(bytes).wrap_err("projection manifest is not UTF-8")?;
        let manifest = ProjectionProvenance::from_json(text)
            .wrap_err("could not read existing source projection manifest")?;
        ensure!(
            identity.matches(&manifest),
            "source projection root belongs to schema='{}', target='{}', minecraft='{}', preset='{}', definition='{}', catalog={:?}, not {identity:?}",
            manifest.schema,
            manifest.target_id,
            manifest.minecraft_version,
            manifest.preset_id,
            manifest.preset_definition_identity,
            manifest.catalog
        );
        ensure!(
            manifest.to_json()?.as_bytes() == bytes,
            "source projection manifest has changed or noncanonical bytes; reconcile it explicitly"
        );
        validate_previous_manifest(&manifest)?;
        Some(manifest)
    } else {
        None
    };

    let mut stale = Vec::new();
    if let Some(previous) = &previous {
        for (path, provenance) in &previous.files {
            let destination = root.join(path);
            inspect_output_parents(root, path)?;
            let actual = read_regular_file_if_present(&destination)?;
            let Some(actual) = actual else {
                if reconcile && !artifacts.contains_key(path) {
                    // The maintainer has explicitly removed a no-longer-
                    // projected file. Reconciliation only updates ownership;
                    // it never performs the deletion itself.
                    continue;
                }
                bail!("previously generated file '{path}' is missing; reconcile before sync");
            };
            let matches_previous = sha256(&actual) == provenance.output_sha256;
            let matches_new_projection = reconcile
                && artifacts
                    .get(path)
                    .is_some_and(|artifact| actual == artifact.output_bytes);
            ensure!(
                matches_previous || matches_new_projection,
                "previously generated file '{path}' was edited; backpropagate it to authored sources before reconciliation"
            );
            if !artifacts.contains_key(path) {
                stale.push(path.clone());
            }
        }
    }
    ensure!(
        stale.is_empty(),
        "stale generated files would need removal: [{}]; reconcile explicitly before sync",
        stale.join(", ")
    );

    let mut report = SyncReport {
        manifest_changed: previous_manifest_bytes.as_deref() != Some(desired_bytes),
        ..SyncReport::default()
    };
    for (path, artifact) in artifacts {
        inspect_output_parents(root, path)?;
        let destination = root.join(path);
        let actual = read_regular_file_if_present(&destination)?;
        match (actual, previous.as_ref().and_then(|p| p.files.get(path))) {
            (Some(_), None) => {
                bail!(
                    "generated output '{path}' collides with an unowned file; reconcile before sync"
                );
            }
            (None, Some(_)) => {
                bail!("previously generated file '{path}' is missing; reconcile before sync");
            }
            (None, None) => report.created.push(path.clone()),
            (Some(actual), Some(_)) if actual == artifact.output_bytes => {
                report.unchanged.push(path.clone());
            }
            (Some(_), Some(_)) => report.updated.push(path.clone()),
        }
    }
    Ok(Inspection {
        report,
        previous,
        previous_manifest_bytes,
    })
}
