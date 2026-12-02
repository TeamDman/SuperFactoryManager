use crate::jar_build::engine::engine_run::ExecutionContext;
use eyre::Context;
use eyre::Result;
use std::collections::BTreeSet;
use std::fs;
use std::fs::File;
use std::io::Cursor;
use std::path::Path;
use zip::ZipArchive;
use zip::ZipWriter;

pub(in crate::jar_build::engine) fn read_tsrg_original_classes(
    path: &Path,
) -> Result<BTreeSet<String>> {
    let content =
        fs::read_to_string(path).wrap_err_with(|| format!("Failed to read {}", path.display()))?;
    let mut classes = BTreeSet::new();
    for line in content.lines() {
        if line.trim().is_empty()
            || line.starts_with('\t')
            || line.starts_with(' ')
            || line.starts_with('#')
            || line.starts_with("tsrg")
        {
            continue;
        }
        if let Some(class_name) = line.split_whitespace().next() {
            classes.insert(format!("{}.class", class_name.replace('.', "/")));
        }
    }
    Ok(classes)
}

pub(in crate::jar_build::engine) fn inject_mcp_sources(
    mcp_zip: &Path,
    source_jar: &Path,
    output: &Path,
) -> Result<()> {
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    let source_bytes = fs::read(source_jar)
        .wrap_err_with(|| format!("Failed to read {}", source_jar.display()))?;
    let mut source_archive = ZipArchive::new(Cursor::new(source_bytes))
        .wrap_err_with(|| format!("Failed to open {}", source_jar.display()))?;
    let output_file =
        File::create(output).wrap_err_with(|| format!("Failed to create {}", output.display()))?;
    let mut writer = ZipWriter::new(output_file);
    let mut written = BTreeSet::new();

    for index in 0..source_archive.len() {
        let entry = source_archive
            .by_index(index)
            .wrap_err_with(|| format!("Failed to read source entry #{index}"))?;
        let name = entry.name().replace('\\', "/");
        if name.ends_with('/') {
            continue;
        }
        writer
            .raw_copy_file_rename(entry, &name)
            .wrap_err_with(|| format!("Failed to write {}", output.display()))?;
        written.insert(name);
    }

    let mcp_bytes =
        fs::read(mcp_zip).wrap_err_with(|| format!("Failed to read {}", mcp_zip.display()))?;
    let mut mcp_archive = ZipArchive::new(Cursor::new(mcp_bytes))
        .wrap_err_with(|| format!("Failed to open {}", mcp_zip.display()))?;
    for index in 0..mcp_archive.len() {
        let entry = mcp_archive
            .by_index(index)
            .wrap_err_with(|| format!("Failed to read MCP entry #{index}"))?;
        let name = entry.name().replace('\\', "/");
        let Some(output_name) = name.strip_prefix("config/inject/") else {
            continue;
        };
        if output_name.is_empty() || output_name.ends_with('/') || written.contains(output_name) {
            continue;
        }
        writer
            .raw_copy_file_rename(entry, output_name)
            .wrap_err_with(|| format!("Failed to write {}", output.display()))?;
        written.insert(output_name.to_string());
    }

    writer
        .finish()
        .wrap_err_with(|| format!("Failed to finish {}", output.display()))?;
    Ok(())
}

pub(in crate::jar_build::engine) fn apply_mcp_joined_patches(
    context: &ExecutionContext<'_>,
    mcp_zip: &Path,
    source_jar: &Path,
    output: &Path,
    mcp_root: &Path,
) -> Result<()> {
    let patch_root = mcp_root.join("patch");
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    let rejects = patch_root.join("rejects.zip");
    context.run_java_tool(
        "tool-diffpatch",
        &[],
        &[
            "--patch".to_string(),
            "--mode".to_string(),
            "OFFSET".to_string(),
            "--archive".to_string(),
            "ZIP".to_string(),
            "--archive-rejects".to_string(),
            "ZIP".to_string(),
            "--prefix".to_string(),
            "patches/joined/".to_string(),
            "--output".to_string(),
            output.display().to_string(),
            "--reject".to_string(),
            rejects.display().to_string(),
            source_jar.display().to_string(),
            mcp_zip.display().to_string(),
        ],
        &patch_root,
    )?;
    Ok(())
}
