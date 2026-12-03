use super::target_execution_report::TargetExecutionReport;
use super::target_failure::TargetFailure;
use crate::jar_build::engine::model::BuildPlan;

#[derive(Debug, Default)]
pub(in crate::jar_build::engine) struct TargetExecutionSummary {
    pub(in crate::jar_build::engine) plans: Vec<BuildPlan>,
    pub(in crate::jar_build::engine) failures: Vec<TargetFailure>,
    pub(in crate::jar_build::engine) reports: Vec<TargetExecutionReport>,
}
