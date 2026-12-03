mod spatial_coverage_invocation_output;
mod spatial_coverage_run_input;
mod spatial_coverage_run_output;
mod spatial_coverage_scope;

pub use spatial_coverage_invocation_output::SpatialCoverageInvocationOutput;
pub use spatial_coverage_run_input::SpatialCoverageRunInput;
pub use spatial_coverage_run_output::SpatialCoverageRunOutput;
pub use spatial_coverage_scope::SpatialCoverageScope;

pub const SPATIAL_COVERAGE_RUN_ACTION: &str = "sfm:spatial/coverage/run";
pub const SPATIAL_COVERAGE_RUN_OUTPUT_SCHEMA: &str = "sfm.spatial-coverage-run/1";
pub const SPATIAL_COVERAGE_RUN_OUTPUT_SCHEMA_VERSION: u16 = 1;
