use crate::branch_targets::WorktreeTarget;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jdk;
use crate::paths::CacheHome;
use crate::prism::meta::PrismLoaderSelection;
use crate::prism::meta::resolve_loader_component;
use crate::prism::meta::resolve_lwjgl_component;
use eyre::Context;
use facet::Facet;
use std::fs::read_to_string;
use std::path::Path;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct PrismInstancePlan {
    pub branch: String,
    pub minecraft_version: String,
    pub loader: PrismLoaderComponent,
    pub java: PrismJavaPlan,
    pub lwjgl: Option<PrismComponent>,
}

#[derive(Clone, Debug)]
pub struct PrismLoaderReport {
    pub branch: String,
    pub minecraft_version: String,
    pub loader_uid: String,
    pub loader_name: String,
    pub pinned: String,
    pub recommended: Option<String>,
    pub latest: Option<String>,
    pub selected: String,
    pub java_major: u32,
    pub java_path: PathBuf,
}

#[derive(Clone, Debug)]
pub struct PrismLoaderComponent {
    pub cached_name: String,
    pub uid: String,
    pub version: String,
    pub pinned_version: String,
    pub recommended_version: Option<String>,
    pub latest_version: Option<String>,
}

#[derive(Clone, Debug)]
pub struct PrismJavaPlan {
    pub executable: PathBuf,
    pub home: Option<PathBuf>,
    pub major_version: u32,
    pub version_output: String,
}

#[derive(Clone, Debug)]
pub struct PrismComponent {
    pub cached_name: String,
    pub uid: String,
    pub version: String,
    pub dependency_only: bool,
}

#[derive(Debug, Facet)]
struct LastBuildPlan {
    branch_name: String,
    minecraft_version: String,
    java_release: u32,
    loader_toolchain: LastBuildLoaderToolchainPlan,
}

#[derive(Debug, Facet)]
struct LastBuildLoaderToolchainPlan {
    base_coordinate: String,
}

/// Build the Prism instance plan for a worktree from the last clean-slate build plan.
///
/// # Errors
///
/// Returns an error if the worktree has no build plan or Prism metadata cannot be resolved.
pub fn instance_plan_for_target(
    host: &MinecraftToolchainEnvironment,
    target: &WorktreeTarget,
    loader_selection: PrismLoaderSelection,
    java_home: Option<&Path>,
    cache_home: &CacheHome,
) -> eyre::Result<PrismInstancePlan> {
    let plan = read_last_build_plan(target.worktree_path.as_path())?;
    let loader = resolve_loader_component(
        &plan.minecraft_version,
        &plan.loader_toolchain.base_coordinate,
        loader_selection,
    )?;
    let lwjgl = resolve_lwjgl_component(&plan.minecraft_version)?;
    let runtime_java = jdk::resolve_exact_java_for_minecraft_dir(
        host,
        &target
            .worktree_path
            .as_path()
            .join("platform")
            .join("minecraft"),
        plan.java_release,
        java_home,
        cache_home,
    )?;
    Ok(PrismInstancePlan {
        branch: plan.branch_name,
        minecraft_version: plan.minecraft_version,
        loader,
        java: PrismJavaPlan {
            executable: runtime_java.executable,
            home: runtime_java.home,
            major_version: runtime_java.major_version,
            version_output: runtime_java.version_output,
        },
        lwjgl,
    })
}

/// Resolve loader report rows for the selected worktree.
///
/// # Errors
///
/// Returns an error if build plans or Prism metadata cannot be read.
pub fn loader_report_for_target(
    host: &MinecraftToolchainEnvironment,
    target: &WorktreeTarget,
    loader_selection: PrismLoaderSelection,
    cache_home: &CacheHome,
) -> eyre::Result<PrismLoaderReport> {
    let plan = instance_plan_for_target(host, target, loader_selection, None, cache_home)?;
    Ok(PrismLoaderReport {
        branch: plan.branch,
        minecraft_version: plan.minecraft_version,
        loader_uid: plan.loader.uid,
        loader_name: plan.loader.cached_name,
        pinned: plan.loader.pinned_version,
        recommended: plan.loader.recommended_version,
        latest: plan.loader.latest_version,
        selected: plan.loader.version,
        java_major: plan.java.major_version,
        java_path: plan.java.executable,
    })
}

fn read_last_build_plan(worktree_path: &Path) -> eyre::Result<LastBuildPlan> {
    let plan_path = worktree_path
        .join("platform")
        .join("minecraft")
        .join("build")
        .join("sfm-toolchain")
        .join("state")
        .join("last-plan.json");
    let content = read_to_string(&plan_path)
        .wrap_err_with(|| format!("Failed to read build plan: {}", plan_path.display()))?;
    facet_json::from_str(&content)
        .wrap_err_with(|| format!("Failed to parse build plan: {}", plan_path.display()))
}
