use super::projection_identity::validate_identity_part;
use super::sync_projection::MANIFEST_FILE;
use super::validate_artifacts::validate_catalog_case_components;
use super::validate_artifacts::validate_catalog_source;
use super::validate_artifacts::validate_no_file_directory_collisions;
use super::validate_relative_path::validate_relative_path;
use crate::source_projection::core_inputs::CORE_ROOT;
use crate::source_projection::projection_name::ProjectionName;
use crate::source_projection::provenance::ProjectionProvenance;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeSet;

pub(super) fn validate_previous_manifest(manifest: &ProjectionProvenance) -> Result<()> {
    if manifest.catalog.is_some() {
        validate_catalog_case_components(manifest.files.keys().map(String::as_str))?;
    }
    let mut casefolded = BTreeSet::new();
    for (path, file) in &manifest.files {
        validate_relative_path(path)?;
        ensure!(
            !path
                .split('/')
                .next()
                .is_some_and(|segment| segment.eq_ignore_ascii_case(MANIFEST_FILE)),
            "source projection manifest lists itself as generated output"
        );
        ensure!(
            casefolded.insert(path.to_lowercase()),
            "source projection manifest has case-colliding paths"
        );
        validate_relative_path(&file.source_path)?;
        if manifest.catalog.is_some() {
            // Previously generated receipts can name an archived input. The source path
            // is only provenance here; output ownership is validated independently.
            let historical = [CORE_ROOT, "platform/minecraft/projection-variants"]
                .iter()
                .any(|root| {
                    file.source_path
                        .strip_prefix(root)
                        .and_then(|rest| rest.strip_prefix('/'))
                        .is_some_and(|path| {
                            path.starts_with("assets/") || path.starts_with("build/")
                        })
                });
            if historical {
                ProjectionName::validate(&file.source_path)?;
                ensure!(
                    file.overlay.is_none(),
                    "catalog artifact has a historical overlay"
                );
            } else {
                validate_catalog_source(&file.source_path, file.overlay.as_deref())?;
            }
        }
        validate_digest(&file.source_sha256)?;
        validate_digest(&file.output_sha256)?;
        if let Some(overlay) = &file.overlay {
            validate_identity_part("overlay", overlay)?;
        }
    }
    validate_no_file_directory_collisions(&casefolded)?;
    Ok(())
}

fn validate_digest(value: &str) -> Result<()> {
    let hex = value.strip_prefix("sha256:").unwrap_or("");
    ensure!(
        hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "invalid source projection SHA-256 digest"
    );
    Ok(())
}
