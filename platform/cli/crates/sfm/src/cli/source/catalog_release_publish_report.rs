use super::catalog_release_provider::CatalogReleaseProvider;
use super::catalog_release_publish_outcome::CatalogReleasePublishOutcome;
use super::catalog_release_publish_target_report::CatalogReleasePublishTargetReport;
use facet::Facet;
use sfm_build::source_projection::catalog_release::CatalogReleaseTagPlan;

/// Structured report emitted by `sfm source release publish` for both dry-run and live runs.
#[derive(Debug, Facet)]
pub struct CatalogReleasePublishReport {
    pub schema: String,
    pub outcome: CatalogReleasePublishOutcome,
    pub mod_version: String,
    pub repo_root: String,
    pub tag: CatalogReleaseTagPlan,
    pub tag_pushed: bool,
    pub providers: Vec<CatalogReleaseProvider>,
    pub github_repository: String,
    pub github_release_title: String,
    pub github_release_published: bool,
    pub modrinth_project: String,
    pub curseforge_project: u64,
    pub changelog: String,
    pub targets: Vec<CatalogReleasePublishTargetReport>,
}
