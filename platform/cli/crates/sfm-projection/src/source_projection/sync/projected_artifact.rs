use crate::source_projection::reference_associations::ReferenceAssociations;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectedArtifact {
    pub related_references: Option<ReferenceAssociations>,
    /// Canonical path relative to the selected primary or overlay source root.
    pub source_path: String,
    pub source_bytes: Vec<u8>,
    pub output_bytes: Vec<u8>,
    pub overlay: Option<String>,
}

impl AsRef<[u8]> for ProjectedArtifact {
    fn as_ref(&self) -> &[u8] {
        &self.output_bytes
    }
}
