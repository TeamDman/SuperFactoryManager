use crate::cli::workspace_target_selection::WorkspaceTargetSelection;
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
    /// Projection key or glob from projections.json.
    #[facet(default, args::named)]
    pub projection: Option<String>,

    /// Repository containing the core templates; defaults to the current SFM Git checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,

    /// Branch selector to audit.
    #[facet(default, args::named)]
    pub branch: Option<BranchSelector>,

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
        let selection =
            WorkspaceTargetSelection::from_cli(self.branch, self.projection, self.repo_root)?
                .into_build_selection(invocation_dir, app_home)?;
        Ok(ArtifactAuditOptions {
            app_home: app_home.clone(),
            cache_home: cache_home.clone(),
            selection,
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

#[cfg(test)]
mod tests {
    use super::JarArtifactAuditArgs;
    use sfm_build::jar_build::BuildSelection;
    use sfm_build::jar_build::ErrorAction;
    use sfm_core::paths::AppHome;
    use sfm_core::paths::CacheHome;
    use sfm_projection::ProjectionName;
    use sfm_projection::core_catalog::write_project_catalog_fixture;
    use std::path::PathBuf;

    #[test]
    fn resolves_projection_glob_into_artifact_audit_options() -> eyre::Result<()> {
        let dir = tempfile::tempdir()?;
        let checkout = dir.path().join("checkout");
        write_project_catalog_fixture(&checkout, "sfm-4.35.0/mc-1.21.1", "1.21.1")?;
        let app_home = AppHome(dir.path().join("app-home"));
        let cache_home = CacheHome(dir.path().join("cache-home"));
        let options = JarArtifactAuditArgs {
            projection: Some("sfm-4.35.0/*".to_owned()),
            repo_root: Some(PathBuf::from("checkout")),
            branch: None,
            report_json: None,
            require_portable_artifacts: false,
            error_action: ErrorAction::Bail,
            parallel: None,
        }
        .into_options(&app_home, &cache_home, dir.path())?;
        let BuildSelection::Projection { projections, .. } = options.selection else {
            panic!("expected projection build selection");
        };
        assert_eq!(
            projections
                .iter()
                .map(ProjectionName::as_str)
                .collect::<Vec<_>>(),
            ["sfm-4.35.0/mc-1.21.1"]
        );
        Ok(())
    }
}
