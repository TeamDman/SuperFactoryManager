use super::super::build_execution::execution_context::ExecutionContext;
use crate::jar_build::ArtifactId;
use crate::jar_build::RunKind;
use crate::jar_build::engine::ForgeUserdevConfig;
use crate::jar_build::engine::read_zip_json_entry;
use facet::Facet;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, Facet)]
#[facet(rename_all = "camelCase")]
pub(crate) struct ForgeRunConfig {
    #[facet(default)]
    pub(crate) main: String,
    #[facet(default)]
    pub(crate) args: Vec<String>,
    #[facet(default)]
    pub(crate) jvm_args: Vec<String>,
    #[facet(default)]
    pub(crate) env: BTreeMap<String, String>,
    #[facet(default)]
    pub(crate) props: BTreeMap<String, String>,
}

pub(super) fn read_forge_run_config(
    context: &ExecutionContext<'_>,
    kind: RunKind,
) -> eyre::Result<ForgeRunConfig> {
    let config: ForgeUserdevConfig = read_zip_json_entry(
        &context
            .artifact(ArtifactId::from("forge-userdev"))?
            .cache_path,
        "config.json",
    )?;
    kind.userdev_names()
        .iter()
        .find_map(|name| config.runs.get(*name))
        .cloned()
        .ok_or_else(|| {
            eyre::eyre!(
                "Forge userdev config does not define any run config for {} (tried: {})",
                kind.command_name(),
                kind.userdev_names().join(", ")
            )
        })
}

pub(super) fn run_config_requires_assets(config: &ForgeRunConfig) -> bool {
    config
        .args
        .iter()
        .chain(config.jvm_args.iter())
        .chain(config.env.values())
        .chain(config.props.values())
        .any(|value| value.contains("{asset_index}") || value.contains("{assets_root}"))
}
