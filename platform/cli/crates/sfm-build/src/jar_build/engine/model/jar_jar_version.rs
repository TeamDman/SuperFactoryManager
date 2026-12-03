use facet::Facet;

#[derive(Debug, Facet)]
pub(crate) struct JarJarVersion {
    pub(crate) range: String,
    #[facet(rename = "artifactVersion")]
    pub(crate) artifact_version: String,
}
