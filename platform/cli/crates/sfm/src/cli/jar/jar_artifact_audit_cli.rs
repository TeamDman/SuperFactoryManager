use facet::Facet;
use figue as args;
use sfm_build::branch_selector::BranchSelector;
use sfm_build::jar_build::ArtifactAuditCommand;
use sfm_build::jar_build::ArtifactAuditOptions;
use sfm_build::jar_build::ErrorAction;
use sfm_build::jar_build::Parallelism;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use sfm_core::paths::InvocationDirectory;
use std::path::Path;
use std::path::PathBuf;

/// Options for auditing locked SFM toolchain artifacts.
#[derive(Facet, Debug, Clone)]
pub struct JarArtifactAuditArgs {
    /// Branch selector to audit.
    #[facet(args::named)]
    pub branch: BranchSelector,

    /// Optional path to write a structured artifact audit report.
    #[facet(default, args::named)]
    pub report_json: Option<PathBuf>,

    /// Fail when any locked artifact depends on local-only or unknown provenance.
    #[facet(default = false, args::named)]
    pub require_portable_artifacts: bool,

    /// Failure behavior for multi-target selectors: `bail` or `continue`.
    #[facet(default, args::named)]
    pub error_action: ErrorAction,

    /// Run matching targets in parallel. Bare `--parallel` defaults to 10.
    #[facet(default, args::named)]
    pub parallel: Option<Option<usize>>,
}

impl JarArtifactAuditArgs {
    pub(crate) fn into_options(
        self,
        app_home: &AppHome,
        cache_home: &CacheHome,
        invocation_dir: &Path,
    ) -> eyre::Result<ArtifactAuditOptions> {
        let directory = InvocationDirectory::new(invocation_dir)?;
        Ok(ArtifactAuditOptions {
            app_home: app_home.clone(),
            cache_home: cache_home.clone(),
            branch: self.branch.into_query(app_home)?,
            report_json: self
                .report_json
                .as_deref()
                .map(|path| directory.resolve(path))
                .transpose()?,
            require_portable_artifacts: self.require_portable_artifacts,
            error_action: self.error_action,
            parallelism: Parallelism::from_cli(self.parallel)?,
        })
    }

    /// # Errors
    ///
    /// Returns an error if locked artifact cache/source provenance fails verification.
    pub fn invoke(
        self,
        cancellation_token: CancellationToken,
        invocation_dir: &Path,
        app_home: &AppHome,
        cache_home: &CacheHome,
    ) -> eyre::Result<()> {
        ArtifactAuditCommand::new(
            self.into_options(app_home, cache_home, invocation_dir)?,
            cancellation_token,
        )
        .invoke()
    }
}
