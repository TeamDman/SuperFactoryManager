use crate::cli::projection_selector::resolve_projection_root;
use facet::Facet;
use figue as args;
use sfm_build::branch_selector::BranchSelector;
use sfm_core::paths::AppHome;
use sfm_projection::source_audit::SourceAuditCommand;
use sfm_projection::source_audit::SourceLanguage;
use sfm_projection::source_audit::SourceLineLimit;
use std::io;
use std::path::Path;
use std::path::PathBuf;

/// Options for auditing tracked source files and cross-version change surfaces.
#[derive(Facet, Debug, Clone)]
pub struct AuditArgs {
    /// Catalog projection key to audit (e.g. `sfm-4.35.0/mc-1.21.1`). Choose one target selector.
    #[facet(default, args::named)]
    pub projection: Option<String>,

    /// Repository containing the core templates; defaults to the current SFM Git checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,

    /// Historical branch selector; choose exactly one of --projection, --project-root, or --branch.
    #[facet(default, args::named)]
    pub branch: Option<BranchSelector>,

    /// Exact catalogued generated projection to audit without branch/global-root fallback.
    #[facet(default, args::named)]
    pub project_root: Option<PathBuf>,

    /// Source language to audit. Repeat for multiple languages. Defaults to rust and java.
    #[facet(default, args::named)]
    pub language: Vec<SourceLanguage>,

    /// Short alias for `--language`.
    #[facet(default, args::named)]
    pub lang: Vec<SourceLanguage>,

    /// Opt in to source-size warnings by setting the maximum permitted line count.
    #[facet(args::named)]
    pub max_lines: Option<SourceLineLimit>,

    /// Compare selected version branches with 1.19.2 and warn about CLI or unbounded Java changes.
    #[facet(default = false, args::named)]
    pub version_surfaces: bool,

    /// Audit Java text-rendering calls against the declarative `sfm.audit_rules` policy. Enabled by default; use `--no-font-render-surface` only for focused diagnostic runs.
    #[facet(default = true, args::named)]
    pub font_render_surface: bool,
}

impl AuditArgs {
    pub(crate) fn validate_selection(&self) -> eyre::Result<()> {
        if self.repo_root.is_some() && self.projection.is_none() {
            eyre::bail!("--repo-root requires --projection");
        }
        let selected_count = usize::from(self.branch.is_some())
            + usize::from(self.project_root.is_some())
            + usize::from(self.projection.is_some());
        eyre::ensure!(
            selected_count == 1,
            "provide exactly one of --projection, --project-root, or --branch"
        );
        eyre::ensure!(
            !self.version_surfaces || self.branch.is_some(),
            "--version-surfaces compares historical Git branches; use --branch for that audit"
        );
        Ok(())
    }

    fn resolve_project_root(
        &self,
        invocation_dir: &Path,
        app_home: &AppHome,
    ) -> eyre::Result<PathBuf> {
        if let Some(projection) = self.projection.as_deref() {
            resolve_projection_root(
                projection,
                self.repo_root.as_deref(),
                invocation_dir,
                app_home,
            )
        } else {
            let project_root = self.project_root.as_deref().ok_or_else(|| {
                eyre::eyre!("provide exactly one of --projection, --project-root, or --branch")
            })?;
            Ok(invocation_dir.join(project_root))
        }
    }

    /// # Errors
    ///
    /// Returns an error if source auditing fails.
    pub fn invoke_in(mut self, invocation_dir: &Path, app_home: &AppHome) -> eyre::Result<()> {
        self.validate_selection()?;
        self.language.append(&mut self.lang);
        if let Some(branch) = self.branch {
            let command =
                SourceAuditCommand::new(self.language, self.max_lines, self.font_render_surface);
            return command.invoke_branch(
                &branch.into_query(app_home)?,
                self.version_surfaces,
                app_home,
                &mut io::stdout().lock(),
            );
        }
        let project_root = self.resolve_project_root(invocation_dir, app_home)?;
        let command =
            SourceAuditCommand::new(self.language, self.max_lines, self.font_render_surface);
        command.invoke_catalog_project(&project_root, &mut io::stdout().lock())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn audit_args() -> AuditArgs {
        AuditArgs {
            projection: None,
            repo_root: None,
            branch: None,
            project_root: Some(PathBuf::from("selected-projection")),
            language: Vec::new(),
            lang: Vec::new(),
            max_lines: None,
            version_surfaces: false,
            font_render_surface: true,
        }
    }

    #[test]
    fn catalog_audit_requires_one_explicit_selection_and_keeps_version_audit_historical()
    -> eyre::Result<()> {
        let mut args = audit_args();
        args.validate_selection()?;

        args.branch = Some(BranchSelector("1.19.2".to_owned()));
        assert!(args.validate_selection().is_err());
        let project_root = args.project_root.take();
        args.version_surfaces = true;
        args.validate_selection()?;

        args.branch = None;
        assert!(args.validate_selection().is_err());
        args.project_root = project_root;
        assert!(args.validate_selection().is_err());

        args.version_surfaces = false;
        args.project_root = None;
        args.projection = Some("sfm-4.35.0/mc-1.21.1".to_owned());
        args.repo_root = Some(PathBuf::from("checkout"));
        args.validate_selection()?;

        args.version_surfaces = true;
        assert!(args.validate_selection().is_err());

        args.version_surfaces = false;
        args.projection = None;
        args.branch = Some(BranchSelector("1.19.2".to_owned()));
        assert_eq!(
            args.validate_selection().unwrap_err().to_string(),
            "--repo-root requires --projection"
        );
        Ok(())
    }

    #[test]
    fn catalog_audit_resolves_project_paths_against_supplied_invocation_directory()
    -> eyre::Result<()> {
        let invocation = tempfile::tempdir()?;
        let app_home = AppHome(invocation.path().join("app-home"));
        let expected = invocation.path().join("selected-projection");
        let error = audit_args()
            .invoke_in(invocation.path(), &app_home)
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("cannot inspect directory '{}'", expected.display())
        );
        Ok(())
    }

    #[test]
    fn catalog_audit_resolves_projection_selector_from_repo_root() -> eyre::Result<()> {
        use sfm_projection::core_catalog::write_project_catalog_fixture;
        use std::fs;

        let invocation = tempfile::tempdir()?;
        let checkout = invocation.path().join("checkout");
        let project = write_project_catalog_fixture(&checkout, "sfm-4.35.0/mc-1.21.1", "1.21.1")?;
        let app_home = AppHome(invocation.path().join("app-home"));
        let args = AuditArgs {
            projection: Some("sfm-4.35.0/mc-1.21.1".to_owned()),
            repo_root: Some(PathBuf::from("checkout")),
            branch: None,
            project_root: None,
            language: vec![SourceLanguage::Java],
            lang: Vec::new(),
            max_lines: None,
            version_surfaces: false,
            font_render_surface: false,
        };
        args.validate_selection()?;
        assert_eq!(
            args.resolve_project_root(invocation.path(), &app_home)?,
            fs::canonicalize(&project)?
        );
        Ok(())
    }
}
