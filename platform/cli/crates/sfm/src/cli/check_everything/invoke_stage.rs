use super::context_state::ContextState;
use super::invoke_source_stage::invoke_source_stage;
use super::stage::Stage;
use super::target_pipeline::TargetPipeline;
use crate::cli::output::CliOutput;
use eyre::Result;
use eyre::ensure;
use sfm_build::jar_build::BuildMode;
use sfm_build::jar_build::GameTestServerOptions;
use sfm_build::jar_build::RunAction;
use sfm_build::jar_build::RunRequest;
use sfm_build::jar_build::RunTestAction;
use sfm_build::jar_build::RunTestOptions;
use sfm_build::jar_build::engine::CompiledProjection;
use sfm_build::jar_build::engine::ProjectionOperation;
use sfm_core::cancellation::CancellationToken;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

pub(super) fn invoke_stage(
    ctx: &ContextState<'_>,
    target: &TargetPipeline<'_>,
    project: &Path,
    stage: Stage,
    cancellation: &CancellationToken,
    mut compiled: Option<&mut CompiledProjection<'_, '_>>,
) -> Result<(CliOutput, Option<PathBuf>)> {
    let key = target.key;
    cancellation.bail_if_cancelled()?;
    let mut native = |operation: ProjectionOperation<'_>| match compiled.as_deref_mut() {
        Some(compiled) => compiled.invoke(operation),
        None => target
            .native(ctx, cancellation)?
            .invoke(operation, cancellation),
    };
    match stage {
        Stage::Check => {
            let counts = ctx
                .checks
                .get(key)
                .ok_or_else(|| eyre::eyre!("matrix result missing for {key}"))?
                .as_ref()
                .map_err(|error| eyre::eyre!("{error:#}"))?;
            Ok((
                CliOutput::facet(BTreeMap::from([
                    ("selected", counts.selected),
                    ("omitted", counts.omitted),
                ])),
                None,
            ))
        }
        Stage::Headless => {
            native(ProjectionOperation::Run(&RunRequest::new(
                RunAction::GameTestServer(GameTestServerOptions {
                    game_test_filter: Some(ctx.filter.clone()),
                    ..Default::default()
                }),
            )))?;
            Ok((CliOutput::facet("GameTest server passed"), None))
        }
        Stage::Junit => {
            let filter = ctx.junit_filter.clone();
            native(ProjectionOperation::Test(&RunTestOptions {
                authority: ctx.junit_authority(cancellation)?,
                executable: ctx.homes.executable().clone(),
                action: RunTestAction::Run,
                filter,
                ..Default::default()
            }))?;
            Ok((CliOutput::facet("JUnit passed"), None))
        }
        Stage::Compile if ctx.output_name.is_some() => {
            native(ProjectionOperation::Test(&RunTestOptions {
                authority: ctx.junit_authority(cancellation)?,
                executable: ctx.homes.executable().clone(),
                action: RunTestAction::Compile,
                ..Default::default()
            }))?;
            Ok((CliOutput::facet("Compilation passed"), None))
        }
        Stage::Jar if ctx.output_name.is_some() => {
            let name = ctx
                .output_name
                .as_ref()
                .ok_or_else(|| eyre::eyre!("missing candidate JAR name"))?;
            fs::create_dir_all(project.join("build/libs"))?;
            native(ProjectionOperation::Build {
                mode: BuildMode::Build,
                output_name: Some(name),
            })?;
            let artifact = project.join("build/libs").join(name);
            ensure!(
                artifact.is_file(),
                "candidate JAR missing after packaging: {}",
                artifact.display()
            );
            Ok((CliOutput::facet("Candidate JAR built"), Some(artifact)))
        }
        Stage::Sync | Stage::Compile | Stage::Jar => {
            invoke_source_stage(ctx, project, stage, key, cancellation)
        }
    }
}
