use super::catalog_release_provider::CatalogReleaseProvider;
use sfm_build::source_projection::catalog_release::CatalogReleaseVersion;
use std::fmt;
use std::path::PathBuf;

/// Validated domain request for catalog-native release publishing.
pub struct CatalogReleasePublishRequest {
    pub repo_root: PathBuf,
    pub projections: Vec<String>,
    pub expected_mod_version: CatalogReleaseVersion,
    pub jar_name: Option<String>,
    pub providers: Vec<CatalogReleaseProvider>,
    pub github_repo: String,
    pub modrinth_project: String,
    pub modrinth_token: Option<String>,
    pub modrinth_op_secret: Option<String>,
    pub curseforge_project: u64,
    pub curseforge_token: Option<String>,
    pub curseforge_op_secret: Option<String>,
    pub curseforge_game_versions: Option<PathBuf>,
    pub dry_run: bool,
    pub yes: bool,
    pub allow_dirty: bool,
}

impl fmt::Debug for CatalogReleasePublishRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CatalogReleasePublishRequest")
            .field("repo_root", &self.repo_root)
            .field("projections", &self.projections)
            .field("expected_mod_version", &self.expected_mod_version)
            .field("jar_name", &self.jar_name)
            .field("providers", &self.providers)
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

impl CatalogReleasePublishRequest {
    #[must_use]
    pub fn includes_provider(&self, provider: CatalogReleaseProvider) -> bool {
        self.providers.contains(&provider)
    }
}
