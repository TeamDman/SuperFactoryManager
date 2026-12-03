use super::target_jar_compare_report::TargetJarCompareReport;
use crate::jar_build::engine::targets::TargetFailure;

#[derive(Debug, Default)]
pub(in crate::jar_build::engine) struct CompareExecutionSummary {
    pub(in crate::jar_build::engine) reports: Vec<TargetJarCompareReport>,
    pub(in crate::jar_build::engine) failures: Vec<TargetFailure>,
}
