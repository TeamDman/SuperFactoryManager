use crate::source_projection::provenance::sha256;
use crate::source_projection::sync::ProjectedArtifact;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;

pub(super) fn recheck_issue_declarations(
    artifacts: &BTreeMap<String, ProjectedArtifact>,
    mut read: impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<()> {
    let mut seen = BTreeMap::new();
    for artifact in artifacts.values() {
        if let Some(issues) = &artifact.related_references {
            for (path, digest) in &issues.declarations {
                if let Some(previous) = seen.get(path.as_str()) {
                    ensure!(
                        *previous == digest.as_str(),
                        "conflicting issue declaration source digests: {path}"
                    );
                    continue;
                }
                let raw = read(path)?;
                ensure!(
                    sha256(&raw) == *digest,
                    "issue declaration source changed: {path}"
                );
                seen.insert(path.as_str(), digest.as_str());
            }
        }
    }
    Ok(())
}
