use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::LoaderToolchainKind;
use eyre::Context as _;
use std::fs;
use std::path::Path;
use tracing::info;
use tracing::warn;

pub(in crate::jar_build::engine) fn write_last_plan_output(plan: &BuildPlan) -> eyre::Result<()> {
    fs::create_dir_all(&plan.state_dir)?;
    let plan_json = facet_json::to_string_pretty(plan)?;
    let last_plan_path = plan.state_dir.join("last-plan.json");
    fs::write(&last_plan_path, &plan_json)
        .wrap_err_with(|| format!("Failed to write {}", last_plan_path.display()))?;

    Ok(())
}

pub(in crate::jar_build::engine) fn write_requested_plan_outputs(
    plans: &[BuildPlan],
    requested_path: Option<&Path>,
) -> eyre::Result<()> {
    let Some(path) = requested_path else {
        return Ok(());
    };

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let plan_json = if let [plan] = plans {
        facet_json::to_string_pretty(plan)?
    } else {
        facet_json::to_string_pretty(&plans)?
    };
    fs::write(path, &plan_json).wrap_err_with(|| format!("Failed to write {}", path.display()))?;

    Ok(())
}

pub(in crate::jar_build::engine) fn print_plan_summary(plan: &BuildPlan) {
    let dependency_label = if plan.loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
        "project deps"
    } else {
        "fg.deobf deps"
    };
    let lines = [
        "Clean-slate jar build plan resolved.".to_string(),
        format!("Minecraft:    {}", plan.minecraft_version),
        format!("Worktree:     {}", plan.repository_root().display()),
        format!("Gradle jar:   {}", plan.gradle_output_jar.display()),
        format!("Rust jar:     {}", plan.rust_output_jar.display()),
        format!("Java:         {}", plan.java.executable.display()),
        format!("Java source:  {}", plan.java.selection),
        format!(
            "Java pin:     {}",
            plan.java.pin_url.as_deref().unwrap_or("none")
        ),
        format!(
            "Java SHA512:  {}",
            plan.java.pin_sha512.as_deref().unwrap_or("none")
        ),
        format!("Java release: {}", plan.java_release),
        format!("Common cache: {}", plan.common_cache_dir.display()),
        format!(
            "Toolchain:    {:?} ({})",
            plan.loader_toolchain.kind, plan.loader_toolchain.userdev_coordinate
        ),
        format!(
            "State:        {}",
            plan.state_dir.join("last-plan.json").display()
        ),
        format!("Lockfile:     {}", plan.lockfile_path.display()),
        format!("Artifacts:    {}", plan.artifacts.len()),
        format!(
            "Portable:     {}/{} artifacts",
            plan.artifact_portability.portable_artifacts, plan.artifact_portability.total_artifacts
        ),
        format!("{dependency_label}: {}", plan.dependencies.len()),
        format!("Graph nodes:  {}", plan.graph.len()),
    ];
    for line in lines {
        info!(target: ENGINE_TRACE_TARGET, "{line}");
    }

    for warning in &plan.warnings {
        warn!(target: ENGINE_TRACE_TARGET, "Warning: {warning}");
    }
}
