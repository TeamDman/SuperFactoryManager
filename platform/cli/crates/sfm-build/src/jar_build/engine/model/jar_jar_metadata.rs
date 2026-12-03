use super::jar_jar_metadata_entry::JarJarMetadataEntry;
use facet::Facet;

#[derive(Debug, Facet)]
pub(crate) struct JarJarMetadata {
    pub(crate) jars: Vec<JarJarMetadataEntry>,
}
