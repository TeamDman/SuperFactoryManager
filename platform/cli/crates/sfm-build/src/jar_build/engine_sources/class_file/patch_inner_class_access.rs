use super::class_file_bytes::read_u16;
use super::class_file_bytes::read_u32;
use super::class_file_bytes::write_u16;
use super::parsed_class_constant_pool::parse_class_constant_pool;
use crate::jar_build::engine::engine_sources::zip_archives::zip_entry_has_extension;
use eyre::Context;
use eyre::Result;
use std::fs;
use std::fs::File;
use std::io::Cursor;
use std::io::Read;
use std::io::Write;
use std::path::Path;
use zip::CompressionMethod;
use zip::ZipArchive;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

pub(in crate::jar_build::engine) fn patch_inner_class_access_in_jar(
    input: &Path,
    output: &Path,
    outer_class: &str,
    inner_class: &str,
) -> Result<()> {
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = fs::read(input).wrap_err_with(|| format!("Failed to read {}", input.display()))?;
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .wrap_err_with(|| format!("Failed to open jar {}", input.display()))?;
    let output_file =
        File::create(output).wrap_err_with(|| format!("Failed to create {}", output.display()))?;
    let mut writer = ZipWriter::new(output_file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .wrap_err_with(|| format!("Failed to read {} entry #{index}", input.display()))?;
        let name = entry.name().replace('\\', "/");
        if name.ends_with('/') {
            continue;
        }
        if !zip_entry_has_extension(&name, "class") {
            writer
                .raw_copy_file_rename(entry, name)
                .wrap_err_with(|| format!("Failed to write {}", output.display()))?;
            continue;
        }
        let mut entry_bytes = Vec::new();
        entry
            .read_to_end(&mut entry_bytes)
            .wrap_err_with(|| format!("Failed to read entry {name} from {}", input.display()))?;
        patch_inner_class_access_in_class_file(&mut entry_bytes, outer_class, inner_class)
            .wrap_err_with(|| format!("Failed to patch class access in {name}"))?;
        writer
            .start_file(name, options)
            .wrap_err_with(|| format!("Failed to write {}", output.display()))?;
        writer
            .write_all(&entry_bytes)
            .wrap_err_with(|| format!("Failed to write {}", output.display()))?;
    }

    writer
        .finish()
        .wrap_err_with(|| format!("Failed to finish {}", output.display()))?;
    Ok(())
}

fn patch_inner_class_access_in_class_file(
    bytes: &mut [u8],
    outer_class: &str,
    inner_class: &str,
) -> Result<bool> {
    const ACC_PUBLIC: u16 = 0x0001;
    const ACC_PRIVATE: u16 = 0x0002;
    const ACC_PROTECTED: u16 = 0x0004;

    if bytes.len() < 10 || read_u32(bytes, 0)? != 0xCAFE_BABE {
        return Ok(false);
    }

    let parsed = parse_class_constant_pool(bytes)?;
    let mut changed = false;
    let access_flags_offset = parsed.after_constant_pool;
    let this_class = read_u16(bytes, access_flags_offset + 2)?;
    if parsed.class_name(this_class) == Some(inner_class) {
        let flags = read_u16(bytes, access_flags_offset)?;
        let patched = (flags | ACC_PUBLIC) & !ACC_PRIVATE & !ACC_PROTECTED;
        if patched != flags {
            write_u16(bytes, access_flags_offset, patched)?;
            changed = true;
        }
    }

    let mut cursor = parsed.after_constant_pool + 6;
    let interfaces_count = read_u16(bytes, cursor)? as usize;
    cursor += 2 + interfaces_count * 2;
    cursor = skip_class_members(bytes, cursor)?;
    cursor = skip_class_members(bytes, cursor)?;

    let attributes_count = read_u16(bytes, cursor)? as usize;
    cursor += 2;
    for _ in 0..attributes_count {
        let attribute_name_index = read_u16(bytes, cursor)?;
        let attribute_length = read_u32(bytes, cursor + 2)? as usize;
        let attribute_info = cursor + 6;
        let attribute_end = attribute_info
            .checked_add(attribute_length)
            .ok_or_else(|| eyre::eyre!("Class attribute length overflow"))?;
        if attribute_end > bytes.len() {
            eyre::bail!("Class attribute extends past end of file");
        }

        if parsed.utf8(attribute_name_index) == Some("InnerClasses") {
            let inner_classes_count = read_u16(bytes, attribute_info)? as usize;
            let mut inner_cursor = attribute_info + 2;
            for _ in 0..inner_classes_count {
                let inner_class_index = read_u16(bytes, inner_cursor)?;
                let outer_class_index = read_u16(bytes, inner_cursor + 2)?;
                let access_offset = inner_cursor + 6;
                let inner_name_matches = parsed.class_name(inner_class_index) == Some(inner_class);
                let outer_name_matches = outer_class_index == 0
                    || parsed.class_name(outer_class_index) == Some(outer_class);
                if inner_name_matches && outer_name_matches {
                    let flags = read_u16(bytes, access_offset)?;
                    let patched = (flags | ACC_PUBLIC) & !ACC_PRIVATE & !ACC_PROTECTED;
                    if patched != flags {
                        write_u16(bytes, access_offset, patched)?;
                        changed = true;
                    }
                }
                inner_cursor += 8;
            }
        }
        cursor = attribute_end;
    }

    Ok(changed)
}

pub(in crate::jar_build::engine) fn skip_class_members(
    bytes: &[u8],
    mut cursor: usize,
) -> Result<usize> {
    let member_count = read_u16(bytes, cursor)? as usize;
    cursor += 2;
    for _ in 0..member_count {
        cursor += 6;
        let attributes_count = read_u16(bytes, cursor)? as usize;
        cursor += 2;
        for _ in 0..attributes_count {
            let attribute_length = read_u32(bytes, cursor + 2)? as usize;
            cursor = cursor
                .checked_add(6)
                .and_then(|value| value.checked_add(attribute_length))
                .ok_or_else(|| eyre::eyre!("Member attribute length overflow"))?;
            if cursor > bytes.len() {
                eyre::bail!("Member attribute extends past end of class file");
            }
        }
    }
    Ok(cursor)
}
