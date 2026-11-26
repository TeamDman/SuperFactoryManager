use crate::cli::TargetArgs;
use crate::cli::spatial::coverage::run::spatial_coverage_invocation_output::SpatialCoverageInvocationOutput;
use crate::cli::spatial::coverage::run::spatial_coverage_run_output::SpatialCoverageRunOutput;
use crate::client::invoke_client_action;
use crate::discovery::discover_instances;
use crate::discovery::select_instance;
use crate::output::CliOutput;
use crate::spatial::SPATIAL_COVERAGE_RUN_OUTPUT_SCHEMA;
use crate::spatial::SPATIAL_COVERAGE_RUN_OUTPUT_SCHEMA_VERSION;
use crate::spatial::SpatialCoverageRunInput;
use crate::spatial::SpatialCoverageScope;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct SpatialCoverageRunArgs {
    /// Coverage scope: `document` or `workspace`.
    #[facet(args::positional)]
    pub scope: SpatialCoverageScope,
    /// Resolver-owned selector captured by the game, such as `focused`.
    #[facet(args::positional)]
    pub selector: String,
    /// Namespaced coverage profile, such as `sfm:strict_java_navigation`.
    #[facet(args::positional)]
    pub profile: String,
    /// Namespaced layout matrix, such as `sfm:auto_1_through_8`.
    #[facet(args::positional)]
    pub layout_matrix: String,
    /// Non-negative deterministic sampling seed.
    #[facet(args::positional)]
    pub seed: i64,
    /// Positive maximum semantic-query count.
    #[facet(args::positional)]
    pub budget: i64,
    /// `auto` or an explicit game-authorized artifact destination.
    #[facet(args::positional)]
    pub artifact_destination: String,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl SpatialCoverageRunArgs {
    fn input(&self) -> SpatialCoverageRunInput {
        SpatialCoverageRunInput {
            scope: self.scope,
            selector: self.selector.clone(),
            profile: self.profile.clone(),
            layout_matrix: self.layout_matrix.clone(),
            seed: self.seed,
            budget: self.budget,
            artifact_destination: self.artifact_destination.clone(),
        }
    }

    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        let input = self.input();
        let action_tokens = input.action_tokens()?;
        let snapshot = discover_instances().await?;
        let selected = select_instance(
            &snapshot,
            self.target.instance_pid,
            self.target.instance_id.as_deref(),
        )?;
        let result = invoke_client_action(&selected, action_tokens.clone()).await?;
        let artifact_destination = input.artifact_destination.clone();
        Ok(CliOutput::facet(SpatialCoverageRunOutput {
            schema: SPATIAL_COVERAGE_RUN_OUTPUT_SCHEMA.to_owned(),
            schema_version: SPATIAL_COVERAGE_RUN_OUTPUT_SCHEMA_VERSION,
            arguments: input,
            action_tokens,
            artifact_destination,
            invocation: SpatialCoverageInvocationOutput {
                instance_id: result.instance_id,
                process_id: result.process_id,
                request_id: result.request_id,
                canonical_action: result.canonical_action,
                result_code: result.result_code,
                feedback: result.feedback,
                structured_result_present: result.structured_result_present,
                structured_result_schema: result.structured_result_schema,
                structured_result_json: result.structured_result_json,
                resulting_screen_present: result.resulting_screen_present,
                resulting_screen: result.resulting_screen,
                workspace_present: result.workspace_present,
                workspace_panel_count: result.workspace_panel_count,
            },
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spatial_coverage_request_keeps_scope_and_sampling_parameters() {
        let run = SpatialCoverageRunArgs {
            scope: SpatialCoverageScope::Workspace,
            selector: "focused".to_owned(),
            profile: "sfm:strict_java_navigation".to_owned(),
            layout_matrix: "sfm:auto_1_through_8".to_owned(),
            seed: 17,
            budget: 2_500,
            artifact_destination: "artifact://requested".to_owned(),
            target: TargetArgs::default(),
        };
        assert_eq!(
            run.input().action_tokens().expect("canonical tokens"),
            [
                "sfm:spatial/coverage/run",
                "workspace",
                "focused",
                "sfm:strict_java_navigation",
                "sfm:auto_1_through_8",
                "17",
                "2500",
                "artifact://requested",
            ]
        );
    }
}
