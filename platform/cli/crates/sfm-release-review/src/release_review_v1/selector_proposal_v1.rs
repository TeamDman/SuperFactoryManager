use super::EvidenceV1;
use super::PinnedSelectionV1;
use super::ProposalConfidenceV1;
use super::SelectorKindV1;
use super::pinned_selection_v1::validate_pinned_selection;
use super::validate_contract_values::ensure_unique;
use super::validate_contract_values::optional_text;
use super::validate_contract_values::require_sha256;
use super::validate_contract_values::require_text;
use crate::review_session_v1::SelectionRuleV1;
use eyre::Result;
use facet::Facet;

#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct SelectorProposalV1 {
    pub id: String,
    pub kind: SelectorKindV1,
    pub selection_rule: SelectionRuleV1,
    pub literal_witness: PinnedSelectionV1,
    #[facet(skip_serializing_if = Option::is_none)]
    pub semantic_provider: Option<String>,
    #[facet(skip_serializing_if = Option::is_none)]
    pub semantic_key: Option<String>,
    pub semantic_provenance: Vec<EvidenceV1>,
    pub confidence: ProposalConfidenceV1,
    pub projection_fingerprint: String,
    pub source_snapshot_id: String,
    pub diagnostics: Vec<String>,
}

pub(super) fn validate_selector_proposal(proposal: &SelectorProposalV1) -> Result<()> {
    require_text(&proposal.id, "selectorProposal.id")?;
    validate_pinned_selection(&proposal.literal_witness)?;
    optional_text(
        proposal.semantic_provider.as_deref(),
        "selectorProposal.semanticProvider",
    )?;
    optional_text(
        proposal.semantic_key.as_deref(),
        "selectorProposal.semanticKey",
    )?;
    ensure_unique(
        proposal
            .semantic_provenance
            .iter()
            .map(|value| value.key.as_str()),
        "semantic-provenance key",
    )?;
    for evidence in &proposal.semantic_provenance {
        require_text(&evidence.key, "evidence.key")?;
        require_text(&evidence.value, "evidence.value")?;
    }
    require_sha256(
        &proposal.projection_fingerprint,
        "selectorProposal.projectionFingerprint",
    )?;
    require_text(
        &proposal.source_snapshot_id,
        "selectorProposal.sourceSnapshotId",
    )?;
    Ok(())
}
