use crate::BinPatchBase;
use crate::BinPatchEntry;
use crate::BinPatchOperation;
use crate::ByteCursor;
use crate::JarArchive;
use crate::JarEntry;
use crate::LzmaDecoder;
use crate::adler32;
use crate::apply_gdiff;
use eyre::Context as _;
use eyre::Result;
use eyre::ensure;
use rayon::prelude::IntoParallelIterator as _;
use rayon::prelude::ParallelIterator as _;
use std::collections::BTreeMap;
use std::str::from_utf8;

const V2_SIGNATURE: &[u8; 16] = b"NFPATCHBUNDLE001";
const ENTRY_TYPE_MASK: u8 = 0x18;
const ENTRY_TYPE_CREATE: u8 = 0x00;
const ENTRY_TYPE_MODIFY: u8 = 0x08;
const ENTRY_TYPE_REMOVE: u8 = 0x10;
const DISTRIBUTION_MASK: u8 = 0x07;

/// Parsed Forge/NeoForge binary patch bundle supporting both:
/// - Legacy `joined.lzma` (LZMA-compressed ZIP of `*.binpatch` files, `1.19.2`–`1.21.1`)
/// - Modern `patches.lzma` (`NFPATCHBUNDLE001` combined patch bundle, `26.1.2+`)
#[derive(Debug, Clone)]
pub struct BinPatchBundle {
    pub supported_bases: u8,
    pub entries: Vec<BinPatchEntry>,
}

impl BinPatchBundle {
    /// Decompresses an `.lzma` patch bundle and parses all contained patch records.
    ///
    /// # Errors
    /// Returns an error if LZMA decompression fails or the bundle format is malformed.
    pub fn parse_lzma(lzma_bytes: &[u8]) -> Result<Self> {
        let raw = LzmaDecoder::decompress(lzma_bytes)
            .wrap_err("Failed to decompress LZMA patch bundle")?;
        Self::parse_decompressed(&raw)
    }

    /// Parses an already-decompressed binary patch bundle payload.
    ///
    /// # Errors
    /// Returns an error if the payload is neither a v2 `NFPATCHBUNDLE001` stream nor a valid
    /// legacy ZIP archive of `*.binpatch` records.
    pub fn parse_decompressed(raw: &[u8]) -> Result<Self> {
        if raw.starts_with(V2_SIGNATURE) {
            parse_v2_bundle(raw)
        } else {
            parse_legacy_zip_bundle(raw)
        }
    }

    /// Applies all matching patches in parallel to `archive`, validating Adler-32 base checksums
    /// and mutating `archive.entries` in place.
    ///
    /// Returns the number of entries created, modified, or removed.
    ///
    /// # Errors
    /// Returns an error if the bundle does not support `base`, a target entry is missing or
    /// already present unexpectedly, an Adler-32 checksum mismatches, or GDIFF fails.
    pub fn apply_to_archive(&self, archive: &mut JarArchive, base: BinPatchBase) -> Result<usize> {
        ensure!(
            base.matches_bitfield(self.supported_bases),
            "Patch bundle bitfield 0x{:02x} does not support {base:?}",
            self.supported_bases
        );

        let mut grouped: BTreeMap<&str, Vec<&BinPatchEntry>> = BTreeMap::new();
        for entry in &self.entries {
            if base.matches_bitfield(entry.base_bitfield) {
                grouped
                    .entry(entry.target_path.as_str())
                    .or_default()
                    .push(entry);
            }
        }
        if grouped.is_empty() {
            return Ok(0);
        }

        let mut base_entries: BTreeMap<String, Vec<u8>> = archive
            .entries
            .drain(..)
            .map(|entry| (entry.name, entry.bytes))
            .collect();

        let work_items: Vec<_> = grouped
            .into_iter()
            .map(|(path, patches)| {
                let existing = base_entries.remove(path);
                (path.to_owned(), existing, patches)
            })
            .collect();

        let applied_count = work_items.len();
        let results: Vec<Result<(String, Option<Vec<u8>>)>> = work_items
            .into_par_iter()
            .map(|(path, existing, patches)| {
                let updated = apply_patch_chain(&path, existing, &patches)?;
                Ok((path, updated))
            })
            .collect();

        for result in results {
            let (path, maybe_bytes) = result?;
            if let Some(bytes) = maybe_bytes {
                base_entries.insert(path, bytes);
            }
        }

        archive.entries = base_entries
            .into_iter()
            .map(|(name, bytes)| JarEntry { name, bytes })
            .collect();
        Ok(applied_count)
    }
}

fn apply_patch_chain(
    path: &str,
    mut current: Option<Vec<u8>>,
    patches: &[&BinPatchEntry],
) -> Result<Option<Vec<u8>>> {
    for patch in patches {
        match patch.operation {
            BinPatchOperation::Create => {
                ensure!(
                    current.is_none(),
                    "Patch expected {path} not to exist, but entry is present"
                );
                // Legacy patches store GDIFF against empty base; v2 Create stores raw bytes.
                if patch.data.starts_with(&[0xD1, 0xFF, 0xD1, 0xFF, 0x04])
                    && patch.base_checksum == Some(0)
                {
                    current = Some(apply_gdiff(&[], &patch.data).wrap_err_with(|| {
                        format!("Failed to apply legacy CREATE gdiff for {path}")
                    })?);
                } else {
                    current = Some(patch.data.clone());
                }
            }
            BinPatchOperation::Remove => {
                ensure!(
                    current.is_some(),
                    "Patch expected {path} to exist before removal"
                );
                if let Some(expected) = patch.base_checksum {
                    let actual = adler32(current.as_deref().unwrap_or(&[]));
                    ensure!(
                        actual == expected,
                        "Remove patch checksum mismatch for {path}: expected 0x{expected:08x}, actual 0x{actual:08x}"
                    );
                }
                current = None;
            }
            BinPatchOperation::Modify => {
                let base_bytes = current.as_deref().ok_or_else(|| {
                    eyre::eyre!("Patch targets {path}, but entry does not exist in base archive")
                })?;
                if let Some(expected) = patch.base_checksum {
                    let actual = adler32(base_bytes);
                    ensure!(
                        actual == expected,
                        "Patch checksum mismatch for {path}: expected 0x{expected:08x}, actual 0x{actual:08x}"
                    );
                }
                let updated = apply_gdiff(base_bytes, &patch.data)
                    .wrap_err_with(|| format!("Failed to apply GDIFF patch for {path}"))?;
                current = Some(updated);
            }
        }
    }
    Ok(current)
}

fn parse_v2_bundle(raw: &[u8]) -> Result<BinPatchBundle> {
    let mut cursor = ByteCursor::new(raw);
    let sig = cursor.read_bytes(V2_SIGNATURE.len())?;
    ensure!(sig == V2_SIGNATURE, "Invalid v2 patch bundle signature");
    let raw_count = cursor.read_i32()?;
    let entry_count = usize::try_from(raw_count)
        .wrap_err_with(|| format!("Invalid v2 patch bundle entry count {raw_count}"))?;
    let supported_bases = cursor.read_u8()?;

    let mut entries = Vec::with_capacity(entry_count);
    for _ in 0..entry_count {
        let flags = cursor.read_u8()?;
        let op = match flags & ENTRY_TYPE_MASK {
            ENTRY_TYPE_CREATE => BinPatchOperation::Create,
            ENTRY_TYPE_MODIFY => BinPatchOperation::Modify,
            ENTRY_TYPE_REMOVE => BinPatchOperation::Remove,
            other => {
                return Err(eyre::eyre!(
                    "Unknown v2 patch entry type bits 0x{other:02x}"
                ));
            }
        };
        let base_bitfield = flags & DISTRIBUTION_MASK;
        let path_len = usize::from(cursor.read_u16()?);
        let path_bytes = cursor.read_bytes(path_len)?;
        let target_path = from_utf8(path_bytes)
            .wrap_err("Invalid UTF-8/ASCII target path in v2 patch bundle")?
            .to_owned();
        let base_checksum = if op == BinPatchOperation::Modify {
            Some(cursor.read_u32()?)
        } else {
            None
        };
        let raw_data_len = cursor.read_i32()?;
        let data_len = usize::try_from(raw_data_len)
            .wrap_err_with(|| format!("Invalid v2 patch data length {raw_data_len}"))?;
        let data = cursor.read_bytes(data_len)?.to_vec();
        entries.push(BinPatchEntry {
            target_path,
            operation: op,
            base_bitfield,
            base_checksum,
            data,
        });
    }
    Ok(BinPatchBundle {
        supported_bases,
        entries,
    })
}

fn parse_legacy_zip_bundle(raw: &[u8]) -> Result<BinPatchBundle> {
    let archive = JarArchive::read_from_bytes(raw)
        .wrap_err("Failed to parse legacy joined.lzma inner ZIP archive")?;
    let all_bases =
        BinPatchBase::Client.bit() | BinPatchBase::Server.bit() | BinPatchBase::Joined.bit();
    let mut entries = Vec::new();
    for zip_entry in archive.entries {
        if !zip_entry.name.ends_with(".binpatch") {
            continue;
        }
        let parsed = parse_legacy_binpatch(&zip_entry.bytes)
            .wrap_err_with(|| format!("Failed to parse legacy binpatch {}", zip_entry.name))?;
        entries.push(parsed);
    }
    Ok(BinPatchBundle {
        supported_bases: all_bases,
        entries,
    })
}

fn parse_legacy_binpatch(bytes: &[u8]) -> Result<BinPatchEntry> {
    let mut cursor = ByteCursor::new(bytes);
    let version = cursor.read_u8()?;
    ensure!(
        version == 1,
        "Unsupported legacy binpatch version {version}"
    );
    let obf_len = usize::from(cursor.read_u16()?);
    let obf = from_utf8(cursor.read_bytes(obf_len)?)
        .wrap_err("Invalid legacy binpatch obf name")?
        .to_owned();
    let srg_len = usize::from(cursor.read_u16()?);
    let _srg = cursor.read_bytes(srg_len)?;
    let exists = cursor.read_u8()? != 0;
    let checksum = if exists { cursor.read_u32()? } else { 0 };
    let data_len =
        usize::try_from(cursor.read_i32()?).wrap_err("Negative legacy binpatch data length")?;
    let data = cursor.read_bytes(data_len)?.to_vec();

    let operation = if !exists {
        BinPatchOperation::Create
    } else if data.is_empty() {
        BinPatchOperation::Remove
    } else {
        BinPatchOperation::Modify
    };
    let all_bases =
        BinPatchBase::Client.bit() | BinPatchBase::Server.bit() | BinPatchBase::Joined.bit();
    Ok(BinPatchEntry {
        target_path: format!("{obf}.class"),
        operation,
        base_bitfield: all_bases,
        base_checksum: Some(checksum),
        data,
    })
}
