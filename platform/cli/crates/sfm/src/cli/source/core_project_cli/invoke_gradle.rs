use super::super::core_project_gradle::GradleRunOptions;
use super::super::core_project_gradle::development_mod_version;
use super::super::core_project_gradle::game_test_exit_override;
use super::super::core_project_gradle::gradle_property;
use super::super::core_project_gradle::report_build_artifacts;
use super::super::core_project_gradle::run_project_gradle;
use super::super::core_project_gradle::validate_gradle_profile;
use super::super::core_project_gradle::validate_gradle_task;
use super::CoreProjectGradleArgs;
use super::core_project_report::project_report;
use super::generation_policy::GenerationPolicy;
use crate::cli::output::CliOutput;
use eyre::Result;
use eyre::ensure;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_build::jdk::resolve_exact_java_for_minecraft_dir;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::CacheHome;
use sfm_projection::core_catalog::CoreCatalog;
use sfm_projection::core_inputs::CORE_ROOT;
use sfm_projection::core_inputs::CoreProjectInputs;
use sfm_projection::core_inputs::discover_core_source_files;
use sfm_projection::projection_environment::ProjectionEnvironment;
use sfm_projection::sync::SyncMode;
use std::path::Path;

pub(super) fn invoke_gradle(
    host: &MinecraftToolchainEnvironment,
    args: CoreProjectGradleArgs,
    run: bool,
    cancellation: &CancellationToken,
    invocation_dir: &Path,
    cache_home: &CacheHome,
) -> Result<CliOutput> {
    cancellation.bail_if_cancelled()?;
    let task = args
        .task
        .as_deref()
        .unwrap_or(if run { "runClient" } else { "jar" });
    validate_gradle_task(task)?;
    if let Some(profile) = &args.gradle_profile {
        validate_gradle_profile(profile)?;
    }
    // Release builds and runs cannot silently regenerate checked-in sources.
    // Development writes are confined to a declared, ignored catalog root.
    let report = project_report(
        &args.project,
        GenerationPolicy::BuildRun,
        "prepare_build_run",
        &None,
        cancellation,
        invocation_dir,
    )?;
    let loaded = CoreCatalog::load(args.project.root()?, invocation_dir)?;
    ensure!(
        loaded.catalog_sha256() == report.catalog_sha256.as_str()
            && loaded.feature_definitions_sha256() == report.feature_definitions_sha256.as_str()
            && loaded.catalog.context_identity(&args.project.projection)?
                == report.context_identity,
        "named build inputs changed after generation; retry with the current catalog"
    );
    let entry = loaded.catalog.entry(&args.project.projection)?;
    let target = entry.target_id()?;
    let project_root = loaded.repo_root.join(&report.project_dir);
    let inventory = discover_core_source_files(&loaded.repo_root.join(CORE_ROOT))?;
    ensure!(
        inventory.identity()? == report.authored_source_inventory_sha256,
        "authored membership changed after generation"
    );
    let metadata = CoreProjectInputs::for_catalog(&loaded)?;
    let java_major = u32::from(
        metadata
            .targets
            .get(target)
            .ok_or_else(|| eyre::eyre!("missing named build target"))?
            .java_major,
    );
    let explicit_home = args.java_home.map(|path| {
        if path.is_absolute() {
            path
        } else {
            invocation_dir.join(path)
        }
    });
    let resolved = resolve_exact_java_for_minecraft_dir(
        host,
        &project_root,
        java_major,
        explicit_home.as_deref(),
        cache_home,
    )?;
    let home = resolved
        .home
        .as_deref()
        .ok_or_else(|| eyre::eyre!("selected JDK has no home; specify --java-home"))?;
    let version = match entry.environment {
        ProjectionEnvironment::Release => gradle_property(&project_root, "mod_version")?,
        ProjectionEnvironment::Dev => development_mod_version(&project_root)?,
    };
    let init_script = game_test_exit_override(&loaded.repo_root, target, task);
    cancellation.bail_if_cancelled()?;
    // JDK acquisition can take long enough for an editor to change inputs.
    // Refuse stale or edited output immediately before launching Gradle.
    project_report(
        &args.project,
        GenerationPolicy::Requested(SyncMode::Check),
        "pre_launch_check",
        &None,
        cancellation,
        invocation_dir,
    )?;
    run_project_gradle(
        &project_root,
        task,
        &version,
        home,
        &GradleRunOptions {
            profile: args.gradle_profile.as_deref(),
            offline: args.offline,
            init_script: init_script.as_deref(),
        },
        cancellation,
    )?;
    if !run {
        report_build_artifacts(&project_root, task, &version)?;
    }
    Ok(CliOutput::none())
}
