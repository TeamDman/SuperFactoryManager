use eyre::Result;
use eyre::bail;
use facet::Facet;

pub const JAVA_INTERACTION_MAP_DEFAULT_MAX_REGIONS: u64 = 4_096;

pub const JAVA_INTERACTION_MAP_MAX_REGIONS: u64 = 16_384;

pub const JAVA_INTERACTION_MAP_DEFAULT_MAX_INVENTORY_FILES: u64 = 4_096;

pub const JAVA_INTERACTION_MAP_MAX_INVENTORY_FILES: u64 = 16_384;

pub const JAVA_INTERACTION_MAP_DEFAULT_MAX_ENCODED_BYTES: u64 = 8 * 1024 * 1024;

pub const JAVA_INTERACTION_MAP_MAX_ENCODED_BYTES: u64 = 12 * 1024 * 1024;

#[derive(Facet, Clone, Copy, Debug, Eq, PartialEq)]
pub struct JavaInteractionMapWindowInput {
    pub region_offset: u64,
    pub max_regions: u64,
    pub inventory_offset: u64,
    pub max_inventory_files: u64,
    pub max_encoded_bytes: u64,
}

impl Default for JavaInteractionMapWindowInput {
    fn default() -> Self {
        Self {
            region_offset: 0,
            max_regions: JAVA_INTERACTION_MAP_DEFAULT_MAX_REGIONS,
            inventory_offset: 0,
            max_inventory_files: JAVA_INTERACTION_MAP_DEFAULT_MAX_INVENTORY_FILES,
            max_encoded_bytes: JAVA_INTERACTION_MAP_DEFAULT_MAX_ENCODED_BYTES,
        }
    }
}

impl JavaInteractionMapWindowInput {
    pub(super) fn validate(self) -> Result<()> {
        if self.max_regions == 0 || self.max_regions > JAVA_INTERACTION_MAP_MAX_REGIONS {
            bail!(
                "Java interaction-map max_regions must be in 1..={JAVA_INTERACTION_MAP_MAX_REGIONS}"
            );
        }
        if self.max_inventory_files == 0
            || self.max_inventory_files > JAVA_INTERACTION_MAP_MAX_INVENTORY_FILES
        {
            bail!(
                "Java interaction-map max_inventory_files must be in 1..={JAVA_INTERACTION_MAP_MAX_INVENTORY_FILES}"
            );
        }
        if self.max_encoded_bytes == 0
            || self.max_encoded_bytes > JAVA_INTERACTION_MAP_MAX_ENCODED_BYTES
        {
            bail!(
                "Java interaction-map max_encoded_bytes must be in 1..={JAVA_INTERACTION_MAP_MAX_ENCODED_BYTES}"
            );
        }
        Ok(())
    }
}
