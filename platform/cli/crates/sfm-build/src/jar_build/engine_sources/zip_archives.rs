use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use eyre::Context;
use eyre::Result;
use std::collections::BTreeSet;
use std::fs;
use std::fs::File;
use std::io;
use std::io::Cursor;
use std::io::Read;
use std::io::Seek;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use tracing::instrument;
use zip::ZipArchive;
use zip::ZipWriter;

pub(in crate::jar_build::engine) fn zip_entry_has_extension(name: &str, extension: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|actual| actual.eq_ignore_ascii_case(extension))
}

pub(in crate::jar_build::engine) fn extract_zip_entry_to_path(
    zip_path: &Path,
    entry_name: &str,
    output: &Path,
) -> Result<()> {
    let bytes =
        fs::read(zip_path).wrap_err_with(|| format!("Failed to read {}", zip_path.display()))?;
    let cursor = Cursor::new(bytes);
    let mut archive = ZipArchive::new(cursor)
        .wrap_err_with(|| format!("Failed to read zip archive {}", zip_path.display()))?;
    let mut entry = archive
        .by_name(entry_name)
        .wrap_err_with(|| format!("Archive {} missing {entry_name}", zip_path.display()))?;
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file =
        File::create(output).wrap_err_with(|| format!("Failed to create {}", output.display()))?;
    io::copy(&mut entry, &mut file)
        .wrap_err_with(|| format!("Failed to extract {entry_name} to {}", output.display()))?;
    Ok(())
}

pub(super) fn read_zip_entry(zip_path: &Path, entry_name: &str) -> Result<Vec<u8>> {
    let bytes =
        fs::read(zip_path).wrap_err_with(|| format!("Failed to read {}", zip_path.display()))?;
    let cursor = Cursor::new(bytes);
    let mut archive = ZipArchive::new(cursor)
        .wrap_err_with(|| format!("Failed to read zip archive {}", zip_path.display()))?;
    let mut entry = archive
        .by_name(entry_name)
        .wrap_err_with(|| format!("Archive {} missing {entry_name}", zip_path.display()))?;
    let mut output = Vec::new();
    entry
        .read_to_end(&mut output)
        .wrap_err_with(|| format!("Failed to read {entry_name} from {}", zip_path.display()))?;
    Ok(output)
}

pub(in crate::jar_build::engine) fn copy_filtered_jar(
    input: &Path,
    output: &Path,
    allowed_entries: &BTreeSet<String>,
) -> Result<()> {
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = fs::read(input).wrap_err_with(|| format!("Failed to read {}", input.display()))?;
    let cursor = Cursor::new(bytes);
    let mut archive = ZipArchive::new(cursor)
        .wrap_err_with(|| format!("Failed to open jar {}", input.display()))?;
    let file =
        File::create(output).wrap_err_with(|| format!("Failed to create {}", output.display()))?;
    let mut writer = ZipWriter::new(file);

    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .wrap_err_with(|| format!("Failed to read jar entry #{index}"))?;
        let name = entry.name().replace('\\', "/");
        if !allowed_entries.contains(&name) {
            continue;
        }
        writer
            .raw_copy_file_rename(entry, name)
            .wrap_err_with(|| format!("Failed to write {}", output.display()))?;
    }

    writer
        .finish()
        .wrap_err_with(|| format!("Failed to finish {}", output.display()))?;
    Ok(())
}

pub(super) fn raw_copy_zip_entry_rename<R, W>(
    archive: &mut ZipArchive<R>,
    writer: &mut ZipWriter<W>,
    source_name: &str,
    output_name: &str,
    output: &Path,
) -> Result<()>
where
    R: Read + Seek,
    W: Write + Seek,
{
    let entry = archive
        .by_name(source_name)
        .wrap_err_with(|| format!("Failed to read zip entry {source_name}"))?;
    writer
        .raw_copy_file_rename(entry, output_name)
        .wrap_err_with(|| format!("Failed to write {}", output.display()))?;
    Ok(())
}

pub(in crate::jar_build::engine) fn merge_zip_archives(
    inputs: &[PathBuf],
    output: &Path,
) -> Result<()> {
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    let output_file =
        File::create(output).wrap_err_with(|| format!("Failed to create {}", output.display()))?;
    let mut writer = ZipWriter::new(output_file);
    let mut written = BTreeSet::new();

    for input in inputs {
        let bytes =
            fs::read(input).wrap_err_with(|| format!("Failed to read {}", input.display()))?;
        let mut archive = ZipArchive::new(Cursor::new(bytes))
            .wrap_err_with(|| format!("Failed to open {}", input.display()))?;
        for index in 0..archive.len() {
            let entry = archive
                .by_index(index)
                .wrap_err_with(|| format!("Failed to read {} entry #{index}", input.display()))?;
            let name = entry.name().replace('\\', "/");
            if name.ends_with('/')
                || name.eq_ignore_ascii_case("META-INF/MANIFEST.MF")
                || zip_entry_has_extension(&name, "SF")
                || zip_entry_has_extension(&name, "RSA")
                || !written.insert(name.clone())
            {
                continue;
            }
            writer
                .raw_copy_file_rename(entry, name)
                .wrap_err_with(|| format!("Failed to write {}", output.display()))?;
        }
    }

    writer
        .finish()
        .wrap_err_with(|| format!("Failed to finish {}", output.display()))?;
    Ok(())
}

#[instrument(target = ENGINE_TRACE_TARGET, level = "debug", skip_all, fields(path = %path.display()))]
pub(super) fn zip_entry_names(path: &Path) -> Result<BTreeSet<String>> {
    let bytes = fs::read(path).wrap_err_with(|| format!("Failed to read {}", path.display()))?;
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .wrap_err_with(|| format!("Failed to open jar {}", path.display()))?;
    let mut names = BTreeSet::new();
    {
        let _span =
            tracing::debug_span!(target: ENGINE_TRACE_TARGET, "zip_entry_names_scan", archive_entries = archive.len()).entered();
        for index in 0..archive.len() {
            let entry = archive
                .by_index(index)
                .wrap_err_with(|| format!("Failed to read {} entry #{index}", path.display()))?;
            let name = entry.name().replace('\\', "/");
            if !name.ends_with('/') {
                names.insert(name);
            }
        }
    }
    Ok(names)
}
