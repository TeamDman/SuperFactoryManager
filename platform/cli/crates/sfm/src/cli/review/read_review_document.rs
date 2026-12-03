use super::resolve_review_ledger::resolve_ledger_at;
use super::review_paths::resolve_review_document_path;
use super::review_schema_header::ReviewSchemaHeader;
use eyre::Context as _;
use sfm_release_review::release_review_ledger::SCHEMA;
use sfm_release_review::release_review_v1;
use std::fs::read_to_string;
use std::path::Path;

pub(super) fn read_review_document(
    invocation_dir: &Path,
    requested_path: &Path,
) -> eyre::Result<release_review_v1::ReleaseReviewDocumentV1> {
    let path = resolve_review_document_path(invocation_dir, requested_path);
    read_review_document_at(&path)
}

pub(super) fn read_review_document_at(
    path: &Path,
) -> eyre::Result<release_review_v1::ReleaseReviewDocumentV1> {
    let input = read_to_string(path)
        .wrap_err_with(|| format!("could not read release-review document {}", path.display()))?;
    let header: ReviewSchemaHeader = facet_json::from_str(&input)
        .map_err(|error| eyre::eyre!("invalid review schema header: {error:?}"))?;
    if header.schema == SCHEMA {
        return Ok(resolve_ledger_at(path, &input)?.document);
    }
    release_review_v1::parse(&input)
        .wrap_err_with(|| format!("could not load release-review document {}", path.display()))
}
