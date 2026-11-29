use super::super::guest_io::json;
use crate::jar_build::SourceBuildProvenance;
use crate::jar_build::SourceGitProvenance;
use crate::jar_build::hash::ContentHash;
use crate::jar_build::source_build_receipt::RECEIPT_KEY;
use crate::jar_build::source_build_receipt::{self};
use crate::source_projection::checked_path::checked_file;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Facet)]
struct Inventory {
    artifacts: Vec<Artifact>,
}
#[derive(Facet)]
struct Artifact {
    #[facet(default)]
    coordinate: Option<String>,
    cache_path: String,
    hash: ContentHash,
    #[facet(default)]
    weak: Option<facet_value::Value>,
    #[facet(default)]
    source_git: Option<SourceGitProvenance>,
    #[facet(default)]
    source_build: Option<SourceBuildProvenance>,
}
#[derive(Facet)]
struct Receipt {
    outputs: BTreeMap<String, Output>,
}
#[derive(Facet)]
struct Output {
    sha256: String,
}
#[derive(Facet)]
pub(super) struct Producer {
    coordinate: String,
    receipt_sha256: String,
    artifact_sha256: String,
}

pub(super) fn verify(lock: &Path, cache: &Path) -> Result<Vec<Producer>> {
    let inventory: Inventory = json(lock, 64 * 1024 * 1024)?;
    let mut verified = Vec::new();
    for row in inventory.artifacts {
        if !source_build_receipt::required(row.coordinate.as_deref(), row.source_build.as_ref()) {
            continue;
        }
        ensure!(
            row.weak.is_none(),
            "producer output must be strongly pinned"
        );
        let relative = row.cache_path.replace('\\', "/");
        let artifact = checked_file(
            cache,
            relative
                .strip_prefix("$sfm-cache/")
                .ok_or_else(|| eyre!("expected portable producer cache path"))?,
        )?;
        let (_, raw) = source_build_receipt::verify(
            cache,
            &artifact,
            row.coordinate.as_deref(),
            row.hash,
            row.source_git.as_ref(),
            row.source_build.as_ref(),
        )?
        .ok_or_else(|| eyre!("missing verified producer receipt"))?;
        let receipt: Receipt = facet_json::from_slice(&raw)?;
        let coordinate = row
            .coordinate
            .ok_or_else(|| eyre!("missing producer coordinate"))?;
        verified.push(Producer {
            artifact_sha256: receipt.outputs[&coordinate].sha256.clone(),
            receipt_sha256: row
                .source_build
                .as_ref()
                .and_then(|build| build.environment.get(RECEIPT_KEY))
                .ok_or_else(|| eyre!("missing verified receipt pin"))?
                .clone(),
            coordinate,
        });
    }
    Ok(verified)
}
