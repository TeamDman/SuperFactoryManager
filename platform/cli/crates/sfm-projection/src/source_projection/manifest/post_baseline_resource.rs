use super::ReleaseBaselineBinding;
use super::validate_manifest_path::validate_path;
use super::validate_manifest_values::validate_lower_hex;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct PostBaselineResource {
    /// Repository-relative fixture under `platform/minecraft/projection-resources/`.
    pub source_path: String,
    /// Bare lowercase SHA-256 of both fixture and projected output bytes.
    pub sha256: String,
}

pub(super) fn validate_post_baseline_resources(baseline: &ReleaseBaselineBinding) -> Result<()> {
    let mut casefolded = BTreeSet::new();
    for (output_path, resource) in &baseline.post_baseline_resources {
        validate_path(output_path, "post-baseline resource output")?;
        ensure!(
            output_path.starts_with("src/main/resources/"),
            "post-baseline resource output `{output_path}` must be under src/main/resources/"
        );
        ensure!(
            casefolded.insert(output_path.to_ascii_lowercase()),
            "case-colliding post-baseline resource output `{output_path}`"
        );
        validate_path(&resource.source_path, "post-baseline resource input")?;
        ensure!(
            resource
                .source_path
                .starts_with("platform/minecraft/projection-resources/"),
            "post-baseline resource input `{}` must be under platform/minecraft/projection-resources/",
            resource.source_path
        );
        validate_lower_hex(&resource.sha256, 64, "post-baseline resource SHA-256")?;
    }
    Ok(())
}
