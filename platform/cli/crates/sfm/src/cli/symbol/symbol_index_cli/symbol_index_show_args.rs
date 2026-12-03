use super::index_source_preflight::preflight_resolved_index_sources;
use super::resolved_index_context::resolve_selected_index_context;
use super::symbol_index_status_output::status_for_probe;
use super::symbol_index_status_output::status_output;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue::{self as args};
use sfm_build::branch_selector::BranchSelector;
use sfm_build::dependency_sources::SourceProviderFilter;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use sfm_java_analysis::java_analysis::DEPENDENCY_JAVA_SYMBOL_INDEX_STREAM_SCHEMA;
use sfm_java_analysis::java_analysis::DependencySymbolIndexCompleteness;
use std::path::Path;
use std::path::PathBuf;

#[derive(Facet, Clone, Debug)]
pub struct SymbolIndexShowArgs {
    /// Historical branch selector.
    #[facet(default, args::named)]
    pub branch: Option<BranchSelector>,
    /// Exact catalogued generated projection root and its emitted lock.
    #[facet(default, args::named)]
    pub project_root: Option<PathBuf>,
    /// Catalog key for a generated projection. Choose one workspace selector.
    #[facet(default, args::named)]
    pub projection: Option<String>,
    /// SFM checkout containing the projection catalog. Defaults to the current checkout.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
}

impl SymbolIndexShowArgs {
    pub(super) fn invoke_in(
        self,
        host: &MinecraftToolchainEnvironment,
        invocation_dir: &Path,
        cache_home: CacheHome,
        app_home: &AppHome,
    ) -> eyre::Result<CliOutput> {
        let resolved = resolve_selected_index_context(
            host,
            self.branch.as_ref(),
            self.project_root.as_deref(),
            invocation_dir,
            cache_home,
            None,
            app_home,
        )?;
        let branch = self
            .branch
            .clone()
            .unwrap_or_else(|| BranchSelector(resolved.inventory.target.branch.0.clone()));
        let probe = resolved.store.probe(&resolved.identity)?;
        let preflight =
            preflight_resolved_index_sources(&resolved, &SourceProviderFilter::default())?;
        let loaded = probe
            .loadable
            .then(|| {
                resolved.store.validated_payload(
                    &resolved.identity,
                    DEPENDENCY_JAVA_SYMBOL_INDEX_STREAM_SCHEMA,
                )
            })
            .transpose()?;
        let completeness = loaded.as_ref().map_or(
            DependencySymbolIndexCompleteness::Partial,
            |(manifest, _)| manifest.completeness,
        );
        let counts = loaded.map(|(manifest, _)| manifest.counts);
        let output = status_output(
            "show",
            &branch,
            &resolved,
            &probe,
            completeness,
            counts,
            &preflight,
        )?;
        Ok(CliOutput::facet_with_status(
            output,
            status_for_probe(probe.status),
        ))
    }
}
