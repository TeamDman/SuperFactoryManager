use super::MaterializationV1;
use super::SnapshotSideV1;
use super::relative_path::require_relative_path;
use super::snapshot_side_v1::snapshot_side_name;
use super::validate_contract_values::require_sha256;
use super::validate_contract_values::require_text;
use eyre::Result;
use facet::Facet;

#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct CorpusDocumentV1 {
    pub id: String,
    pub lane_id: String,
    pub snapshot_side: SnapshotSideV1,
    pub path: String,
    pub document_revision_id: String,
    pub sha256: String,
    pub source_owner: String,
    pub source_locator: String,
    pub materialization: MaterializationV1,
}

pub(super) fn validate_corpus_document(corpus: &CorpusDocumentV1) -> Result<()> {
    require_text(&corpus.id, "corpusDocument.id")?;
    require_text(&corpus.lane_id, "corpusDocument.laneId")?;
    require_relative_path(&corpus.path, "corpusDocument.path")?;
    require_text(
        &corpus.document_revision_id,
        "corpusDocument.documentRevisionId",
    )?;
    require_sha256(&corpus.sha256, "corpusDocument.sha256")?;
    require_text(&corpus.source_owner, "corpusDocument.sourceOwner")?;
    require_text(&corpus.source_locator, "corpusDocument.sourceLocator")
}

pub(super) fn canonical_corpus_address(corpus: &CorpusDocumentV1) -> String {
    format!(
        "{}\0{}\0{}",
        corpus.lane_id,
        snapshot_side_name(corpus.snapshot_side),
        corpus.path
    )
}
