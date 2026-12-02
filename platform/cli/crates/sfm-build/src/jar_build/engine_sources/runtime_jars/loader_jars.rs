use super::client_extra_jar::is_signature_file;
use super::runtime_manifest::forge_runtime_manifest;
use super::runtime_manifest::neoforge_runtime_manifest;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::engine_sources::atomic_write::atomic_write_file_in_parent;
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
        universal = %forge_universal_jar.display(),
        output = %output.display(),
    )
)]
pub(in crate::jar_build::engine) fn write_run_forge_dev_jar(
    input: &Path,
    forge_universal_jar: &Path,
    output: &Path,
) -> Result<()> {
    let manifest = forge_runtime_manifest(forge_universal_jar)?;
    write_run_loader_dev_jar(input, &manifest, output)?;
    tracing::info!(target: ENGINE_TRACE_TARGET, "Generated Forge userdev runtime jar: {}", output.display());
    Ok(())
}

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
pub(in crate::jar_build::engine) fn write_run_neoforge_dev_jar(
    input: &Path,
    neoforge_universal_jar: &Path,
    output: &Path,
) -> Result<()> {
    let manifest = neoforge_runtime_manifest(neoforge_universal_jar)?;
    write_run_loader_dev_jar(input, &manifest, output)?;
    tracing::info!(
        target: ENGINE_TRACE_TARGET,
        "Generated NeoForge userdev runtime jar: {}",
        output.display()
    );
    Ok(())
}

#[instrument(
    target = ENGINE_TRACE_TARGET,
    level = "debug",
    skip_all,
    fields(input = %input.display(), output = %output.display())
)]
fn write_run_loader_dev_jar(input: &Path, manifest: &[u8], output: &Path) -> Result<()> {
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }

    let bytes = fs::read(input).wrap_err_with(|| format!("Failed to read {}", input.display()))?;
    let mut archive = ZipArchive::new(Cursor::new(bytes.as_slice()))
        .wrap_err_with(|| format!("Failed to open loader runtime jar {}", input.display()))?;
    let mut names = BTreeSet::new();
    {
        let _span = tracing::debug_span!(
            target: ENGINE_TRACE_TARGET,
            "write_run_loader_dev_jar_scan_entries",
            archive_entries = archive.len()
        )
        .entered();
        for index in 0..archive.len() {
            let entry = archive
                .by_index(index)
                .wrap_err_with(|| format!("Failed to read loader runtime jar entry #{index}"))?;
            let name = entry.name().replace('\\', "/");
            if !name.ends_with('/')
                && !name.eq_ignore_ascii_case("META-INF/MANIFEST.MF")
                && !is_signature_file(&name)
            {
                names.insert(name);
            }
        }
    }

    let names = names.into_iter().collect::<Vec<_>>();
    atomic_write_file_in_parent(output, ".loader-dev-", |output_file| {
        let mut writer = ZipWriter::new(output_file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        writer
            .start_file("META-INF/MANIFEST.MF", options)
            .wrap_err_with(|| format!("Failed to write manifest to {}", output.display()))?;
        writer
            .write_all(manifest)
            .wrap_err_with(|| format!("Failed to write manifest to {}", output.display()))?;

        {
            let _span = tracing::debug_span!(
                target: ENGINE_TRACE_TARGET,
                "write_run_loader_dev_jar_write_entries",
                entries = names.len(),
                method = "raw_copy"
            )
            .entered();
            for name in &names {
                let entry = archive
                    .by_name(name)
                    .wrap_err_with(|| format!("Failed to read loader runtime jar entry {name}"))?;
                writer
                    .raw_copy_file_rename(entry, name)
                    .wrap_err_with(|| format!("Failed to write {}", output.display()))?;
            }
        }

        writer
            .finish()
            .wrap_err_with(|| format!("Failed to finish {}", output.display()))?;
        Ok(())
    })?;
    Ok(())
}
