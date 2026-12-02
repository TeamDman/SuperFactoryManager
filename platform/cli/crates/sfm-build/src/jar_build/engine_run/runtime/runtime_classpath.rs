use super::super::build_execution::execution_context::ExecutionContext;
use super::run_classpath::RunClasspath;
use super::runtime_dependencies::resolve_neogradle_run_dependencies;
use super::runtime_dependencies::resolve_run_deobf_dependencies;
use super::runtime_dependencies::resolve_run_plain_dependencies;
use super::runtime_jars::ensure_client_extra_jar;
use super::runtime_jars::ensure_run_forge_dev_jar;
use super::runtime_jars::ensure_run_neoforge_dev_jars;
use super::runtime_jars::ensure_runtime_mcp_csv_mappings;
use crate::jar_build::ArtifactId;
use crate::jar_build::ArtifactPurpose;
use crate::jar_build::RunKind;
use crate::jar_build::RunOptions;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::ForgeUserdevConfig;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::dedup_paths_preserve_order;
use crate::jar_build::engine::read_zip_json_entry;
use crate::jar_build::engine::required_property;
use crate::jar_build::engine::resolve::Resolver;
use crate::jar_build::engine::resolve_current_minecraft_libraries;
use crate::jar_build::engine::resolve_forge_userdev_libraries;
use crate::jar_build::engine::resolve_forge_userdev_test_libraries;
use crate::jar_build::engine::should_include_plain_run_dependencies;
use crate::jar_build::engine::should_include_project_run_dependencies;
use crate::jar_build::runtime_session::RuntimeSession;
use eyre::Context as _;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

pub(super) fn run_mcp_mappings(plan: &BuildPlan) -> String {
    if let (Some(channel), Some(version)) = (
        plan.properties.get("mapping_channel"),
        plan.properties.get("mapping_version"),
    ) {
        return format!("{channel}_{version}");
    }
    format!("official_{}", plan.minecraft_version)
}

pub(super) fn run_lockfile_cache_artifact_paths(
    launch_classpath: &RunClasspath,
    modules: &[PathBuf],
) -> Vec<PathBuf> {
    dedup_paths_preserve_order(
        launch_classpath
            .legacy
            .iter()
            .cloned()
            .chain(launch_classpath.userdev_mods.iter().cloned())
            .chain(modules.iter().cloned())
            .collect(),
    )
}

pub(super) fn replace_placeholders(input: &str, replacements: &[(&str, &str)]) -> String {
    replacements
        .iter()
        .fold(input.to_string(), |output, (needle, replacement)| {
            output.replace(needle, replacement)
        })
}

pub(super) fn resolve_forge_userdev_modules(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
) -> eyre::Result<Vec<PathBuf>> {
    let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_forge_userdev_modules")
        .entered();
    let config: ForgeUserdevConfig = {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_forge_userdev_modules_read_config").entered();
        read_zip_json_entry(
            &context
                .artifact(ArtifactId::from("forge-userdev"))?
                .cache_path,
            "config.json",
        )?
    };
    let mut artifacts = Vec::new();
    for (index, coordinate) in config.modules.into_iter().enumerate() {
        context.bail_if_cancelled()?;
        artifacts.push((
            ArtifactId::from(format!("forge-userdev-module-{index}")),
            MavenCoordinate::parse(&coordinate)?,
            ArtifactPurpose::from("Forge userdev module path"),
        ));
    }
    let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
        "resolve_forge_userdev_modules_resolve_artifacts",
        modules = artifacts.len()
    )
    .entered();
    Ok(resolver
        .resolve_artifacts(artifacts)?
        .into_iter()
        .map(|artifact| artifact.cache_path)
        .collect())
}

#[tracing::instrument(
    target = ENGINE_TRACE_TARGET,
    level = "info",
    skip_all,
    fields(
        mc = %context.plan.minecraft_version,
        kind = kind.command_name(),
    )
)]
pub(super) fn resolve_run_classpath(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
    kind: RunKind,
    run_options: &RunOptions,
) -> eyre::Result<RunClasspath> {
    if context.plan.loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
        let _span =
            tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_run_classpath_neogradle")
                .entered();
        return resolve_neogradle_run_classpath(context, resolver, kind, run_options);
    }

    let mut legacy = Vec::new();
    {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_run_classpath_ensure_forge_dev_jar").entered();
        legacy.push(ensure_run_forge_dev_jar(context)?);
    };
    {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_run_classpath_ensure_client_extra_jar").entered();
        legacy.push(ensure_client_extra_jar(context)?);
    };
    {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_run_classpath_ensure_mcp_csv_mappings").entered();
        legacy.push(ensure_runtime_mcp_csv_mappings(context)?);
    };
    {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_run_classpath_minecraft_libraries").entered();
        legacy.extend(resolve_current_minecraft_libraries(
            context,
            &resolver.client,
        )?);
    };
    {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_run_classpath_forge_userdev_libraries").entered();
        legacy.extend(resolve_forge_userdev_libraries(context, resolver)?);
    };
    if should_include_plain_run_dependencies(kind, run_options) {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_run_classpath_plain_dependencies").entered();
        legacy.extend(resolve_run_plain_dependencies(context, resolver, kind)?);
    } else {
        tracing::info!(target: ENGINE_TRACE_TARGET,
            kind = kind.command_name(),
            "run kind does not include plain project runtime libraries"
        );
    }

    let (userdev_mods, held_dependency_remaps) = if should_include_project_run_dependencies(
        kind,
        run_options,
    ) {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_run_classpath_deobf_dependencies").entered();
        resolve_run_deobf_dependencies(context, resolver, kind)?
    } else {
        tracing::info!(target: ENGINE_TRACE_TARGET,
            kind = kind.command_name(),
            "solo client launch: skipping deobfuscated dependency mod jars"
        );
        (Vec::new(), Vec::new())
    };
    let legacy = {
        let _span =
            tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_run_classpath_dedup_legacy", entries = legacy.len())
                .entered();
        dedup_paths_preserve_order(legacy)
    };
    let userdev_mods = {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
            "resolve_run_classpath_dedup_userdev_mods",
            entries = userdev_mods.len()
        )
        .entered();
        dedup_paths_preserve_order(userdev_mods)
    };
    tracing::info!(target: ENGINE_TRACE_TARGET,
        legacy_entries = legacy.len(),
        userdev_mods = userdev_mods.len(),
        "run_classpath resolved"
    );
    Ok(RunClasspath {
        legacy,
        userdev_mods,
        held_dependency_remaps,
    })
}

fn resolve_neogradle_run_classpath(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
    kind: RunKind,
    run_options: &RunOptions,
) -> eyre::Result<RunClasspath> {
    let mut legacy = Vec::new();
    {
        let _span =
            tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_neogradle_run_classpath_minecraft_libraries").entered();
        legacy.extend(resolve_current_minecraft_libraries(
            context,
            &resolver.client,
        )?);
    };
    {
        let _span =
            tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_neogradle_run_classpath_userdev_libraries").entered();
        legacy.extend(resolve_forge_userdev_libraries(context, resolver)?);
    };
    {
        let _span =
            tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_neogradle_run_classpath_client_extra_jar").entered();
        legacy.push(ensure_client_extra_jar(context)?);
    };
    {
        let _span =
            tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_neogradle_run_classpath_dev_jars", kind = %kind.command_name())
                .entered();
        legacy.extend(ensure_run_neoforge_dev_jars(context, kind)?);
    };

    let (libraries, project_mods) = resolve_neogradle_run_dependencies(context, kind, run_options)?;
    legacy.extend(libraries);

    let mut userdev_mods = Vec::new();
    if matches!(kind, RunKind::GameTestServer) {
        let _span =
            tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_neogradle_run_classpath_test_libraries").entered();
        userdev_mods.extend(resolve_forge_userdev_test_libraries(context, resolver)?);
    }
    userdev_mods.extend(project_mods);

    let legacy = {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
            "resolve_neogradle_run_classpath_dedup_legacy",
            entries = legacy.len()
        )
        .entered();
        dedup_paths_preserve_order(legacy)
    };
    let userdev_mods = {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
            "resolve_neogradle_run_classpath_dedup_userdev_mods",
            entries = userdev_mods.len()
        )
        .entered();
        dedup_paths_preserve_order(userdev_mods)
    };
    tracing::info!(target: ENGINE_TRACE_TARGET,
        legacy_entries = legacy.len(),
        userdev_mods = userdev_mods.len(),
        "neogradle_run_classpath resolved"
    );
    Ok(RunClasspath {
        legacy,
        userdev_mods,
        held_dependency_remaps: Vec::new(),
    })
}

pub(in crate::jar_build::engine::engine_run) fn write_classpath_file(
    path: &Path,
    classpath: &[PathBuf],
) -> eyre::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let lines = classpath
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>();
    fs::write(path, format!("{}\n", lines.join("\n")))
        .wrap_err_with(|| format!("Failed to write {}", path.display()))
}

pub(super) fn run_source_roots(
    context: &ExecutionContext<'_>,
    session: &RuntimeSession,
) -> eyre::Result<String> {
    let mod_id = required_property(&context.plan.properties, "mod_id")?;
    #[cfg(windows)]
    if let Some(roots) = session.shared_roots() {
        return Ok(roots
            .iter()
            .map(|root| format!("{mod_id}%%{}", root.display()))
            .collect::<Vec<_>>()
            .join(";"));
    }
    Ok(format!(
        "{mod_id}%%{}",
        session.receipt.mod_root().display()
    ))
}

pub(super) fn kind_extra_program_args(
    plan: &BuildPlan,
    kind: RunKind,
) -> eyre::Result<Vec<String>> {
    if !matches!(kind, RunKind::Data) {
        return Ok(Vec::new());
    }
    Ok(vec![
        "--mod".to_string(),
        required_property(&plan.properties, "mod_id")?.to_string(),
        "--all".to_string(),
        "--output".to_string(),
        plan.minecraft_dir
            .join("src")
            .join("generated")
            .join("resources")
            .display()
            .to_string(),
        "--existing".to_string(),
        plan.minecraft_dir
            .join("src")
            .join("main")
            .join("resources")
            .display()
            .to_string(),
    ])
}
