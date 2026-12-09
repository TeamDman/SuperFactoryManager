use crate::cli::resolved_catalog_projection::ResolvedCatalogProjection;
use crate::cli::workspace_target_selection::WorkspaceTargetSelection;
use facet::Facet;
use figue as args;
use sfm_build::branch_selector::BranchSelector;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_build::prism::PrismLoaderReport;
use sfm_build::prism::PrismLoaderSelection;
use sfm_build::prism::loader_report_for_projection;
use sfm_build::prism::loader_report_for_target;
use sfm_core::branch_targets::select_required_worktree_targets;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use sfm_core::terminal_output::stdout_line;
use std::path::Path;
use std::path::PathBuf;

/// Arguments for listing Prism loader metadata for selected projections or worktrees.
#[derive(Facet, Debug)]
pub struct LoaderListArgs {
    /// Legacy branch selector used to choose Minecraft versions.
    #[facet(default, args::named)]
    pub branch: Option<BranchSelector>,

    /// Projection key or glob from `projections.json` (for example `sfm-4.35.0/*`).
    #[facet(default, args::named)]
    pub projection: Option<String>,

    /// Repository containing `projections.json`; defaults to the current SFM Git checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,

    /// Which loader version would be selected by Prism sync.
    #[facet(default = PrismLoaderSelection::Pinned, args::named)]
    pub loader: PrismLoaderSelection,
}

impl LoaderListArgs {
    /// # Errors
    ///
    /// Returns an error if projection metadata, build plans, or Prism metadata cannot be read.
    pub fn invoke(
        self,
        host: &MinecraftToolchainEnvironment,
        invocation_dir: &Path,
        app_home: &AppHome,
        cache_home: &CacheHome,
    ) -> eyre::Result<()> {
        let selection =
            WorkspaceTargetSelection::from_cli(self.branch, self.projection, self.repo_root)?;
        match selection {
            WorkspaceTargetSelection::Branch(branch) => {
                let query = branch.into_query(app_home)?;
                let targets = select_required_worktree_targets(&query, app_home)?;
                stdout_line(
                    "branch\tmc\tloader\tpinned\trecommended\tlatest\tselected\tjava\tjava_path",
                )?;
                for target in targets {
                    let report = loader_report_for_target(host, &target, self.loader, cache_home)?;
                    print_loader_report(&report)?;
                }
            }
            WorkspaceTargetSelection::Projection {
                selector,
                repo_root,
            } => {
                let projections = ResolvedCatalogProjection::resolve_glob(
                    &selector,
                    repo_root.as_deref(),
                    invocation_dir,
                    app_home,
                )?;
                stdout_line(
                    "projection\tmc\tloader\tpinned\trecommended\tlatest\tselected\tjava\tjava_path",
                )?;
                for projection in projections {
                    let report = loader_report_for_projection(
                        host,
                        &projection.key,
                        &projection.project_root,
                        &projection.minecraft_version,
                        self.loader,
                        cache_home,
                    )?;
                    print_loader_report(&report)?;
                }
            }
        }
        Ok(())
    }
}

fn print_loader_report(report: &PrismLoaderReport) -> eyre::Result<()> {
    stdout_line(format!(
        "{}\t{}\t{} ({})\t{}\t{}\t{}\t{}\t{}\t{}",
        report.branch,
        report.minecraft_version,
        report.loader_name,
        report.loader_uid,
        report.pinned,
        report.recommended.as_deref().unwrap_or("-"),
        report.latest.as_deref().unwrap_or("-"),
        report.selected,
        report.java_major,
        report.java_path.display()
    ))
}
