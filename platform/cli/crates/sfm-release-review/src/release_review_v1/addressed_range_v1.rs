use super::validate_contract_values::require_text;
use eyre::Result;
use eyre::eyre;
use facet::Facet;

#[derive(Clone, Debug, Eq, Facet, Ord, PartialEq, PartialOrd)]
#[facet(deny_unknown_fields)]
pub struct AddressedRangeV1 {
    pub document_revision_id: String,
    pub start_byte: usize,
    pub end_byte: usize,
}

pub(super) fn validate_addressed_range(range: &AddressedRangeV1) -> Result<()> {
    require_text(
        &range.document_revision_id,
        "addressedRange.documentRevisionId",
    )?;
    if range.end_byte < range.start_byte {
        return Err(eyre!("addressed range must be forward and non-negative"));
    }
    Ok(())
}
