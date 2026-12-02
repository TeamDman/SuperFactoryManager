use super::catalog_release_plan_args::CatalogReleasePlanArgs;
use super::catalog_release_prepare_args::CatalogReleasePrepareArgs;
use super::catalog_release_publish_args::CatalogReleasePublishArgs;
use facet::Facet;

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum CatalogReleaseCommand {
    /// Inspect selected release metadata without changing source/build/provider state; normal CLI logging applies.
    Plan(CatalogReleasePlanArgs),
    /// Compare each candidate's exact ZIP members against its published predecessor.
    JarDistance(super::catalog_release_distance::JarDistanceArgs),
    /// Verify one native JAR and prepare offline provider payloads and copy/tag plans; performs no publication.
    Prepare(CatalogReleasePrepareArgs),
    /// Verify catalog release JARs and publish them to GitHub, Modrinth, and `CurseForge` (supports `--dry-run`).
    Publish(CatalogReleasePublishArgs),
}
