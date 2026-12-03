use eyre::Result;
use facet::Facet;
use sfm_projection::catalog_project_metadata::CatalogProjectMetadata;
use sfm_projection::provenance::sha256;
use sfm_projection::sync::ProjectedArtifact;
use std::collections::BTreeMap;

#[derive(Debug, Facet)]
pub(super) struct CoreArtifactReport {
    pub(super) authored_input: String,
    source_sha256: String,
    output_sha256: String,
    output_bytes: u64,
}

pub(super) fn artifact_reports(
    metadata: &CatalogProjectMetadata,
    artifacts: &BTreeMap<String, ProjectedArtifact>,
) -> Result<BTreeMap<String, CoreArtifactReport>> {
    artifacts
        .iter()
        .map(|(output, artifact)| {
            Ok((
                output.clone(),
                CoreArtifactReport {
                    authored_input: artifact.source_path.clone(),
                    source_sha256: metadata.input_identity(&artifact.source_path)?.to_owned(),
                    output_sha256: sha256(&artifact.output_bytes),
                    output_bytes: artifact.output_bytes.len() as u64,
                },
            ))
        })
        .collect()
}
