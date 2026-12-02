use super::validate_contract_values::ensure_unique;
use super::validate_contract_values::optional_text;
use super::validate_contract_values::require_text;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct ResumeStateV1 {
    #[facet(skip_serializing_if = Option::is_none)]
    pub active_query_id: Option<String>,
    #[facet(skip_serializing_if = Option::is_none)]
    pub active_query_expression: Option<String>,
    #[facet(skip_serializing_if = Option::is_none)]
    pub current_unit_id: Option<String>,
    pub deferred_unit_ids: Vec<String>,
    pub generation: u64,
}

impl ResumeStateV1 {
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            active_query_id: None,
            active_query_expression: None,
            current_unit_id: None,
            deferred_unit_ids: Vec::new(),
            generation: 0,
        }
    }
}

pub(super) fn validate_resume_state(
    resume: &ResumeStateV1,
    unit_ids: &BTreeSet<&str>,
) -> Result<()> {
    optional_text(
        resume.active_query_id.as_deref(),
        "resumeState.activeQueryId",
    )?;
    optional_text(
        resume.active_query_expression.as_deref(),
        "resumeState.activeQueryExpression",
    )?;
    optional_text(
        resume.current_unit_id.as_deref(),
        "resumeState.currentUnitId",
    )?;
    ensure_unique(
        resume.deferred_unit_ids.iter().map(String::as_str),
        "deferred unit id",
    )?;
    if let Some(current) = resume.current_unit_id.as_deref()
        && !unit_ids.contains(current)
    {
        return Err(eyre!("unknown current resume unit '{current}'"));
    }
    for deferred in &resume.deferred_unit_ids {
        require_text(deferred, "deferred unit id")?;
        if !unit_ids.contains(deferred.as_str()) {
            return Err(eyre!("unknown deferred unit '{deferred}'"));
        }
    }
    Ok(())
}
