use super::projection_identity::ProjectionIdentity;
use super::projection_identity::validate_identity;
use crate::source_projection::provenance::LEGACY_MANIFEST_SCHEMA;
use crate::source_projection::provenance::ProjectionProvenance;
use eyre::Result;

#[derive(Clone, Copy, Debug)]
pub(super) enum SyncIdentity<'a> {
    Legacy(&'a ProjectionIdentity),
}

impl SyncIdentity<'_> {
    pub(super) fn validate(self) -> Result<()> {
        match self {
            Self::Legacy(identity) => validate_identity(identity),
        }
    }

    pub(super) fn matches(self, manifest: &ProjectionProvenance) -> bool {
        match self {
            Self::Legacy(identity) => {
                manifest.schema == LEGACY_MANIFEST_SCHEMA
                    && manifest.catalog.is_none()
                    && manifest.target_id == identity.target_id
                    && manifest.minecraft_version == identity.minecraft_version
                    && manifest.preset_id == identity.preset_id
                    && manifest.preset_definition_identity == identity.preset_definition_identity
            }
        }
    }
}
