use super::build_target::BuildTarget;
use super::execution_context::ExecutionContext;
use super::forge_build_holds::DependencyRemapHold;
use super::forge_build_holds::ForgeBuildHolds;
use super::forge_build_holds::ForgeDevHold;
use super::forge_build_holds::ForgeInputHold;
use super::forge_build_holds::McpHold;
use crate::cancellation::CancellationToken;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::VERSION_MANIFEST_URL;
use crate::jar_build::engine::execute_dependency_deobf;
use crate::jar_build::engine::execute_forge_userdev;
use crate::jar_build::engine::execute_mcp_config_joined;
use crate::jar_build::engine::execute_named_neoform_compile;
use crate::jar_build::engine::execute_neoform_userdev;
use crate::jar_build::engine::execute_package_and_reobfuscate;
use crate::jar_build::engine::execute_project_compile;
use crate::jar_build::engine::validate_named_native_build_target;
use std::time::Instant;

pub(in crate::jar_build::engine) fn ensure_forge_gradle_execution_supported(
    plan: &BuildPlan,
) -> eyre::Result<()> {
    if plan.forge_userdev.is_none() || plan.mcp_config.is_none() {
        eyre::bail!(
            "Minecraft {} did not resolve the ForgeGradle userdev plus MCPConfig inputs required by the current executor.",
            plan.minecraft_version
        );
    }

    Ok(())
}

pub(in crate::jar_build::engine) fn execute_build(
    plan: &BuildPlan,
    explain_rebuild: bool,
    target: BuildTarget,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    let context = ExecutionContext::new(plan, cancellation_token.clone())?;
    let mut held =
        execute_build_with_context(plan, &context, explain_rebuild, target, cancellation_token)?;
    held.dependency_remaps.clear();
    Ok(())
}

#[tracing::instrument(
    target = ENGINE_TRACE_TARGET,
    level = "info",
    skip_all,
    fields(
        branch = %plan.target_label(),
        mc = %plan.minecraft_version,
        loader = ?plan.loader_toolchain.kind,
        graph_nodes = plan.graph.len(),
        explain_rebuild,
        target = ?target,
    )
)]
pub(in crate::jar_build::engine) fn execute_build_with_context(
    plan: &BuildPlan,
    context: &ExecutionContext<'_>,
    explain_rebuild: bool,
    target: BuildTarget,
    cancellation_token: &CancellationToken,
) -> eyre::Result<ForgeBuildHolds> {
    cancellation_token.bail_if_cancelled()?;
    plan.recheck_named_inputs()?;
    validate_named_native_build_target(plan, target)?;
    let total_started = Instant::now();

    if explain_rebuild {
        for node in &plan.graph {
            tracing::info!(target: ENGINE_TRACE_TARGET, "{}: {}", node.id, node.rebuild_reason);
        }
    }

    record_build_input_resolution(context)?;

    if plan.identity.is_catalog_owned()
        && plan.loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev
    {
        execute_named_neoform_compile(context, target, total_started)?;
        return Ok(ForgeBuildHolds::default());
    }
    let held_forge_dev_jar: ForgeDevHold;
    let held_mcp: McpHold;
    let held_forge_mappings: McpHold;
    let mcp_inputs: ForgeInputHold;
    let forge_inputs: ForgeInputHold;
    if plan.loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
        held_forge_dev_jar = ForgeDevHold::default();
        held_mcp = McpHold::default();
        held_forge_mappings = McpHold::default();
        mcp_inputs = ForgeInputHold::default();
        forge_inputs = ForgeInputHold::default();
        let started = Instant::now();
        tracing::info!(target: ENGINE_TRACE_TARGET, "Build node execute-neoform-userdev: start");
        context.bail_if_cancelled()?;
        execute_neoform_userdev(context)?;
        context.bail_if_cancelled()?;
        tracing::info!(target: ENGINE_TRACE_TARGET,
            "Build node execute-neoform-userdev: done in {} ms",
            started.elapsed().as_millis()
        );
    } else {
        ensure_forge_gradle_execution_supported(plan)?;
        let started = Instant::now();
        tracing::info!(target: ENGINE_TRACE_TARGET, "Build node execute-mcp-config-joined: start");
        context.bail_if_cancelled()?;
        (held_mcp, mcp_inputs) = execute_mcp_config_joined(context)?;
        context.bail_if_cancelled()?;
        tracing::info!(target: ENGINE_TRACE_TARGET,
            "Build node execute-mcp-config-joined: done in {} ms",
            started.elapsed().as_millis()
        );

        let started = Instant::now();
        tracing::info!(target: ENGINE_TRACE_TARGET, "Build node execute-forge-userdev: start");
        context.bail_if_cancelled()?;
        (held_forge_dev_jar, held_forge_mappings, forge_inputs) =
            execute_forge_userdev(context, target)?;
        context.bail_if_cancelled()?;
        tracing::info!(target: ENGINE_TRACE_TARGET,
            "Build node execute-forge-userdev: done in {} ms",
            started.elapsed().as_millis()
        );
    }
    if target == BuildTarget::SourceOutputs {
        tracing::info!(target: ENGINE_TRACE_TARGET,
            "Rust transformed source outputs prepared in {} ms",
            total_started.elapsed().as_millis()
        );
        return Ok(ForgeBuildHolds {
            dependency_remaps: Vec::new(),
            _dev: held_forge_dev_jar,
            mcp: held_mcp,
            forge_mappings: held_forge_mappings,
            mcp_inputs,
            forge_inputs,
        });
    }
    let remaps = prepare_project_compile(context, target)?;
    finish_project_build(context, target, total_started)?;
    Ok(ForgeBuildHolds {
        dependency_remaps: remaps,
        _dev: held_forge_dev_jar,
        mcp: held_mcp,
        forge_mappings: held_forge_mappings,
        mcp_inputs,
        forge_inputs,
    })
}

fn record_build_input_resolution(context: &ExecutionContext<'_>) -> eyre::Result<()> {
    let plan = context.plan;
    tracing::info!(target: ENGINE_TRACE_TARGET, "Build node resolve-project-config: recording plan state");
    context.bail_if_cancelled()?;
    context.write_node_state(
        "resolve-project-config",
        &["gradle.properties", "versioned Gradle fragments"],
        &[plan.state_dir.join("last-plan.json")],
        "complete",
    )?;
    tracing::info!(target: ENGINE_TRACE_TARGET, "Build node resolve-maven-and-minecraft-inputs: recording resolved artifacts");
    context.bail_if_cancelled()?;
    context.write_node_state(
        "resolve-maven-and-minecraft-inputs",
        &[
            "Maven repositories",
            VERSION_MANIFEST_URL,
            "sfm-toolchain.lock.json",
        ],
        &[
            plan.maven_cache_dir.clone(),
            plan.minecraft_version_cache_dir.clone(),
            plan.minecraft_libraries_dir.clone(),
            plan.minecraft_assets_dir.clone(),
        ],
        "complete",
    )?;
    Ok(())
}

pub(in crate::jar_build::engine) fn execute_project_build(
    context: &ExecutionContext<'_>,
    target: BuildTarget,
    total_started: Instant,
) -> eyre::Result<()> {
    let _remaps = prepare_project_compile(context, target)?;
    finish_project_build(context, target, total_started)
}

pub(in crate::jar_build::engine) fn prepare_project_compile(
    context: &ExecutionContext<'_>,
    target: BuildTarget,
) -> eyre::Result<Vec<DependencyRemapHold>> {
    let started = Instant::now();
    tracing::info!(target: ENGINE_TRACE_TARGET, "Build node deobfuscate-mod-dependencies: start");
    context.bail_if_cancelled()?;
    let held_dependency_remaps = execute_dependency_deobf(context)?;
    context.bail_if_cancelled()?;
    tracing::info!(target: ENGINE_TRACE_TARGET,
        "Build node deobfuscate-mod-dependencies: done in {} ms",
        started.elapsed().as_millis()
    );
    let started = Instant::now();
    tracing::info!(target: ENGINE_TRACE_TARGET, "Build node compile-project: start");
    context.bail_if_cancelled()?;
    execute_project_compile(context, target)?;
    context.bail_if_cancelled()?;
    tracing::info!(target: ENGINE_TRACE_TARGET,
        "Build node compile-project: done in {} ms",
        started.elapsed().as_millis()
    );
    Ok(held_dependency_remaps)
}

pub(in crate::jar_build::engine) fn finish_project_build(
    context: &ExecutionContext<'_>,
    target: BuildTarget,
    total_started: Instant,
) -> eyre::Result<()> {
    let plan = context.plan;
    if target == BuildTarget::Jar {
        let started = Instant::now();
        tracing::info!(target: ENGINE_TRACE_TARGET, "Build node package-and-reobfuscate-jar: start");
        context.bail_if_cancelled()?;
        execute_package_and_reobfuscate(context)?;
        context.bail_if_cancelled()?;
        tracing::info!(target: ENGINE_TRACE_TARGET,
            "Build node package-and-reobfuscate-jar: done in {} ms",
            started.elapsed().as_millis()
        );

        if !plan.rust_output_jar.is_file() {
            eyre::bail!(
                "Build finished without producing Rust output jar: {}",
                plan.rust_output_jar.display()
            );
        }

        tracing::info!(target: ENGINE_TRACE_TARGET,
            "Rust jar build completed in {} ms",
            total_started.elapsed().as_millis()
        );
    } else {
        tracing::info!(target: ENGINE_TRACE_TARGET,
            "Rust run build outputs prepared in {} ms",
            total_started.elapsed().as_millis()
        );
    }

    Ok(())
}
