use super::OBSERVATION_SCHEMA;
use super::ReleaseReviewDocumentV1;
use super::SCHEMA;
use super::WORKING_TREE_SCHEMA;
use super::corpus_document_v1::canonical_corpus_address;
use super::producer_generation_v1::validate_producer;
use super::query::validate_named_queries;
use super::resume_state_v1::validate_resume_state;
use super::review_unit_v1::validate_review_unit;
use super::validate_contract_values::ensure_unique;
use super::validate_repository_corpus::validate_repository_corpus;
use super::validate_review_relationships::validate_review_relationships;
use crate::review_session_v2::evaluate_all;
use crate::review_session_v2::validate as validate_session;
use eyre::Result;
use eyre::eyre;
use std::collections::BTreeSet;

pub(super) fn validate(document: &ReleaseReviewDocumentV1) -> Result<()> {
    if document.schema != SCHEMA
        && document.schema != WORKING_TREE_SCHEMA
        && document.schema != OBSERVATION_SCHEMA
    {
        return Err(eyre!(
            "unsupported release-review schema '{}'",
            document.schema
        ));
    }
    validate_session(&document.review_session)?;
    if document.schema != SCHEMA {
        for identifier in document.named_queries.iter().map(|q| q.id.as_str()).chain(
            document
                .review_session
                .revision_lanes
                .iter()
                .map(|lane| lane.id.as_str()),
        ) {
            if identifier.eq_ignore_ascii_case("candidate")
                || document
                    .repository_bindings
                    .iter()
                    .any(|b| b.matches_snapshot_atom(identifier))
            {
                return Err(eyre!(
                    "query/lane identifier collides with immutable source address: {identifier}"
                ));
            }
        }
    }
    let evaluations = evaluate_all(&document.review_session)?;

    validate_unique_identities(document)?;

    validate_repository_corpus(document)?;

    validate_units_and_resume(document)?;

    validate_review_relationships(document)?;
    validate_named_queries(document, evaluations)
}

fn validate_unique_identities(document: &ReleaseReviewDocumentV1) -> Result<()> {
    ensure_unique(
        document
            .repository_bindings
            .iter()
            .map(|value| value.lane_id.as_str()),
        "repository-binding lane id",
    )?;
    ensure_unique(
        document
            .corpus_documents
            .iter()
            .map(|value| value.id.as_str()),
        "corpus-document id",
    )?;
    ensure_unique(
        document
            .corpus_documents
            .iter()
            .map(canonical_corpus_address),
        "corpus-document address",
    )?;
    ensure_unique(
        document.review_units.iter().map(|value| value.id.as_str()),
        "review-unit id",
    )?;
    ensure_unique(
        document
            .selector_bindings
            .iter()
            .map(|value| value.comment_id.as_str()),
        "selector-binding comment id",
    )?;
    ensure_unique(
        document
            .migration_reports
            .iter()
            .map(|value| value.id.as_str()),
        "migration-report id",
    )?;
    ensure_unique(
        document.named_queries.iter().map(|value| value.id.as_str()),
        "named-query id",
    )?;
    ensure_unique(
        document
            .producer_generations
            .iter()
            .map(|value| value.producer_id.as_str()),
        "producer id",
    )?;
    ensure_unique(
        document
            .completion_attestations
            .iter()
            .map(|value| value.id.as_str()),
        "completion-attestation id",
    )
}

fn validate_units_and_resume(document: &ReleaseReviewDocumentV1) -> Result<()> {
    let repository_bindings = document
        .repository_bindings
        .iter()
        .map(|value| value.lane_id.as_str())
        .collect::<BTreeSet<_>>();
    let corpus_revisions = document
        .corpus_documents
        .iter()
        .map(|value| value.document_revision_id.as_str())
        .collect::<BTreeSet<_>>();
    let producers = document
        .producer_generations
        .iter()
        .map(|value| value.producer_id.as_str())
        .collect::<BTreeSet<_>>();
    for producer in &document.producer_generations {
        validate_producer(producer)?;
    }
    let unit_ids = document
        .review_units
        .iter()
        .map(|unit| unit.id.as_str())
        .collect::<BTreeSet<_>>();
    for unit in &document.review_units {
        validate_review_unit(unit)?;
        if !repository_bindings.contains(unit.lane_id.as_str()) {
            return Err(eyre!("review unit has no repository binding '{}'", unit.id));
        }
        for revision in [
            unit.before_document_revision_id.as_deref(),
            unit.after_document_revision_id.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            if document.schema == OBSERVATION_SCHEMA
                && document.corpus_documents.iter().any(|corpus| {
                    corpus.document_revision_id == revision
                        && !repository_bindings.contains(corpus.lane_id.as_str())
                })
            {
                return Err(eyre!("current review unit cannot use historical evidence"));
            }
            if !corpus_revisions.contains(revision) {
                return Err(eyre!(
                    "review unit '{}' references unknown corpus revision '{}'",
                    unit.id,
                    revision
                ));
            }
        }
        if !producers.contains(unit.producer_id.as_str()) {
            return Err(eyre!(
                "review unit has no producer declaration '{}'",
                unit.id
            ));
        }
    }

    validate_resume_state(&document.resume_state, &unit_ids)?;
    let query_ids = document
        .named_queries
        .iter()
        .map(|query| query.id.as_str())
        .collect::<BTreeSet<_>>();
    if let Some(active) = document.resume_state.active_query_id.as_deref()
        && !query_ids.contains(active)
    {
        return Err(eyre!("unknown active named query '{active}'"));
    }
    Ok(())
}
