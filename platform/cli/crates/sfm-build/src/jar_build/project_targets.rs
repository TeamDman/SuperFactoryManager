use super::BuildSelection;
use super::TargetBatchOptions;
use std::path::PathBuf;

/// Projects selected for one native operation.
#[derive(Clone, Debug)]
pub struct ProjectTargets {
    pub selection: BuildSelection,
    /// Skip initial comprehensive source checks for development projections.
    pub skip_source_checks: bool,
    pub batch: TargetBatchOptions,
    pub plan_json: Option<PathBuf>,
}
