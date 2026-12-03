use facet::Facet;

#[derive(Debug, Facet)]
pub(crate) struct MojangManifestVersion {
    pub(crate) id: String,
    pub(crate) url: String,
}
