use super::SpatialCoverageInvocationOutput;
use super::SpatialCoverageRunInput;
use facet::Facet;

/// The coverage request and the game action response.
#[derive(Debug, Facet)]
pub struct SpatialCoverageRunOutput {
    pub schema: String,
    pub schema_version: u16,
    pub arguments: SpatialCoverageRunInput,
    pub action_tokens: Vec<String>,
    pub artifact_destination: String,
    pub invocation: SpatialCoverageInvocationOutput,
}
