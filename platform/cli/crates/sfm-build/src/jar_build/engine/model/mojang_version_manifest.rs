use super::mojang_manifest_version::MojangManifestVersion;
use facet::Facet;

#[derive(Debug, Facet)]
pub(crate) struct MojangVersionManifest {
    #[facet(default)]
    pub(crate) versions: Vec<MojangManifestVersion>,
}
