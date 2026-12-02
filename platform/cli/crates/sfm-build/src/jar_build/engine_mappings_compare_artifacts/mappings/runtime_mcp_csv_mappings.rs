use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::atomic_write_file_in_parent;
use eyre::Context as _;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::Path;
use tracing::debug_span;
use tracing::info;
use tracing::instrument;

#[instrument(
    target = ENGINE_TRACE_TARGET,
    level = "debug",
    skip_all,
    fields(input = %srg_to_named.display(), output = %output.display())
)]
pub(in crate::jar_build::engine) fn write_runtime_mcp_csv_mappings(
    srg_to_named: &Path,
    output: &Path,
) -> eyre::Result<()> {
    let mapping_text = fs::read_to_string(srg_to_named)
        .wrap_err_with(|| format!("Failed to read {}", srg_to_named.display()))?;
    let mut fields = String::from("searge,name,desc\n");
    let mut methods = String::from("searge,name,desc\n");

    {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "write_runtime_mcp_csv_mappings_parse",
            bytes = mapping_text.len()
        )
        .entered();
        for line in mapping_text.lines() {
            if line.trim().is_empty() || line.starts_with("tsrg") {
                continue;
            }
            if !line.starts_with('\t') && !line.starts_with(' ') {
                continue;
            }
            if line.starts_with("\t\t") || line.starts_with("  ") {
                continue;
            }

            let parts = line.split_whitespace().collect::<Vec<_>>();
            match parts.as_slice() {
                [srg, named] => {
                    if srg.starts_with("f_") && *srg != *named {
                        writeln!(fields, "{srg},{named},")?;
                    }
                }
                [srg, _descriptor, named] if srg.starts_with("m_") && *srg != *named => {
                    writeln!(methods, "{srg},{named},")?;
                }
                _ => {}
            }
        }
    }

    {
        let _span =
            debug_span!(target: ENGINE_TRACE_TARGET, "write_runtime_mcp_csv_mappings_write")
                .entered();
        if !output.exists()
            && let Some(parent) = output.parent()
        {
            fs::create_dir_all(parent)?;
            let staging = tempfile::Builder::new()
                .prefix(".mcp-mappings-")
                .tempdir_in(parent)
                .wrap_err_with(|| {
                    format!("Failed to create staging directory in {}", parent.display())
                })?;
            let fields_path = staging.path().join("fields.csv");
            let methods_path = staging.path().join("methods.csv");
            fs::write(&fields_path, &fields)
                .wrap_err_with(|| format!("Failed to write {}", fields_path.display()))?;
            fs::write(&methods_path, &methods)
                .wrap_err_with(|| format!("Failed to write {}", methods_path.display()))?;
            let staging_path = staging.keep();
            if let Err(error) = fs::rename(&staging_path, output) {
                let _ = fs::remove_dir_all(&staging_path);
                if !(output.join("fields.csv").is_file() && output.join("methods.csv").is_file()) {
                    return Err(error)
                        .wrap_err_with(|| format!("Failed to publish {}", output.display()));
                }
            }
        } else {
            fs::create_dir_all(output)?;
            atomic_write_file_in_parent(&output.join("fields.csv"), ".fields-", |file| {
                file.write_all(fields.as_bytes())?;
                Ok(())
            })?;
            atomic_write_file_in_parent(&output.join("methods.csv"), ".methods-", |file| {
                file.write_all(methods.as_bytes())?;
                Ok(())
            })?;
        }
    };
    info!(target: ENGINE_TRACE_TARGET,
        "Generated Forge runtime MCP CSV mappings: {}",
        output.display()
    );
    Ok(())
}
