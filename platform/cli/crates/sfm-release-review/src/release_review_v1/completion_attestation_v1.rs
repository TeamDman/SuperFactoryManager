use super::validate_contract_values::require_sha256;
use super::validate_contract_values::require_text;
use chrono::DateTime;
use eyre::Result;
use eyre::eyre;
use facet::Facet;

#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct CompletionAttestationV1 {
    pub id: String,
    pub review_semantic_state_hash: String,
    pub maintainer: String,
    pub attested_at: String,
    pub statement: String,
}

pub(super) fn validate_attestation(attestation: &CompletionAttestationV1) -> Result<()> {
    require_text(&attestation.id, "attestation.id")?;
    require_sha256(
        &attestation.review_semantic_state_hash,
        "attestation.reviewSemanticStateHash",
    )?;
    require_text(&attestation.maintainer, "attestation.maintainer")?;
    require_text(&attestation.attested_at, "attestation.attestedAt")?;
    DateTime::parse_from_rfc3339(&attestation.attested_at)
        .map_err(|error| eyre!("attestation.attestedAt must be RFC 3339: {error}"))?;
    require_text(&attestation.statement, "attestation.statement")
}
