use crate::cli::workspace_target_selection::WorkspaceTargetSelection;
use facet::Facet;
use figue as args;
use sfm_build::branch_selector::BranchSelector;
use sfm_build::jar_build::CompareCommand;
use sfm_build::jar_build::CompareOptions;
use sfm_build::jar_build::ErrorAction;
use sfm_build::jar_build::Parallelism;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::AppHome;
use sfm_core::paths::InvocationDirectory;
use std::path::Path;
use std::path::PathBuf;

/// Options for comparing Gradle and Rust-built jars.
#[derive(Facet, Debug, Clone)]
pub struct JarCompareArgs {
    /// Projection key or glob from projections.json.
    #[facet(default, args::named)]
    pub projection: Option<String>,

    /// Repository containing the core templates; defaults to the current SFM Git checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,

    /// Branch selector to compare.
    #[facet(default, args::named)]
    pub branch: Option<BranchSelector>,

    /// Override the expected Gradle-built jar path.
    #[facet(default, args::named)]
    pub gradle_jar: Option<PathBuf>,

    /// Override the expected Rust-built `-rust.jar` path.
    #[facet(default, args::named)]
    pub rust_jar: Option<PathBuf>,

    /// Optional path to write a structured comparison report.
    #[facet(default, args::named)]
    pub report_json: Option<PathBuf>,

    /// Compare manifest timestamp-style values instead of ignoring them.
    #[facet(default = false, args::named)]
    pub strict_manifest: bool,

    /// Failure behavior for multi-target selectors: `bail` or `continue`.
    #[facet(default, args::named)]
    pub error_action: ErrorAction,

    /// Run matching targets in parallel. Bare `--parallel` defaults to 10.
    #[facet(default, args::named)]
    pub parallel: Option<Option<usize>>,
}

impl JarCompareArgs {
    pub(crate) fn into_options(
        self,
        app_home: &AppHome,
        invocation_dir: &Path,
    ) -> eyre::Result<CompareOptions> {
        let directory = InvocationDirectory::new(invocation_dir)?;
        let selection =
            WorkspaceTargetSelection::from_cli(self.branch, self.projection, self.repo_root)?
                .into_build_selection(invocation_dir, app_home)?;
        Ok(CompareOptions {
            app_home: app_home.clone(),
            selection,
            gradle_jar: self
                .gradle_jar
                .as_deref()
                .map(|path| directory.resolve(path))
                .transpose()?,
            rust_jar: self
                .rust_jar
                .as_deref()
                .map(|path| directory.resolve(path))
                .transpose()?,
            report_json: self
                .report_json
                .as_deref()
                .map(|path| directory.resolve(path))
                .transpose()?,
            strict_manifest: self.strict_manifest,
            error_action: self.error_action,
            parallelism: Parallelism::from_cli(self.parallel)?,
        })
    }

    /// # Errors
    ///
    /// Returns an error if either jar is missing/unreadable or normalized differences are found.
    pub fn invoke(
        self,
        cancellation_token: CancellationToken,
        invocation_dir: &Path,
        app_home: &AppHome,
    ) -> eyre::Result<()> {
        CompareCommand::new(
            self.into_options(app_home, invocation_dir)?,
            cancellation_token,
        )
        .invoke()
    }
}

#[cfg(test)]
mod tests {
    use super::JarCompareArgs;
    use sfm_build::jar_build::BuildSelection;
    use sfm_build::jar_build::ErrorAction;
    use sfm_core::paths::AppHome;
    use sfm_projection::ProjectionName;
    use sfm_projection::core_catalog::write_project_catalog_fixture;
    use std::path::PathBuf;

    #[test]
    fn resolves_projection_glob_into_compare_options() -> eyre::Result<()> {
        let dir = tempfile::tempdir()?;
        let checkout = dir.path().join("checkout");
        write_project_catalog_fixture(&checkout, "sfm-4.35.0/mc-1.21.1", "1.21.1")?;
        let app_home = AppHome(dir.path().join("app-home"));
        let options = JarCompareArgs {
            projection: Some("sfm-4.35.0/*".to_owned()),
            repo_root: Some(PathBuf::from("checkout")),
            branch: None,
            gradle_jar: None,
            rust_jar: None,
            report_json: None,
            strict_manifest: false,
            error_action: ErrorAction::Bail,
            parallel: None,
        }
        .into_options(&app_home, dir.path())?;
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
