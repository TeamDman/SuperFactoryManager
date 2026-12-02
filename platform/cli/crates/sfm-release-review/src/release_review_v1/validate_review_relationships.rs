use super::ReleaseReviewDocumentV1;
use super::comment_selector_binding_v1::validate_selector_binding;
use super::completion_attestation_v1::validate_attestation;
use super::migration_report_v1::validate_migration_report;
use eyre::Result;
use eyre::eyre;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

pub(super) fn validate_review_relationships(document: &ReleaseReviewDocumentV1) -> Result<()> {
    let comments = document
        .review_session
        .comments
        .iter()
        .map(|comment| (comment.id.as_str(), comment))
        .collect::<BTreeMap<_, _>>();
    let corpus_by_revision = document
        .corpus_documents
        .iter()
        .map(|corpus| (corpus.document_revision_id.as_str(), corpus))
        .collect::<BTreeMap<_, _>>();
    let mut selector_ids = BTreeSet::new();
    for binding in &document.selector_bindings {
        validate_selector_binding(binding)?;
        if !comments.contains_key(binding.comment_id.as_str()) {
            return Err(eyre!(
                "selector binding references unknown comment '{}'",
                binding.comment_id
            ));
        }
        if !selector_ids.insert(binding.selected_proposal.id.as_str()) {
            return Err(eyre!(
                "duplicate selected-proposal id '{}'",
                binding.selected_proposal.id
            ));
        }
        for range in &binding.captured_selection.ranges {
            let Some(corpus) = corpus_by_revision.get(range.document_revision_id.as_str()) else {
                return Err(eyre!(
                    "pinned selection references unknown corpus revision '{}'",
                    range.document_revision_id
                ));
            };
            if corpus.sha256 != range.document_sha256 {
                return Err(eyre!(
                    "pinned selection disagrees with corpus revision '{}'",
                    range.document_revision_id
                ));
            }
        }
    }
    for report in &document.migration_reports {
        validate_migration_report(report)?;
        if !selector_ids.contains(report.source_selector_id.as_str()) {
            return Err(eyre!(
                "migration references unknown selector '{}'",
                report.source_selector_id
            ));
        }
        if let Some(comment_id) = report.decision_comment_id.as_deref()
            && !comments.contains_key(comment_id)
        {
            return Err(eyre!(
                "migration references unknown decision comment '{comment_id}'"
            ));
        }
    }
    for attestation in &document.completion_attestations {
        validate_attestation(attestation)?;
    }
    Ok(())
}
