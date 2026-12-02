use super::PinnedSelectionV1;
use super::SelectorProposalV1;
use super::pinned_selection_v1::validate_pinned_selection;
use super::selector_proposal_v1::validate_selector_proposal;
use super::validate_contract_values::require_text;
use eyre::Result;
use eyre::eyre;
use facet::Facet;

#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct CommentSelectorBindingV1 {
    pub comment_id: String,
    pub captured_selection: PinnedSelectionV1,
    pub selected_proposal: SelectorProposalV1,
}

pub(super) fn validate_selector_binding(binding: &CommentSelectorBindingV1) -> Result<()> {
    require_text(&binding.comment_id, "selectorBinding.commentId")?;
    validate_pinned_selection(&binding.captured_selection)?;
    validate_selector_proposal(&binding.selected_proposal)?;
    if binding.captured_selection != binding.selected_proposal.literal_witness {
        return Err(eyre!(
            "selected proposal must retain the exact captured literal witness"
        ));
    }
    Ok(())
}
