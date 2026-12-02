use super::PinnedSelectionRangeV1;
use super::pinned_selection_range_v1::validate_pinned_range;
use super::validate_contract_values::require_text;
use eyre::Result;
use eyre::eyre;
use facet::Facet;

#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct PinnedSelectionV1 {
    pub selection_revision: String,
    pub source_expression: String,
    pub primary_range_index: usize,
    pub ranges: Vec<PinnedSelectionRangeV1>,
}

pub(super) fn validate_pinned_selection(selection: &PinnedSelectionV1) -> Result<()> {
    require_text(&selection.selection_revision, "selection.selectionRevision")?;
    require_text(&selection.source_expression, "selection.sourceExpression")?;
    if selection.ranges.is_empty() {
        return Err(eyre!("a pinned selection requires at least one range"));
    }
    if selection.primary_range_index >= selection.ranges.len() {
        return Err(eyre!("primary range index is outside the selection"));
    }
    for range in &selection.ranges {
        validate_pinned_range(range)?;
    }
    Ok(())
}
