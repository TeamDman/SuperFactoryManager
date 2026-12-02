use super::super::graph::collect_files_under_cancellable;
use super::super::graph::reset_cache_directory;
use super::super::graph::zip_name_to_path;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::engine_mappings_compare_artifacts::relative_zip_name;
use crate::jar_build::engine::engine_run::ExecutionContext;
use eyre::Context as _;
use std::fs;
use std::path::Path;
use tracing::debug_span;

pub(in crate::jar_build::engine) fn stage_optional_resource_source_set(
    context: &ExecutionContext<'_>,
    source_set: &str,
    output: &Path,
    excludes: &[&str],
) -> eyre::Result<()> {
    let _source_set_span = debug_span!(target: ENGINE_TRACE_TARGET,
        "stage_optional_resource_source_set",
        source_set,
        output = %output.display()
    )
    .entered();
    context.bail_if_cancelled()?;
    {
        let _span =
            debug_span!(target: ENGINE_TRACE_TARGET, "stage_optional_resources_reset_output")
                .entered();
        reset_cache_directory(&context.plan.cache_dir, output)?;
    };
    context.bail_if_cancelled()?;
    let root = context
        .plan
        .minecraft_dir
        .join("src")
        .join(source_set)
        .join("resources");
    if !root.exists() {
        return Ok(());
    }
    context.assert_allowed_input(&root)?;

    let files = {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "stage_optional_resources_collect_files",
            root = %root.display()
        )
        .entered();
        collect_files_under_cancellable(context, &root)?
    };
    for path in files {
        context.bail_if_cancelled()?;
        context.assert_allowed_input(&path)?;
        let name = relative_zip_name(&root, &path)?;
        if excludes.iter().any(|exclude| *exclude == name) {
            continue;
        }
        let output_path = zip_name_to_path(output, &name);
        if let Some(parent) = output_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = fs::read(&path)?;
        fs::write(&output_path, bytes).wrap_err_with(|| {
            format!(
                "Failed to copy {} to {}",
                path.display(),
                output_path.display()
            )
        })?;
        context.bail_if_cancelled()?;
    }
    Ok(())
}
