use facet::Facet;

#[derive(Debug, Facet)]
pub(crate) struct JarJarIdentifier {
    pub(crate) group: String,
    pub(crate) artifact: String,
}
