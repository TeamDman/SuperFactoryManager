use crate::source_projection::projection_definitions::ProjectionDefinitions;
use crate::source_projection::projection_environment::ProjectionEnvironment;
use crate::source_projection::provenance::CatalogProjectionOwner;
use eyre::Result;

/// Explicit catalog ownership. Nested paths are not flattened into presets.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CatalogProjectionIdentity {
    pub target_id: String,
    pub minecraft_version: String,
    pub projection_key: String,
    pub environment: ProjectionEnvironment,
    pub context_identity: String,
}

impl CatalogProjectionIdentity {
    /// Derive ownership only from a validated catalog's authoritative values.
    ///
    /// # Errors
    /// Rejects absent/unsafe keys, unsupported versions and invalid features.
    pub fn from_catalog(catalog: &ProjectionDefinitions, key: &str) -> Result<Self> {
        let entry = catalog.entry(key)?;
        let identity = Self {
            target_id: entry.target_id()?.to_owned(),
            minecraft_version: entry.minecraft_version.clone(),
            projection_key: key.to_owned(),
            environment: entry.environment,
            context_identity: catalog.context_identity(key)?,
        };
        identity
            .owner()
            .validate(&identity.target_id, &identity.minecraft_version)?;
        Ok(identity)
    }

    pub(super) fn owner(&self) -> CatalogProjectionOwner {
        CatalogProjectionOwner {
            projection_key: self.projection_key.clone(),
            environment: self.environment,
            context_identity: self.context_identity.clone(),
        }
    }

    ///
    /// # Errors
    /// Fails if the selected name and project path are inconsistent.
    pub fn validate(&self) -> Result<()> {
        self.owner()
            .validate(&self.target_id, &self.minecraft_version)
    }
}
