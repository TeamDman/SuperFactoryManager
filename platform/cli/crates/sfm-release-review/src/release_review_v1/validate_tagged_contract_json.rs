use super::release_review_tagged_surface_json::ReleaseReviewTaggedSurfaceJson;
use super::selector_binding_tagged_surface_json::SelectorBindingTaggedSurfaceJson;
use super::selector_proposal_tagged_surface_json::SelectorProposalTaggedSurfaceJson;
use crate::release_review_capture::validate_wire_types;
use crate::review_session_v2::validate_selection_rule_json;
use crate::review_session_v2::validate_tagged_contract_json as validate_session_tagged_contract_json;
use eyre::Result;
use eyre::eyre;
use facet_json::from_str;

pub(crate) fn validate_tagged_contract_json(input: &str) -> Result<()> {
    let surface: ReleaseReviewTaggedSurfaceJson = from_str(input)
        .map_err(|error| eyre!("invalid release-review tagged surface: {error:?}"))?;
    validate_session_tagged_contract_json(surface.review_session.as_str())?;
    for binding in surface.repository_bindings {
        if let Some(capture) = binding.working_tree_capture {
            validate_wire_types(capture.as_str())?;
        }
    }
    for binding in surface.selector_bindings {
        let binding: SelectorBindingTaggedSurfaceJson = from_str(binding.as_str())
            .map_err(|error| eyre!("invalid selector-binding tagged surface: {error:?}"))?;
        let proposal: SelectorProposalTaggedSurfaceJson =
            from_str(binding.selected_proposal.as_str())
                .map_err(|error| eyre!("invalid selector-proposal tagged surface: {error:?}"))?;
        validate_selection_rule_json(proposal.selection_rule.as_str())?;
    }
    Ok(())
}
