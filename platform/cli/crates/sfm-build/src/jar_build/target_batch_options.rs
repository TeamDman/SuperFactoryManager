use super::ErrorAction;
use super::Parallelism;

/// Scheduling and failure policy for a multi-target operation.
#[derive(Clone, Copy, Debug, Default)]
pub struct TargetBatchOptions {
    pub error_action: ErrorAction,
    pub parallelism: Parallelism,
}
