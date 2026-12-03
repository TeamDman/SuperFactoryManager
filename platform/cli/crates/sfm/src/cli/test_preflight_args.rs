use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_build::jar_build::engine::junit_inputs::preflight;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::CacheHome;
use sfm_projection::sfm_repo_path::SfmRepoPath;
use std::path::Path;
use std::path::PathBuf;

/// Check every approved 4.35 `JUnit` closure without writing or launching Java.
#[derive(Debug, Facet)]
pub struct TestPreflightArgs {
    /// Repository containing the released projection catalog.
    #[facet(args::named)]
    pub repo_root: PathBuf,
}

impl TestPreflightArgs {
    pub(crate) fn invoke(
        self,
        cancel: &CancellationToken,
        invocation_dir: &Path,
        cache_home: &CacheHome,
    ) -> eyre::Result<CliOutput> {
        let repo = SfmRepoPath::resolve(&self.repo_root, invocation_dir)?;
        let report = preflight(&repo, cancel, cache_home)?;
        let status = u8::from(!report.closure_complete);
        Ok(CliOutput::facet_with_status(report, status))
    }
}
