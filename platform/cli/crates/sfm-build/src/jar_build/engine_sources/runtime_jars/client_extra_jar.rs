use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::engine_sources::atomic_write::atomic_write_file_in_parent;
use crate::jar_build::engine::engine_sources::zip_archives::raw_copy_zip_entry_rename;
use crate::jar_build::engine::engine_sources::zip_archives::zip_entry_has_extension;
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
    fields(client_jar = %client_jar.display(), output = %output.display())
)]
pub(in crate::jar_build::engine) fn write_client_extra_jar(
    client_jar: &Path,
    output: &Path,
) -> Result<()> {
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }

    let bytes = fs::read(client_jar)
        .wrap_err_with(|| format!("Failed to read {}", client_jar.display()))?;
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .wrap_err_with(|| format!("Failed to open client jar {}", client_jar.display()))?;
    let mut names = BTreeSet::new();
    {
        let _span = tracing::debug_span!(
            target: ENGINE_TRACE_TARGET,
            "write_client_extra_jar_scan_entries",
            archive_entries = archive.len()
        )
        .entered();
        for index in 0..archive.len() {
            let entry = archive
                .by_index(index)
                .wrap_err_with(|| format!("Failed to read client jar entry #{index}"))?;
            let name = entry.name().replace('\\', "/");
            if is_client_extra_entry(&name) {
                names.insert(name);
            }
        }
    }

    atomic_write_file_in_parent(output, ".client-extra-", |output_file| {
        let mut writer = ZipWriter::new(output_file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        writer
            .start_file("META-INF/MANIFEST.MF", options)
            .wrap_err_with(|| format!("Failed to write manifest to {}", output.display()))?;
        writer
            .write_all(b"Manifest-Version: 1.0\r\nMinecraft-Dists: server client\r\n\r\n")
            .wrap_err_with(|| format!("Failed to write manifest to {}", output.display()))?;

        {
            let _span = tracing::debug_span!(
                target: ENGINE_TRACE_TARGET,
                "write_client_extra_jar_write_entries",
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
    tracing::info!(target: ENGINE_TRACE_TARGET, "Generated client-extra jar: {}", output.display());
    Ok(())
}

fn is_client_extra_entry(name: &str) -> bool {
    !name.ends_with('/')
        && !zip_entry_has_extension(name, "class")
        && !name.eq_ignore_ascii_case("META-INF/MANIFEST.MF")
        && !is_signature_file(name)
}

pub(in crate::jar_build::engine) fn is_signature_file(name: &str) -> bool {
    name.starts_with("META-INF/")
        && (zip_entry_has_extension(name, "SF")
            || zip_entry_has_extension(name, "RSA")
            || zip_entry_has_extension(name, "EC")
            || zip_entry_has_extension(name, "DSA"))
}
