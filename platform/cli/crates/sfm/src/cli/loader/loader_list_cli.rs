use facet::Facet;
use figue as args;
use sfm_build::branch_selector::BranchSelector;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_build::prism::PrismLoaderSelection;
use sfm_build::prism::loader_report_for_target;
use sfm_core::branch_targets::select_required_worktree_targets;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use sfm_core::terminal_output::stdout_line;

/// Arguments for listing Prism loader metadata for selected worktrees.
#[derive(Facet, Debug)]
pub struct LoaderListArgs {
    /// Branch selector used to choose Minecraft versions.
    #[facet(args::named)]
    pub branch: BranchSelector,

    /// Which loader version would be selected by Prism sync.
    #[facet(default = PrismLoaderSelection::Pinned, args::named)]
    pub loader: PrismLoaderSelection,
}

impl LoaderListArgs {
    /// # Errors
    ///
    /// Returns an error if build plans or Prism metadata cannot be read.
    pub fn invoke(
        self,
        host: &MinecraftToolchainEnvironment,
        app_home: &AppHome,
        cache_home: &CacheHome,
    ) -> eyre::Result<()> {
        let query = self.branch.into_query(app_home)?;
        let targets = select_required_worktree_targets(&query, app_home)?;
        stdout_line("branch\tmc\tloader\tpinned\trecommended\tlatest\tselected\tjava\tjava_path")?;
        for target in targets {
            let report = loader_report_for_target(host, &target, self.loader, cache_home)?;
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
            ))?;
        }
        Ok(())
    }
}
