use super::super::graph::cache_state_matches_outputs;
use super::super::graph::write_cache_state;
use super::project_entry_filter::CLIENT_SMOKE_RUN_HARNESS_CLASS;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::named_package_cache_reuse_allowed;
use std::path::Path;

pub(in crate::jar_build::engine) fn package_cache_matches(
    context: &ExecutionContext<'_>,
    state: &Path,
    fingerprint: &str,
) -> eyre::Result<bool> {
    if context.plan.output_name.is_some() {
        context.bail_if_cancelled()?;
        return Ok(false);
    }
    Ok(
        named_package_cache_reuse_allowed(context.plan.is_catalog_release())
            && cache_state_matches_outputs(
                context,
                state,
                fingerprint,
                &[],
                &[&context.plan.rust_output_jar],
            )?,
    )
}

pub(in crate::jar_build::engine) fn write_package_cache_state(
    context: &ExecutionContext<'_>,
    state: &Path,
    fingerprint: &str,
) -> eyre::Result<()> {
    // The legacy marker does not bind a final-output path. An alternate output
    // must never make an older default final qualify by existence alone.
    if context.plan.output_name.is_none() {
        write_cache_state(state, fingerprint)?;
    }
    Ok(())
}

pub(super) fn package_fingerprint_extras(context: &ExecutionContext<'_>) -> Vec<String> {
    let mut extras = vec![
        "package-and-reobfuscate-v1".to_string(),
        format!("{:?}", context.plan.loader_toolchain.kind),
        format!("exclude:{CLIENT_SMOKE_RUN_HARNESS_CLASS}"),
        context
            .plan
            .worktree_path
            .as_deref()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .unwrap_or("sfm")
            .to_string(),
    ];
    extras.extend(
        context
            .plan
            .properties
            .iter()
            .map(|(key, value)| format!("property:{key}={value}")),
    );
    extras.extend(context.plan.artifacts.iter().map(|artifact| {
        format!(
            "artifact:{}:{:?}:{:?}:{:?}",
            artifact.id, artifact.coordinate, artifact.url, artifact.content_hash
        )
    }));
    extras.extend(context.plan.dependencies.iter().map(|dependency| {
        format!(
            "dependency:{}:{}:{}:{:?}",
            dependency.configuration,
            dependency.notation,
            dependency.resolved_notation,
            dependency.bundle
        )
    }));
    extras
}
