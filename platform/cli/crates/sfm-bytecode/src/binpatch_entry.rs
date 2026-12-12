use crate::BinPatchOperation;

/// A single decoded binary patch entry (either from legacy `joined.lzma` or v2 `patches.lzma`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinPatchEntry {
    /// Target archive entry path (e.g. `net/minecraft/world/level/Level.class`).
    pub target_path: String,
    /// Operation to apply to `target_path`.
    pub operation: BinPatchOperation,
    /// Bitfield of [`crate::BinPatchBase`] values this patch applies to.
    pub base_bitfield: u8,
    /// Expected Adler-32 checksum of the base file (`Some` for `Modify`, `None` otherwise).
    pub base_checksum: Option<u32>,
    /// Raw created file bytes (for `Create`) or GDIFF patch stream (for `Modify`).
    pub data: Vec<u8>,
}
