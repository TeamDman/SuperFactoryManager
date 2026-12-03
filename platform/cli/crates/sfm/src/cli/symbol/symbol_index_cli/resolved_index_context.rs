use super::symbol_index_status_output::status_for_probe;
use super::symbol_index_status_output::status_output;
use crate::cli::output::CliOutput;
use sfm_build::branch_selector::BranchSelector;
use sfm_build::dependency_classfile_stubs::LockedMinecraftClassfileStubSource;
use sfm_build::dependency_classfile_stubs::attach_locked_minecraft_classfile_stub_source;
use sfm_build::dependency_inventory::DependencyInventory;
use sfm_build::dependency_locked_sources::LockedArtifactSource;
use sfm_build::dependency_locked_sources::acquire_locked_artifact_sources;
use sfm_build::dependency_locked_sources::derive_locked_loader_artifact_sources;
use sfm_build::dependency_locked_sources::derive_locked_loader_artifact_sources_for_runtime;
use sfm_build::dependency_sources::SourcePreflight;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use sfm_core::payload_fetcher::http_fetcher;
use sfm_java_analysis::java_analysis::DependencyIndexBuildArtifacts;
use sfm_java_analysis::java_analysis::DependencySymbolIndexIdentity;
use sfm_java_analysis::java_analysis::DependencySymbolIndexManifest;
use sfm_java_analysis::java_analysis::DependencySymbolIndexStore;
use sfm_java_analysis::java_analysis::JavaAnalysisContextOutput;
use sfm_java_analysis::java_analysis::JavaClasspathMode;
use sfm_java_analysis::java_analysis::JavaSourceWorkspace;
use sfm_java_analysis::java_analysis::current_scenario_fixture;
use sfm_java_analysis::java_analysis::derive_dependency_symbol_index_projection_inputs;
use sfm_java_analysis::java_analysis::project_dependency_symbol_index_identity_with_locked_sources;
use std::path::Path;

pub(super) struct ResolvedIndexContext {
    pub(super) cache_home: CacheHome,
    pub(super) inventory: DependencyInventory,
    pub(super) identity: DependencySymbolIndexIdentity,
    pub(super) store: DependencySymbolIndexStore,
    pub(super) locked_artifact_sources: Vec<LockedArtifactSource>,
    pub(super) minecraft_classfile_stub_source: LockedMinecraftClassfileStubSource,
}

impl ResolvedIndexContext {
    pub(super) fn publish_refreshed(
        &self,
        branch: &BranchSelector,
        manifest: DependencySymbolIndexManifest,
        artifacts: &DependencyIndexBuildArtifacts,
        preflight: &SourcePreflight,
    ) -> eyre::Result<CliOutput> {
        self.store
            .publish_prepared(&manifest, artifacts.records_path())?;
        let probe = self.store.probe(&self.identity)?;
        let output = status_output(
            "refresh",
            branch,
            self,
            &probe,
            manifest.completeness,
            Some(manifest.counts),
            preflight,
        )?;
        Ok(CliOutput::facet_with_status(
            output,
            status_for_probe(probe.status),
        ))
    }
}

pub(super) fn acquire_locked_index_artifact_sources(
    host: &MinecraftToolchainEnvironment,
    resolved: &ResolvedIndexContext,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    acquire_locked_artifact_sources(
        host,
        &resolved.inventory,
        &resolved.locked_artifact_sources,
        cancellation_token,
        &http_fetcher()?,
    )
}

pub(super) fn resolve_selected_index_context(
    host: &MinecraftToolchainEnvironment,
    branch: Option<&BranchSelector>,
    project_root: Option<&Path>,
    invocation_dir: &Path,
    cache_home: CacheHome,
    java_home: Option<&Path>,
    app_home: &AppHome,
) -> eyre::Result<ResolvedIndexContext> {
    if let Some(project_root) = project_root {
        eyre::ensure!(branch.is_none(), "select either branch or catalog project");
        let jdk_cache = cache_home.join("minecraft-toolchain").join("jbrsdk");
        let workspace = JavaSourceWorkspace::resolve_generated_project_with_cache(
            host,
            project_root,
            &jdk_cache,
            &cache_home.0,
            java_home,
        )?;
        let inventory = DependencyInventory::load_project(project_root, cache_home.clone())?;
        return resolve_index_context_with_inventory(
            host,
            inventory,
            &workspace.context,
            cache_home,
        );
    }
    let branch = branch.ok_or_else(|| eyre::eyre!("branch or catalog project required"))?;
    let workspace = JavaSourceWorkspace::resolve(
        host,
        branch.clone(),
        &[],
        JavaClasspathMode::Branch,
        invocation_dir,
        app_home,
    )?;
    resolve_index_context_from_analysis(host, branch, &workspace.context, cache_home, app_home)
}

pub(super) fn resolve_index_context_from_analysis(
    host: &MinecraftToolchainEnvironment,
    branch: &BranchSelector,
    analysis_context: &JavaAnalysisContextOutput,
    cache_home: CacheHome,
    app_home: &AppHome,
) -> eyre::Result<ResolvedIndexContext> {
    let inventory = DependencyInventory::load(
        &branch.clone().into_query(app_home)?,
        cache_home.clone(),
        app_home,
    )?;
    resolve_index_context_with_inventory(host, inventory, analysis_context, cache_home)
}

pub(super) fn resolve_index_context_with_inventory(
    host: &MinecraftToolchainEnvironment,
    mut inventory: DependencyInventory,
    analysis_context: &JavaAnalysisContextOutput,
    cache_home: CacheHome,
) -> eyre::Result<ResolvedIndexContext> {
    let minecraft_classfile_stub_source =
        attach_locked_minecraft_classfile_stub_source(&mut inventory)?;
    let locked_artifact_sources = if let Some(fixture) = current_scenario_fixture() {
        derive_locked_loader_artifact_sources_for_runtime(
            &inventory,
            &fixture.decompiler_runtime_identity,
        )?
    } else {
        derive_locked_loader_artifact_sources(host, &inventory)?
    };
    let inputs = derive_dependency_symbol_index_projection_inputs(&inventory, analysis_context)?;
    let projection = project_dependency_symbol_index_identity_with_locked_sources(
        &inventory,
        inputs,
        &locked_artifact_sources,
    )?;
    let identity = DependencySymbolIndexIdentity::from_projection(projection)?;
    Ok(ResolvedIndexContext {
        cache_home: cache_home.clone(),
        inventory,
        identity,
        store: DependencySymbolIndexStore::new(cache_home),
        locked_artifact_sources,
        minecraft_classfile_stub_source,
    })
}
