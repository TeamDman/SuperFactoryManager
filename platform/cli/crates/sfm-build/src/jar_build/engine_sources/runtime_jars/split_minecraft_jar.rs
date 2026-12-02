use super::client_extra_jar::is_signature_file;
use super::runtime_manifest::minecraft_runtime_manifest;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::engine_sources::atomic_write::atomic_write_file_in_parent;
use crate::jar_build::engine::engine_sources::zip_archives::raw_copy_zip_entry_rename;
use crate::jar_build::engine::engine_sources::zip_archives::zip_entry_has_extension;
use crate::jar_build::engine::engine_sources::zip_archives::zip_entry_names;
use eyre::Context;
use eyre::Result;
use std::collections::BTreeSet;
use std::fs;
use std::io::Cursor;
use std::io::Write;
use std::path::Path;
use tracing::instrument;
use zip::CompressionMethod;
use zip::ZipArchive;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

#[instrument(
    target = ENGINE_TRACE_TARGET,
    level = "debug",
    skip_all,
    fields(
        input = %input.display(),
        universal = %neoforge_universal_jar.display(),
        output = %output.display(),
    )
)]
pub(in crate::jar_build::engine) fn write_run_neoforge_minecraft_dev_jar(
    input: &Path,
    neoforge_universal_jar: &Path,
    output: &Path,
) -> Result<()> {
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }

    let manifest = minecraft_runtime_manifest(input)?;
    let neoforge_entries = zip_entry_names(neoforge_universal_jar)?;
    let bytes = fs::read(input).wrap_err_with(|| format!("Failed to read {}", input.display()))?;
    let mut archive = ZipArchive::new(Cursor::new(bytes)).wrap_err_with(|| {
        format!(
            "Failed to open NeoForge Minecraft runtime jar {}",
            input.display()
        )
    })?;
    let mut names = BTreeSet::new();
    {
        let _span = tracing::debug_span!(
            target: ENGINE_TRACE_TARGET,
            "write_run_neoforge_minecraft_dev_jar_scan_entries",
            archive_entries = archive.len()
        )
        .entered();
        for index in 0..archive.len() {
            let entry = archive.by_index(index).wrap_err_with(|| {
                format!("Failed to read NeoForge Minecraft runtime jar entry #{index}")
            })?;
            let name = entry.name().replace('\\', "/");
            if should_keep_split_minecraft_runtime_entry(&name, &neoforge_entries) {
                names.insert(name);
            }
        }
    }

    atomic_write_file_in_parent(output, ".minecraft-dev-", |output_file| {
        let mut writer = ZipWriter::new(output_file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        writer
            .start_file("META-INF/MANIFEST.MF", options)
            .wrap_err_with(|| format!("Failed to write manifest to {}", output.display()))?;
        writer
            .write_all(&manifest)
            .wrap_err_with(|| format!("Failed to write manifest to {}", output.display()))?;

        {
            let _span = tracing::debug_span!(
                target: ENGINE_TRACE_TARGET,
                "write_run_neoforge_minecraft_dev_jar_write_entries",
                entries = names.len(),
                method = "raw_copy"
            )
            .entered();
            for name in &names {
                raw_copy_zip_entry_rename(&mut archive, &mut writer, name, name, output)?;
            }
        }

        writer
            .finish()
            .wrap_err_with(|| format!("Failed to finish {}", output.display()))?;
        Ok(())
    })?;
    tracing::info!(
        target: ENGINE_TRACE_TARGET,
        "Generated NeoForge Minecraft runtime jar: {}",
        output.display()
    );
    Ok(())
}

pub(in crate::jar_build::engine) fn should_keep_split_minecraft_runtime_entry(
    name: &str,
    neoforge_entries: &BTreeSet<String>,
) -> bool {
    if name.ends_with('/')
        || name.eq_ignore_ascii_case("META-INF/MANIFEST.MF")
        || is_signature_file(name)
        || is_neoforge_specific_runtime_entry(name)
    {
        return false;
    }

    if is_neoforge_mod_marker(name) {
        return true;
    }

    if neoforge_entries.contains(name) && zip_entry_has_extension(name, "class") {
        return false;
    }

    true
}

fn is_neoforge_specific_runtime_entry(name: &str) -> bool {
    name.starts_with("net/neoforged/neoforge/")
        || name.starts_with("META-INF/services/")
        || name.eq_ignore_ascii_case("META-INF/neoforged.mods.toml")
        || name.eq_ignore_ascii_case("META-INF/mods.toml")
        || name.starts_with("data/neoforge/")
        || name.starts_with("assets/neoforge/")
}

fn is_neoforge_mod_marker(name: &str) -> bool {
    name.eq_ignore_ascii_case("META-INF/neoforge.mods.toml")
}
