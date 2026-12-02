use super::catalog_release_provider::CatalogReleaseProvider;
use super::catalog_release_publish_operation::publish_catalog_release;
use super::catalog_release_publish_request::CatalogReleasePublishRequest;
use crate::cancellation::CancellationToken;
use crate::cli::InvocationHomes;
use crate::cli::curseforge::resolve_project_id;
use crate::cli::output::CliOutput;
use crate::source_projection::catalog_release::CatalogReleaseVersion;
use crate::source_projection::core_catalog::CoreCatalog;
use crate::source_projection::projection_pattern::ProjectionPattern;
use crate::source_projection::sfm_repo_path::SfmRepoPath;
use crate::worktree::parse_version;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use figue as args;
use std::collections::BTreeSet;
use std::fmt;
use std::path::Path;
use std::path::PathBuf;

const DEFAULT_GITHUB_REPO: &str = "TeamDman/SuperFactoryManager";
const DEFAULT_MODRINTH_PROJECT: &str = "aecUorJQ";

/// Verify catalog release JARs and publish them to GitHub, Modrinth, and `CurseForge`.
#[derive(Facet)]
pub struct CatalogReleasePublishArgs {
    /// Catalog repository root; defaults to the containing SFM checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
    /// Projection key or glob selecting release targets (for example `sfm-4.35.0/*`).
    #[facet(args::named)]
    pub projection: String,
    /// Literal major.minor.patch expected in the catalog and rendered metadata.
    #[facet(args::named)]
    pub expected_mod_version: String,
    /// Optional candidate JAR basename in each projection's `build/libs/`; defaults to the canonical release JAR name.
    #[facet(default, args::named)]
    pub jar_name: Option<String>,
    /// Repeat to select specific providers; omitted publishes to github, modrinth, and curseforge.
    #[facet(default, args::named)]
    pub provider: Vec<CatalogReleaseProvider>,
    /// GitHub repository in `owner/name` form.
    #[facet(default, args::named)]
    pub github_repo: Option<String>,
    /// Modrinth project ID or slug (defaults to `aecUorJQ`).
    #[facet(default, args::named)]
    pub modrinth_project: Option<String>,
    /// Modrinth API token; omitted falls back to `MODRINTH_TOKEN` then 1Password.
    #[facet(default, sensitive, args::named)]
    pub modrinth_token: Option<String>,
    /// 1Password secret reference for the Modrinth API token.
    #[facet(default, args::named)]
    pub modrinth_op_secret: Option<String>,
    /// `CurseForge` project ID (defaults to the configured default project or `306935`).
    #[facet(default, args::named)]
    pub curseforge_project: Option<u64>,
    /// `CurseForge` author upload token; omitted falls back to env/1Password.
    #[facet(default, sensitive, args::named)]
    pub curseforge_token: Option<String>,
    /// 1Password secret reference for the `CurseForge` upload token.
    #[facet(default, args::named)]
    pub curseforge_op_secret: Option<String>,
    /// Optional offline JSON array of `CurseForge` game-version rows for offline ID resolution.
    #[facet(default, args::named)]
    pub curseforge_game_versions: Option<PathBuf>,
    /// Verify all artifacts and emit the full publish plan without tagging, uploading, or making network calls.
    #[facet(default, args::named)]
    pub dry_run: bool,
    /// Skip the interactive confirmation prompt during live publishing.
    #[facet(default, args::named)]
    pub yes: bool,
    /// Permit live publishing from a dirty working tree.
    #[facet(default, args::named)]
    pub allow_dirty: bool,
}

impl fmt::Debug for CatalogReleasePublishArgs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CatalogReleasePublishArgs")
            .field("repo_root", &self.repo_root)
            .field("projection", &self.projection)
            .field("expected_mod_version", &self.expected_mod_version)
            .field("jar_name", &self.jar_name)
            .field("provider", &self.provider)
            .field("github_repo", &self.github_repo)
            .field("modrinth_project", &self.modrinth_project)
            .field("curseforge_project", &self.curseforge_project)
            .field("curseforge_game_versions", &self.curseforge_game_versions)
            .field("dry_run", &self.dry_run)
            .field("yes", &self.yes)
            .field("allow_dirty", &self.allow_dirty)
            .finish_non_exhaustive()
    }
}

impl CatalogReleasePublishArgs {
    pub(super) fn invoke(
        self,
        invocation_dir: &Path,
        cancellation: &CancellationToken,
        homes: &InvocationHomes,
    ) -> Result<CliOutput> {
        cancellation.bail_if_cancelled()?;
        let request = self.into_request(invocation_dir, homes)?;
        let report = publish_catalog_release(&request, cancellation, homes)?;
        Ok(CliOutput::facet(report))
    }

    pub(super) fn into_request(
        self,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> Result<CatalogReleasePublishRequest> {
        let expected_mod_version = CatalogReleaseVersion::parse(&self.expected_mod_version)?;
        let repo_root = SfmRepoPath::discover_for_app_home(
            self.repo_root.as_deref(),
            invocation_dir,
            homes.app_home(),
        )?;
        let catalog = CoreCatalog::load_path(repo_root.clone())?;
        let pattern = ProjectionPattern::parse(&self.projection)?;
        let mut matched = pattern.matching_names(catalog.catalog.0.keys().map(String::as_str))?;
        matched.sort_by(|left, right| {
            let left_ver = catalog
                .catalog
                .entry(left)
                .ok()
                .and_then(|entry| entry.target_id().ok())
                .and_then(parse_version)
                .unwrap_or((0, 0, 0));
            let right_ver = catalog
                .catalog
                .entry(right)
                .ok()
                .and_then(|entry| entry.target_id().ok())
                .and_then(parse_version)
                .unwrap_or((0, 0, 0));
            (left_ver, *left).cmp(&(right_ver, *right))
        });
        let projections: Vec<String> = matched.into_iter().map(str::to_owned).collect();
        ensure!(
            !projections.is_empty(),
            "no projections matched selector '{}'",
            self.projection
        );

        let providers = if self.provider.is_empty() {
            CatalogReleaseProvider::all().to_vec()
        } else {
            let mut deduped = Vec::new();
            let mut seen = BTreeSet::new();
            for provider in self.provider {
                if seen.insert(provider) {
                    deduped.push(provider);
                }
            }
            deduped
        };

        let github_repo = self
            .github_repo
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| DEFAULT_GITHUB_REPO.to_owned());
        ensure!(
            github_repo.contains('/'),
            "invalid --github-repo '{github_repo}'; expected owner/name"
        );

        let modrinth_project = self
            .modrinth_project
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| DEFAULT_MODRINTH_PROJECT.to_owned());

        let curseforge_project = resolve_project_id(self.curseforge_project, homes.app_home())?.0;

        let curseforge_game_versions = self.curseforge_game_versions.map(|path| {
            if path.is_absolute() {
                path
            } else {
                invocation_dir.join(path)
            }
        });

        Ok(CatalogReleasePublishRequest {
            repo_root: repo_root.as_path().to_path_buf(),
            projections,
            expected_mod_version,
            jar_name: self.jar_name,
            providers,
            github_repo,
            modrinth_project,
            modrinth_token: self.modrinth_token,
            modrinth_op_secret: self.modrinth_op_secret,
            curseforge_project,
            curseforge_token: self.curseforge_token,
            curseforge_op_secret: self.curseforge_op_secret,
            curseforge_game_versions,
            dry_run: self.dry_run,
            yes: self.yes,
            allow_dirty: self.allow_dirty,
        })
    }
}
