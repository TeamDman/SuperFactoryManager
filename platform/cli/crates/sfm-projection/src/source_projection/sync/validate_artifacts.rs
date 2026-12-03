use super::projected_artifact::ProjectedArtifact;
use super::projection_identity::validate_identity_part;
use super::sync_projection::MANIFEST_FILE;
use super::validate_relative_path::validate_relative_path;
use crate::source_projection::core_inputs::authored_input_selector;
use crate::source_projection::projection_name::ProjectionName;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::iter::once;

pub(super) fn validate_artifacts(artifacts: &BTreeMap<String, ProjectedArtifact>) -> Result<()> {
    let mut casefolded = BTreeSet::new();
    for (path, artifact) in artifacts {
        validate_relative_path(path)?;
        ensure!(
            !path
                .split('/')
                .next()
                .is_some_and(|segment| segment.eq_ignore_ascii_case(MANIFEST_FILE)),
            "generated output cannot replace the source projection manifest"
        );
        ensure!(
            casefolded.insert(path.to_lowercase()),
            "generated outputs collide on a case-insensitive filesystem: '{path}'"
        );
        validate_relative_path(&artifact.source_path)?;
        if let Some(overlay) = &artifact.overlay {
            validate_identity_part("overlay", overlay)?;
        }
    }
    validate_no_file_directory_collisions(&casefolded)?;
    Ok(())
}

///
/// # Errors
/// Fails if the selected artifacts violate the catalog's output requirements.
pub fn validate_catalog_artifacts(artifacts: &BTreeMap<String, ProjectedArtifact>) -> Result<()> {
    validate_artifacts(artifacts)?;
    validate_catalog_case_components(artifacts.keys().map(String::as_str))?;
    for (path, artifact) in artifacts {
        validate_catalog_output(path)?;
        validate_catalog_source(&artifact.source_path, artifact.overlay.as_deref())?;
    }
    Ok(())
}

pub(in crate::source_projection) fn validate_catalog_output(path: &str) -> Result<()> {
    ProjectionName::validate(path)?;
    ensure!(
        !path.split('/').any(|part| matches!(
            part.to_ascii_lowercase().as_str(),
            ".git" | ".gradle" | ".idea"
        )) && !path.split('/').next().is_some_and(|part| matches!(
            part.to_ascii_lowercase().as_str(),
            "build" | "run" | "target"
        )),
        "catalog output `{path}` names Git, IDE or runtime state"
    );
    Ok(())
}

pub(super) fn validate_catalog_case_components<'a>(
    paths: impl IntoIterator<Item = &'a str>,
) -> Result<()> {
    let mut prefixes = BTreeMap::new();
    for path in paths {
        for index in path
            .match_indices('/')
            .map(|(index, _)| index)
            .chain(once(path.len()))
        {
            let prefix = &path[..index];
            if let Some(previous) = prefixes.insert(prefix.to_ascii_lowercase(), prefix) {
                ensure!(
                    previous == prefix,
                    "catalog output components `{previous}` and `{prefix}` collide by case"
                );
            }
        }
    }
    Ok(())
}

pub(super) fn validate_catalog_source(source_path: &str, overlay: Option<&str>) -> Result<()> {
    ProjectionName::validate(source_path)?;
    ensure!(
        authored_input_selector(source_path).is_ok() && overlay.is_none(),
        "catalog artifact provenance must be core-owned without a historical overlay"
    );
    Ok(())
}

pub(super) fn validate_no_file_directory_collisions(paths: &BTreeSet<String>) -> Result<()> {
    for path in paths {
        for (index, byte) in path.bytes().enumerate() {
            if byte == b'/' {
                ensure!(
                    !paths.contains(&path[..index]),
                    "source projection path '{path}' requires another generated file to be a directory"
                );
            }
        }
    }
    Ok(())
}
