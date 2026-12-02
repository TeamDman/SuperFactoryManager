use super::forge_preparation_producers::execute_forge_userdev_uncached;
use super::forge_preparation_producers::execute_mcp_config_joined_uncached;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::engine_run::BuildTarget;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::engine_run::ForgeDevHold;
use crate::jar_build::engine::engine_run::ForgeInputHold;
use crate::jar_build::engine::engine_run::McpHold;
#[cfg(windows)]
use crate::jar_build::engine::forge_preparation_cache;
#[cfg(target_os = "linux")]
use crate::jar_build::engine::linux_forge_cache;
use tracing::instrument;

#[instrument(target = ENGINE_TRACE_TARGET, level = "info", skip_all, fields(mc = %context.plan.minecraft_version))]
pub(in crate::jar_build::engine) fn execute_mcp_config_joined(
    context: &ExecutionContext<'_>,
) -> eyre::Result<(McpHold, ForgeInputHold)> {
    #[cfg(target_os = "linux")]
    if linux_forge_cache::eligible(context.plan) {
        linux_forge_cache::prepare(context, "mcp", false)?;
        return Ok(((), ()));
    }
    #[cfg(windows)]
    if forge_preparation_cache::eligible(context) {
        let (_, held_mcp, owner) = forge_preparation_cache::execute(
            context,
            "mcp",
            false,
            || execute_mcp_config_joined_uncached(context, true, None),
            |_| execute_mcp_config_joined_uncached(context, false, None),
        )?;
        return Ok((held_mcp, owner));
    }
    execute_mcp_config_joined_uncached(context, true, None)?;
    Ok((McpHold::default(), ForgeInputHold::default()))
}

#[instrument(target = ENGINE_TRACE_TARGET, level = "info", skip_all, fields(mc = %context.plan.minecraft_version))]
pub(in crate::jar_build::engine) fn execute_forge_userdev(
    context: &ExecutionContext<'_>,
    target: BuildTarget,
) -> eyre::Result<(ForgeDevHold, McpHold, ForgeInputHold)> {
    #[cfg(target_os = "linux")]
    if linux_forge_cache::eligible(context.plan) {
        linux_forge_cache::prepare(context, "forge", false)?;
        return Ok(((), (), ()));
    }
    #[cfg(windows)]
    if forge_preparation_cache::eligible(context) {
        return forge_preparation_cache::execute(
            context,
            "forge",
            target == BuildTarget::SourceOutputs,
            || execute_forge_userdev_uncached(context, true, None, None),
            |at| execute_forge_userdev_uncached(context, false, at, None),
        );
    }
    #[cfg(not(windows))]
    let _ = target;
    execute_forge_userdev_uncached(context, true, None, None)?;
    Ok((
        ForgeDevHold::default(),
        McpHold::default(),
        ForgeInputHold::default(),
    ))
}
