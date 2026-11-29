use crate::cli::spatial::coverage::run::spatial_coverage_invocation_output::SpatialCoverageInvocationOutput;
use crate::spatial::SpatialCoverageRunInput;
use facet::Facet;

#[derive(Debug, Facet)]
pub(super) struct SpatialCoverageRunOutput {
    pub(super) schema: String,
    pub(super) schema_version: u16,
    pub(super) arguments: SpatialCoverageRunInput,
    pub(super) action_tokens: Vec<String>,
    pub(super) artifact_destination: String,
    pub(super) invocation: SpatialCoverageInvocationOutput,
}
