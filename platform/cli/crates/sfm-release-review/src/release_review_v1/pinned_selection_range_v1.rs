use super::SelectionDirectionV1;
use super::validate_contract_values::require_sha256;
use super::validate_contract_values::require_text;
use eyre::Result;
use eyre::eyre;
use facet::Facet;

#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct PinnedSelectionRangeV1 {
    pub direction: SelectionDirectionV1,
    pub document_revision_id: String,
    pub document_sha256: String,
    pub start_byte: usize,
    pub end_byte: usize,
}

pub(super) fn validate_pinned_range(range: &PinnedSelectionRangeV1) -> Result<()> {
    require_text(
        &range.document_revision_id,
        "selectionRange.documentRevisionId",
    )?;
    require_sha256(&range.document_sha256, "selectionRange.documentSha256")?;
    if range.end_byte < range.start_byte {
        return Err(eyre!(
            "pinned selection range must be forward and non-negative"
        ));
    }
    Ok(())
}
