use facet::Facet;

/// Verified artifact and provider publication outcome for one catalog projection.
#[derive(Debug, Facet)]
pub struct CatalogReleasePublishTargetReport {
    pub projection_key: String,
    pub target_id: String,
    pub minecraft_version: String,
    pub package_loader: String,
    pub source_jar: String,
    pub release_filename: String,
    pub display_name: String,
    pub sha256: String,
    pub bytes: u64,
    pub artifact_receipt_sha256: String,
    pub modrinth_loaders: Vec<String>,
    pub curseforge_version_names: Vec<String>,
    pub curseforge_game_version_ids: Option<Vec<u64>>,
    pub modrinth_version_id: Option<String>,
    pub curseforge_file_id: Option<u64>,
}
