use super::jar_jar_identifier::JarJarIdentifier;
use super::jar_jar_version::JarJarVersion;
use facet::Facet;

#[derive(Debug, Facet)]
pub(crate) struct JarJarMetadataEntry {
    pub(crate) identifier: JarJarIdentifier,
    pub(crate) version: JarJarVersion,
    pub(crate) path: String,
    #[facet(rename = "isObfuscated")]
    pub(crate) is_obfuscated: bool,
}
