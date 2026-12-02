use super::super::build_execution::execution_context::ExecutionContext;
use crate::jar_build::RunKind;
use crate::jar_build::RunOptions;
use eyre::Context as _;
use std::collections::BTreeMap;
use std::fs;

pub(in crate::jar_build::engine::engine_run) fn game_test_namespace_property(
    context: &ExecutionContext<'_>,
) -> eyre::Result<String> {
    let run_config = context
        .plan
        .minecraft_dir
        .join("gradle")
        .join("run-configurations")
        .join(context.plan.minecraft_version.as_str())
        .join("run-configurations.gradle");
    if run_config.is_file() {
        let text = fs::read_to_string(&run_config)
            .wrap_err_with(|| format!("Failed to read {}", run_config.display()))?;
        if text.contains("neoforge.enabledGameTestNamespaces") {
            return Ok("neoforge.enabledGameTestNamespaces".to_string());
        }
    }
    Ok("forge.enabledGameTestNamespaces".to_string())
}

pub(in crate::jar_build::engine) fn apply_game_test_filter_property(
    properties: &mut BTreeMap<String, String>,
    kind: RunKind,
    run_options: &RunOptions,
) {
    if !matches!(
        kind,
        RunKind::ClientPuppet | RunKind::GameTestPreview | RunKind::GameTestServer
    ) {
        return;
    }
    let Some(selection) = run_options
        .game_test_filter
        .as_deref()
        .map(str::trim)
        .filter(|selection| !selection.is_empty())
    else {
        return;
    };
    properties.insert("sfm.gametestSelection".to_string(), selection.to_string());
}
