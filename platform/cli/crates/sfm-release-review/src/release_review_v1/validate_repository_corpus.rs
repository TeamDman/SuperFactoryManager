use super::CorpusDocumentV1;
use super::EVIDENCE_OWNER;
use super::MaterializationV1;
use super::OBSERVATION_SCHEMA;
use super::ReleaseReviewDocumentV1;
use super::SCHEMA;
use super::SnapshotSideV1;
use super::corpus_document_v1::validate_corpus_document;
use super::embedded_documents::embedded_documents;
use super::validate_repository_binding;
use crate::review_session_v1::sha256;
use eyre::Result;
use eyre::eyre;
use std::collections::BTreeMap;

pub(super) fn validate_repository_corpus(document: &ReleaseReviewDocumentV1) -> Result<()> {
    let mut session_lanes = BTreeMap::new();
    for lane in &document.review_session.revision_lanes {
        if session_lanes.insert(lane.id.as_str(), lane).is_some() {
            return Err(eyre!("duplicate embedded review lane '{}'", lane.id));
        }
    }
    let mut repository_bindings = BTreeMap::new();
    for binding in &document.repository_bindings {
        validate_repository_binding(binding)?;
        if binding.working_tree_capture.is_some() && document.schema == SCHEMA {
            return Err(eyre!("working-tree bindings require release-review/2"));
        }
        if !session_lanes.contains_key(binding.lane_id.as_str()) {
            return Err(eyre!(
                "repository binding has no embedded lane '{}'",
                binding.lane_id
            ));
        }
        let lane = session_lanes[binding.lane_id.as_str()];
        if document.schema != SCHEMA
            && ((binding.before_commit != lane.before.id
                && format!("git:{}", binding.before_commit) != lane.before.id)
                || (binding.candidate_identity() != Some(lane.after.id.as_str())
                    && binding
                        .candidate_commit
                        .as_ref()
                        .is_none_or(|commit| format!("git:{commit}") != lane.after.id)))
        {
            return Err(eyre!(
                "repository source identity disagrees with embedded snapshots"
            ));
        }
        if let Some(capture) = &binding.working_tree_capture {
            capture.validate_against(lane, document)?;
        }
        repository_bindings.insert(binding.lane_id.as_str(), binding);
    }

    let session_documents = embedded_documents(&document.review_session)?;
    let mut corpus_by_revision = BTreeMap::new();
    for corpus in &document.corpus_documents {
        validate_corpus_document(corpus)?;
        if !repository_bindings.contains_key(corpus.lane_id.as_str())
            && !is_historical_evidence(document, corpus)
        {
            return Err(eyre!(
                "corpus document has no repository binding '{}'",
                corpus.id
            ));
        }
        let embedded = session_documents.get(corpus.document_revision_id.as_str());
        if corpus.materialization == MaterializationV1::Complete && embedded.is_none() {
            return Err(eyre!(
                "complete corpus document is absent from embedded session '{}'",
                corpus.id
            ));
        }
        if let Some(embedded) = embedded
            && (embedded.path != corpus.path || embedded.sha256 != corpus.sha256)
        {
            return Err(eyre!(
                "corpus witness disagrees with embedded document '{}'",
                corpus.id
            ));
        }
        if let Some(previous) =
            corpus_by_revision.insert(corpus.document_revision_id.as_str(), corpus)
            && previous != corpus
        {
            return Err(eyre!(
                "document revision is bound to multiple corpus entries '{}'",
                corpus.document_revision_id
            ));
        }
    }
    Ok(())
}

fn is_historical_evidence(document: &ReleaseReviewDocumentV1, corpus: &CorpusDocumentV1) -> bool {
    if document.schema != OBSERVATION_SCHEMA
        || corpus.source_owner != EVIDENCE_OWNER
        || corpus.snapshot_side != SnapshotSideV1::After
        || corpus.lane_id
            != format!(
                "review-evidence:{}",
                sha256(corpus.document_revision_id.as_bytes())
            )
        || corpus.source_locator != format!("review-evidence://sha256/{}", corpus.sha256)
    {
        return false;
    }
    document.review_session.revision_lanes.iter().any(|lane| {
        lane.id == corpus.lane_id
            && lane.repository.id == EVIDENCE_OWNER
            && lane.before.id == "evidence:empty"
            && lane.before.documents.is_empty()
            && lane.after.id == format!("evidence:sha256:{}", corpus.sha256)
            && match corpus.materialization {
                MaterializationV1::Complete => {
                    lane.after.documents.len() == 1
                        && lane.after.documents[0].id == corpus.document_revision_id
                }
                MaterializationV1::Missing => lane.after.documents.is_empty(),
                MaterializationV1::Partial => false,
            }
    })
}
