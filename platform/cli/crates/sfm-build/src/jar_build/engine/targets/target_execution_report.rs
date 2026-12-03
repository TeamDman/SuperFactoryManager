use crate::branch_targets::BranchName;
use crate::branch_targets::WorktreeTarget;
use crate::jar_build::engine::diagnostics::target_diagnostics;
use crate::jar_build::engine::model::BuildPlan;
use std::time::Duration;
use std::time::SystemTime;

#[derive(Debug)]
pub(in crate::jar_build::engine) struct TargetExecutionReport {
    pub(in crate::jar_build::engine) branch: BranchName,
    pub(in crate::jar_build::engine) duration: Duration,
    pub(in crate::jar_build::engine) warning_count: usize,
    pub(in crate::jar_build::engine) error_count: usize,
    pub(in crate::jar_build::engine) bail_message: Option<String>,
}

impl TargetExecutionReport {
    pub(in crate::jar_build::engine) fn from_result(
        target: &WorktreeTarget,
        started_at: SystemTime,
        duration: Duration,
        result: &eyre::Result<BuildPlan>,
    ) -> Self {
        let plan = result.as_ref().ok();
        let diagnostics = target_diagnostics(target, plan, started_at);
        Self {
            branch: target.branch.clone(),
            duration,
            warning_count: diagnostics.warnings,
            error_count: diagnostics.errors,
            bail_message: result.as_ref().err().map(ToString::to_string),
        }
    }
}
