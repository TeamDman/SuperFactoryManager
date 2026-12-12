#[cfg(target_os = "linux")]
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
#[cfg(target_os = "linux")]
use crate::jar_build::engine::is_signature_file;
use crate::jar_build::engine::read_u16;
#[cfg(target_os = "linux")]
use crate::jar_build::engine::zip_entry_has_extension;
use eyre::Context as _;
use std::collections::BTreeMap;
#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::fs::File;
#[cfg(target_os = "linux")]
use std::io::Cursor;
#[cfg(target_os = "linux")]
use std::io::Read as _;
#[cfg(target_os = "linux")]
use std::io::Write as _;
#[cfg(target_os = "linux")]
use std::path::Path;
use std::str::from_utf8;
#[cfg(target_os = "linux")]
use tracing::info;
#[cfg(target_os = "linux")]
use zip::CompressionMethod;
#[cfg(target_os = "linux")]
use zip::ZipArchive;
#[cfg(target_os = "linux")]
use zip::ZipWriter;
#[cfg(target_os = "linux")]
use zip::write::SimpleFileOptions;

#[cfg(target_os = "linux")]
pub(in crate::jar_build::engine) fn rewrite_srg_member_constants_in_jar(
    input: &Path,
    output: &Path,
    member_mappings: &BTreeMap<String, String>,
) -> eyre::Result<()> {
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    let input_bytes =
        fs::read(input).wrap_err_with(|| format!("Failed to read {}", input.display()))?;
    let mut archive = ZipArchive::new(Cursor::new(input_bytes))
        .wrap_err_with(|| format!("Failed to open {}", input.display()))?;
    let output_file =
        File::create(output).wrap_err_with(|| format!("Failed to create {}", output.display()))?;
    let mut writer = ZipWriter::new(output_file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut replacements = 0usize;

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .wrap_err_with(|| format!("Failed to read {} entry #{index}", input.display()))?;
        let name = entry.name().replace('\\', "/");
        if name.ends_with('/') || is_signature_file(&name) {
            continue;
        }
        if !zip_entry_has_extension(&name, "class") {
            writer
                .raw_copy_file_rename(entry, name)
                .wrap_err_with(|| format!("Failed to write {}", output.display()))?;
            continue;
        }
        let mut bytes = Vec::new();
        entry
            .read_to_end(&mut bytes)
            .wrap_err_with(|| format!("Failed to read entry {name} from {}", input.display()))?;
        let (patched, patched_count) = rewrite_class_srg_member_constants(&bytes, member_mappings)
            .wrap_err_with(|| format!("Failed to patch class entry {name}"))?;
        bytes = patched;
        replacements += patched_count;
        writer
            .start_file(name, options)
            .wrap_err_with(|| format!("Failed to write {}", output.display()))?;
        writer
            .write_all(&bytes)
            .wrap_err_with(|| format!("Failed to write {}", output.display()))?;
    }

    writer
        .finish()
        .wrap_err_with(|| format!("Failed to finish {}", output.display()))?;
    if replacements > 0 {
        info!(target: ENGINE_TRACE_TARGET,
            "Patched {replacements} SRG member constants in {}",
            output.display()
        );
    }
    Ok(())
}

pub(in crate::jar_build::engine) fn rewrite_class_srg_member_constants(
    bytes: &[u8],
    member_mappings: &BTreeMap<String, String>,
) -> eyre::Result<(Vec<u8>, usize)> {
    if bytes.len() < 10 || bytes.get(..4) != Some(&[0xCA, 0xFE, 0xBA, 0xBE]) {
        return Ok((bytes.to_vec(), 0));
    }

    let constant_pool_count = read_u16(bytes, 8)? as usize;
    let mut output = Vec::with_capacity(bytes.len());
    output.extend_from_slice(&bytes[..10]);
    let mut cursor = 10usize;
    let mut index = 1usize;
    let mut replacements = 0usize;

    while index < constant_pool_count {
        let tag = *bytes
            .get(cursor)
            .ok_or_else(|| eyre::eyre!("Class constant pool is truncated"))?;
        output.push(tag);
        cursor += 1;
        match tag {
            1 => {
                let length = read_u16(bytes, cursor)? as usize;
                let content_start = cursor + 2;
                let content_end = content_start
                    .checked_add(length)
                    .ok_or_else(|| eyre::eyre!("Utf8 constant length overflow"))?;
                if content_end > bytes.len() {
                    eyre::bail!("Utf8 constant extends past end of class file");
                }
                let content = &bytes[content_start..content_end];
                if let Ok(text) = from_utf8(content)
                    && let Some(replacement) = member_mappings.get(text)
                {
                    let replacement_bytes = replacement.as_bytes();
                    let replacement_len = u16::try_from(replacement_bytes.len())
                        .wrap_err("Replacement member name is too long for classfile UTF8")?;
                    output.extend_from_slice(&replacement_len.to_be_bytes());
                    output.extend_from_slice(replacement_bytes);
                    replacements += 1;
                } else {
                    output.extend_from_slice(&bytes[cursor..content_end]);
                }
                cursor = content_end;
            }
            3 | 4 | 9 | 10 | 11 | 12 | 17 | 18 => {
                copy_constant_pool_payload(bytes, &mut output, &mut cursor, 4)?;
            }
            5 | 6 => {
                copy_constant_pool_payload(bytes, &mut output, &mut cursor, 8)?;
                index += 1;
            }
            7 | 8 | 16 | 19 | 20 => {
                copy_constant_pool_payload(bytes, &mut output, &mut cursor, 2)?;
            }
            15 => {
                copy_constant_pool_payload(bytes, &mut output, &mut cursor, 3)?;
            }
            _ => return Err(eyre::eyre!("Unsupported class constant pool tag {tag}")),
        }
        index += 1;
    }

    output.extend_from_slice(
        bytes
            .get(cursor..)
            .ok_or_else(|| eyre::eyre!("Class constant pool extends past end of file"))?,
    );
    Ok((output, replacements))
}

fn copy_constant_pool_payload(
    input: &[u8],
    output: &mut Vec<u8>,
    cursor: &mut usize,
    length: usize,
) -> eyre::Result<()> {
    let end = cursor
        .checked_add(length)
        .ok_or_else(|| eyre::eyre!("Constant pool payload length overflow"))?;
    let payload = input
        .get(*cursor..end)
        .ok_or_else(|| eyre::eyre!("Class constant pool extends past end of file"))?;
    output.extend_from_slice(payload);
    *cursor = end;
    Ok(())
}
