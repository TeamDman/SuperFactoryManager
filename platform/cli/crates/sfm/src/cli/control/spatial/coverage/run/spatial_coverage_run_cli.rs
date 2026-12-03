use crate::cli::control::TargetArgs;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_control::spatial::SpatialCoverageRunInput;
use sfm_control::spatial::SpatialCoverageScope;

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
        let output = input.execute(&self.target.into()).await?;
        Ok(CliOutput::facet(output))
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
