use facet::Facet;
use figue as args;
use sfm_build::jar_build::ArtifactResolutionOptions;
use sfm_build::jar_build::BuildCacheOptions;
use sfm_build::jar_build::BuildExecutionOptions;
use sfm_build::jar_build::BuildSelection;
use sfm_build::jar_build::ErrorAction;
use sfm_build::jar_build::Parallelism;
use sfm_build::jar_build::ProjectBuildOptions;
use sfm_build::jar_build::ProjectBuildRequest;
use sfm_build::jar_build::ProjectTargets;
use sfm_build::jar_build::SourceCatalogQuery;
use sfm_build::jar_build::SourceCatalogRequest;
use sfm_build::jar_build::TargetBatchOptions;
use sfm_core::paths::AppHome;
use sfm_core::paths::InvocationDirectory;
use sfm_projection::ProjectionName;
use sfm_projection::sfm_repo_path::SfmRepoPath;
use std::path::Path;
use std::path::PathBuf;

/// Options shared by clean-slate jar build and run commands.
#[derive(Facet, Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "This type is a thin CLI flag container; each bool maps directly to a named flag."
)]
pub struct JarBuildOptionsArgs {
    /// Projection key or glob from projections.json.
    #[facet(args::named)]
    pub projection: String,

    /// Repository containing the core templates; defaults to the current SFM Git checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,

    /// Guarded native-root override; defaults to the configured SFM cache root.
    #[facet(default, args::named)]
    pub cache_root: Option<PathBuf>,

    /// Ignore reusable SFM-owned cache state and recompute resolved metadata.
    #[facet(default = false, args::named)]
    pub refresh: bool,

    /// Skip initial comprehensive source checks for development projections.
    #[facet(default = false, args::named)]
    pub skip_source_checks: bool,

    /// Print the reason each graph node is considered dirty.
    #[facet(default = false, args::named)]
    pub explain_rebuild: bool,

    /// Optional path to write the resolved build plan JSON.
    #[facet(default, args::named)]
    pub plan_json: Option<PathBuf>,

    /// Explicit Java home; otherwise select the projection's pinned JBRSDK or legacy exact-major JDK.
    #[facet(default, args::named)]
    pub java_home: Option<PathBuf>,

    /// Resolve and prepare as much as possible, then skip the final build or launch action.
    #[facet(default = false, args::named)]
    pub dry_run: bool,

    /// Allow bootstrapping missing artifacts from local .m2 or Gradle module caches.
    #[facet(default = false, args::named)]
    pub allow_local_artifact_cache: bool,

    /// Explicit local artifact sources, such as Maven repository roots, project roots, or build/libs directories.
    #[facet(default, args::named, args::alias = "artifact-source")]
    pub artifact_sources: Vec<PathBuf>,

    /// Fail if any locked artifact depends on local-only or unknown provenance.
    #[facet(default = false, args::named)]
    pub require_portable_artifacts: bool,

    /// Failure behavior for multi-target selectors: `bail` or `continue`.
    #[facet(default, args::named)]
    pub error_action: ErrorAction,

    /// Run matching targets in parallel. Bare `--parallel` defaults to 10.
    #[facet(default, args::named)]
    pub parallel: Option<Option<usize>>,

    /// Wait for another SFM build/run using the same projection cache instead of failing fast.
    #[facet(default = false, args::named)]
    pub wait_for_build_lock: bool,
}

impl JarBuildOptionsArgs {
    pub(crate) fn into_project_request(
        self,
        app_home: &AppHome,
        invocation_dir: &Path,
    ) -> eyre::Result<ProjectBuildRequest> {
        let parallelism = Parallelism::from_cli(self.parallel)?;
        let (repo_root, projections) = self.projection_targets(invocation_dir, app_home)?;
        self.project_request(invocation_dir, repo_root, projections, parallelism)
    }

    pub(crate) fn into_catalog_request(
        self,
        query: SourceCatalogQuery,
        app_home: &AppHome,
        invocation_dir: &Path,
    ) -> eyre::Result<SourceCatalogRequest> {
        // Catalog commands share the CLI flags and their path validation.
        let project = self.into_project_request(app_home, invocation_dir)?;
        Ok(SourceCatalogRequest {
            targets: project.targets,
            query,
        })
    }

    pub(crate) fn projection_targets(
        &self,
        invocation_dir: &Path,
        app_home: &AppHome,
    ) -> eyre::Result<(SfmRepoPath, Vec<ProjectionName>)> {
        let repo_root = SfmRepoPath::discover_for_app_home(
            self.repo_root.as_deref(),
            invocation_dir,
            app_home,
        )?;
        let projections = repo_root
            .read_projections()?
            .matching_glob_projections(&self.projection)?;
        tracing::info!(
            projection_selector = self.projection,
            matched_projections = projections.len(),
            repo_root = %repo_root.display(),
            "Projection selector resolved"
        );
        Ok((repo_root, projections))
    }

    pub(crate) fn into_project_request_for_projections(
        self,
        invocation_dir: &Path,
        repo_root: SfmRepoPath,
        projections: Vec<ProjectionName>,
    ) -> eyre::Result<ProjectBuildRequest> {
        let parallelism = Parallelism::from_cli(self.parallel)?;
        self.project_request(invocation_dir, repo_root, projections, parallelism)
    }

    fn project_request(
        self,
        invocation_dir: &Path,
        repo_root: SfmRepoPath,
        projections: Vec<ProjectionName>,
        parallelism: Parallelism,
    ) -> eyre::Result<ProjectBuildRequest> {
        let directory = InvocationDirectory::new(invocation_dir)?;
        Ok(ProjectBuildRequest {
            targets: ProjectTargets {
                selection: BuildSelection::Projection {
                    repo_root,
                    projections,
                },
                skip_source_checks: self.skip_source_checks,
                plan_json: self
                    .plan_json
                    .as_deref()
                    .map(|path| directory.resolve(path))
                    .transpose()?,
                batch: TargetBatchOptions {
                    error_action: self.error_action,
                    parallelism,
                },
            },
            build: ProjectBuildOptions {
                cache: BuildCacheOptions {
                    root: self.cache_root,
                    refresh: self.refresh,
                },
                artifacts: ArtifactResolutionOptions {
                    allow_local_artifact_cache: self.allow_local_artifact_cache,
                    artifact_sources: self
                        .artifact_sources
                        .iter()
                        .map(|path| directory.resolve(path))
                        .collect::<eyre::Result<Vec<_>>>()?,
                    require_portable_artifacts: self.require_portable_artifacts,
                },
                execution: BuildExecutionOptions {
                    explain_rebuild: self.explain_rebuild,
                    dry_run: self.dry_run,
                    wait_for_build_lock: self.wait_for_build_lock,
                },
                java_home: self.java_home,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sfm_core::repo_root::REPO_ROOT_FILE;
    use sfm_projection::core_catalog::write_project_catalog_fixture;
    use std::fs;

    #[test]
    fn projection_options_resolve_paths_and_expand_glob() -> eyre::Result<()> {
        let app_home = AppHome(PathBuf::from("fixture-app-home"));
        let base_directory = tempfile::tempdir()?;
        let invocation_dir = base_directory.path();
        let repo = invocation_dir.join("checkout");
        let projection = "sfm-dev/mc-1.19.2";
        write_project_catalog_fixture(&repo, projection, "1.19.2")?;
        let options = JarBuildOptionsArgs {
            projection: "sfm-dev/*".to_owned(),
            repo_root: Some("checkout".into()),
            cache_root: None,
            refresh: false,
            skip_source_checks: false,
            explain_rebuild: false,
            plan_json: Some("reports/plan.json".into()),
            java_home: None,
            dry_run: false,
            allow_local_artifact_cache: false,
            artifact_sources: vec!["local-maven".into()],
            require_portable_artifacts: false,
            error_action: ErrorAction::Bail,
            parallel: None,
            wait_for_build_lock: false,
        }
        .into_project_request(&app_home, invocation_dir)?;
        assert_eq!(
            options.targets.plan_json,
            Some(invocation_dir.join("reports/plan.json"))
        );
        assert_eq!(
            options.build.artifacts.artifact_sources,
            [invocation_dir.join("local-maven")]
        );
        let BuildSelection::Projection {
            repo_root,
            projections,
        } = options.targets.selection
        else {
            panic!("expected projection build options");
        };
        assert_eq!(repo_root, SfmRepoPath::try_from(repo.as_path())?);
        assert_eq!(
            projections
                .iter()
                .map(ProjectionName::as_str)
                .collect::<Vec<_>>(),
            [projection]
        );
        Ok(())
    }

    #[test]
    fn projection_options_fall_back_to_configured_repo_root_and_list_projections_on_mismatch()
    -> eyre::Result<()> {
        let root = tempfile::tempdir()?;
        let unrelated_git = root.path().join("kriegsspiel");
        gix::init(&unrelated_git)?;
        let sfm_repo = root.path().join("sfm-checkout");
        let projection = "sfm-4.35.0/mc-1.19.2";
        write_project_catalog_fixture(&sfm_repo, projection, "1.19.2")?;

        let app_home = AppHome(root.path().join("app-home"));
        app_home.ensure_dir()?;
        fs::write(
            app_home.file_path(REPO_ROOT_FILE),
            dunce::canonicalize(&sfm_repo)?.display().to_string(),
        )?;

        let options = JarBuildOptionsArgs {
            projection: "sfm-4.35.0/mc1.19.2".to_owned(),
            repo_root: None,
            cache_root: None,
            refresh: false,
            skip_source_checks: false,
            explain_rebuild: false,
            plan_json: None,
            java_home: None,
            dry_run: false,
            allow_local_artifact_cache: false,
            artifact_sources: Vec::new(),
            require_portable_artifacts: false,
            error_action: ErrorAction::Bail,
            parallel: None,
            wait_for_build_lock: false,
        };
        let error = options
            .projection_targets(&unrelated_git, &app_home)
            .expect_err("typo in projection selector should fail")
            .to_string();
        assert!(error.contains("no projections match"), "{error}");
        assert!(error.contains("Available projections:"), "{error}");
        assert!(error.contains(projection), "{error}");

        let matched = JarBuildOptionsArgs {
            projection: projection.to_owned(),
            ..options
        }
        .projection_targets(&unrelated_git, &app_home)?;
        assert_eq!(matched.0, SfmRepoPath::try_from(sfm_repo.as_path())?);
        assert_eq!(matched.1.len(), 1);
        assert_eq!(matched.1[0].as_str(), projection);
        Ok(())
    }
}
