/// Target Minecraft distribution for a binary patch bundle (`PatchBase` in `NeoForge` `BinaryPatcher`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinPatchBase {
    Client,
    Server,
    Joined,
}

impl BinPatchBase {
    #[must_use]
    pub const fn bit(self) -> u8 {
        match self {
            Self::Client => 0x01,
            Self::Server => 0x02,
            Self::Joined => 0x04,
        }
    }

    #[must_use]
    pub const fn matches_bitfield(self, bitfield: u8) -> bool {
        (bitfield & self.bit()) != 0
    }
}

/// Operation kind for a single entry inside a binary patch bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinPatchOperation {
    Create,
    Modify,
    Remove,
}
