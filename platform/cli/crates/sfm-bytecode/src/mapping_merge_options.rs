/// Controls which symbol categories [`crate::MappingFile::merge_installer_tools`] renames
/// from the right-hand mapping (mirrors `InstallerTools --task MERGE_MAPPING` flags).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MappingMergeOptions(u8);

impl MappingMergeOptions {
    const CLASSES_BIT: u8 = 0b0001;
    const FIELDS_BIT: u8 = 0b0010;
    const METHODS_BIT: u8 = 0b0100;
    const PARAMS_BIT: u8 = 0b1000;

    /// Renames classes, fields, and methods (`NeoForm` `1.20.2`–`1.21.1` default).
    #[must_use]
    pub const fn classes_fields_methods() -> Self {
        Self(Self::CLASSES_BIT | Self::FIELDS_BIT | Self::METHODS_BIT)
    }

    /// Renames classes only (Forge `1.19.2`–`1.20.1` `MERGE_MAPPING --classes`).
    #[must_use]
    pub const fn classes_only() -> Self {
        Self(Self::CLASSES_BIT)
    }

    /// Renames classes, fields, methods, and parameters.
    #[must_use]
    pub const fn all() -> Self {
        Self(Self::CLASSES_BIT | Self::FIELDS_BIT | Self::METHODS_BIT | Self::PARAMS_BIT)
    }

    #[must_use]
    pub const fn classes(self) -> bool {
        (self.0 & Self::CLASSES_BIT) != 0
    }

    #[must_use]
    pub const fn fields(self) -> bool {
        (self.0 & Self::FIELDS_BIT) != 0
    }

    #[must_use]
    pub const fn methods(self) -> bool {
        (self.0 & Self::METHODS_BIT) != 0
    }

    #[must_use]
    pub const fn params(self) -> bool {
        (self.0 & Self::PARAMS_BIT) != 0
    }
}
