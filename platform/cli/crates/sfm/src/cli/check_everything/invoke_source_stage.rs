use super::context_state::ContextState;
use super::jar_preservation::generated_jars;
use super::jar_preservation::preserve_generated_jar;
use super::stage::Stage;
use crate::cli::output::CliOutput;
use crate::cli::source::CoreProjectArgs;
use crate::cli::source::CoreProjectCommand;
use crate::cli::source::CoreProjectCompileArgs;
use crate::cli::source::CoreProjectSelectionArgs;
use crate::cli::source::CoreProjectSyncArgs;
use eyre::Result;
use eyre::ensure;
use sfm_core::cancellation::CancellationToken;
use std::path::Path;
use std::path::PathBuf;

pub(super) fn invoke_source_stage(
    ctx: &ContextState<'_>,
    project: &Path,
    stage: Stage,
    key: &str,
    cancellation: &CancellationToken,
) -> Result<(CliOutput, Option<PathBuf>)> {
    let selection = CoreProjectSelectionArgs {
        repo_root: Some(ctx.catalog.repo_root.as_path().to_owned()),
        projection: key.to_owned(),
    };
    let command = match stage {
        Stage::Sync => CoreProjectCommand::Sync(CoreProjectSyncArgs {
            project: selection,
            allow_dirty: ctx.allow_dirty.clone(),
        }),
        Stage::Compile | Stage::Jar => {
            let args = CoreProjectCompileArgs {
                project: selection,
                dependency_profile: Some("rust-toolchain".to_owned()),
                java_home: ctx.java_home.clone(),
                cache_root: ctx.cache_root.clone(),
                isolated_project_cache: None,
                rebuild_shared_mcp: false,
                output_name: (stage == Stage::Jar)
                    .then(|| ctx.output_name.clone())
                    .flatten(),
                explain_rebuild: false,
                wait_for_build_lock: false,
            };
            if stage == Stage::Compile {
                CoreProjectCommand::Compile(args)
            } else {
                if ctx.output_name.is_none() {
                    preserve_generated_jar(
                        &ctx.state_root,
                        key,
                        &project.join("build/libs"),
                        &ctx.run_id,
                        ctx.fresh,
                    )?;
                }
                CoreProjectCommand::Jar(args)
            }
        }
        Stage::Check | Stage::Junit | Stage::Headless => unreachable!("source stage dispatch"),
    };
    let output = CoreProjectArgs { command }.invoke_in(cancellation, project, ctx.homes)?;
    let artifact = if stage == Stage::Jar && output.exit_code() == 0 {
        let libs = project.join("build/libs");
        let jars = if let Some(name) = &ctx.output_name {
            vec![libs.join(name)]
        } else {
            generated_jars(&libs)?
        };
        let [jar] = jars.as_slice() else {
            eyre::bail!("expected one generated JAR in {}", project.display());
        };
        ensure!(jar.is_file(), "generated JAR is missing: {}", jar.display());
        Some(jar.clone())
    } else {
        None
    };
    Ok((output, artifact))
}
