use super::AddressedRangeV1;
use super::InvalidationKeyV1;
use super::SelectorEvaluationStatusV1;
use super::addressed_range_v1::validate_addressed_range;
use super::validate_contract_values::require_sha256;
use super::validate_contract_values::require_text;
use eyre::Result;
use facet::Facet;

#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct SelectorEvaluationResultV1 {
    pub selector_id: String,
    pub status: SelectorEvaluationStatusV1,
    pub ranges: Vec<AddressedRangeV1>,
    pub candidates: Vec<AddressedRangeV1>,
    pub invalidation_keys: Vec<InvalidationKeyV1>,
    pub diagnostics: Vec<String>,
}

pub(super) fn validate_selector_evaluation(evaluation: &SelectorEvaluationResultV1) -> Result<()> {
    require_text(&evaluation.selector_id, "evaluation.selectorId")?;
    for range in evaluation.ranges.iter().chain(&evaluation.candidates) {
        validate_addressed_range(range)?;
    }
    for key in &evaluation.invalidation_keys {
        require_text(&key.owner, "invalidationKey.owner")?;
        require_text(&key.generation, "invalidationKey.generation")?;
        require_sha256(&key.fingerprint, "invalidationKey.fingerprint")?;
    }
    Ok(())
}
