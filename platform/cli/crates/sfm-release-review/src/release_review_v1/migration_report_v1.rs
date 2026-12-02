use super::AddressedRangeV1;
use super::MigrationDecisionV1;
use super::PinnedSelectionRangeV1;
use super::SelectorEvaluationResultV1;
use super::addressed_range_v1::validate_addressed_range;
use super::pinned_selection_range_v1::validate_pinned_range;
use super::selector_evaluation_result_v1::validate_selector_evaluation;
use super::validate_contract_values::optional_text;
use super::validate_contract_values::require_text;
use eyre::Result;
use eyre::eyre;
use facet::Facet;

#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct MigrationReportV1 {
    pub id: String,
    pub source_selector_id: String,
    pub source_evaluation: SelectorEvaluationResultV1,
    pub candidate_evaluation: SelectorEvaluationResultV1,
    pub old_witnesses: Vec<PinnedSelectionRangeV1>,
    pub new_candidates: Vec<AddressedRangeV1>,
    pub decision: MigrationDecisionV1,
    #[facet(skip_serializing_if = Option::is_none)]
    pub decision_comment_id: Option<String>,
}

pub(super) fn validate_migration_report(report: &MigrationReportV1) -> Result<()> {
    require_text(&report.id, "migration.id")?;
    require_text(&report.source_selector_id, "migration.sourceSelectorId")?;
    validate_selector_evaluation(&report.source_evaluation)?;
    validate_selector_evaluation(&report.candidate_evaluation)?;
    for witness in &report.old_witnesses {
        validate_pinned_range(witness)?;
    }
    for candidate in &report.new_candidates {
        validate_addressed_range(candidate)?;
    }
    optional_text(
        report.decision_comment_id.as_deref(),
        "migration.decisionCommentId",
    )?;
    if report.decision != MigrationDecisionV1::Unresolved && report.decision_comment_id.is_none() {
        return Err(eyre!(
            "a migration decision requires an ordinary decision comment id"
        ));
    }
    Ok(())
}
