use super::execution_context::ExecutionContext;
#[cfg(windows)]
use crate::jar_build::engine::dependency_remap_cache;
#[cfg(windows)]
use crate::jar_build::engine::forge_preparation_cache;

#[cfg(windows)]
pub(in crate::jar_build::engine) type ForgeDevHold =
    Option<forge_preparation_cache::HeldForgeDevJar>;

#[cfg(windows)]
pub(in crate::jar_build::engine) type McpHold =
    Option<forge_preparation_cache::HeldSharedPreparation>;

#[cfg(windows)]
pub(in crate::jar_build::engine) type ForgeInputHold =
    Option<forge_preparation_cache::ForgePreparationInputs>;

#[cfg(windows)]
pub(in crate::jar_build::engine) type DependencyRemapHold =
    forge_preparation_cache::HeldDependencyRemapJar;

#[cfg(windows)]
pub(in crate::jar_build::engine) type SelectedDependencyRemap =
    dependency_remap_cache::SelectedDependencyRemapEntry;

#[cfg(not(windows))]
pub(in crate::jar_build::engine) type ForgeDevHold = ();

#[cfg(not(windows))]
pub(in crate::jar_build::engine) type McpHold = ();

#[cfg(not(windows))]
pub(in crate::jar_build::engine) type ForgeInputHold = ();

#[cfg(not(windows))]
pub(in crate::jar_build::engine) type DependencyRemapHold = ();

#[cfg(not(windows))]
pub(in crate::jar_build::engine) type SelectedDependencyRemap = ();

/// Invocation-local proof. The MCP owner also holds every selected Minecraft
/// library file while this context's path cache is reused by run. Release the
/// producer input owners after launch inputs are captured, before the JVM runs.
#[derive(Default)]
pub(in crate::jar_build::engine) struct ForgeBuildHolds {
    pub(in crate::jar_build::engine) dependency_remaps: Vec<DependencyRemapHold>,
    pub(in crate::jar_build::engine) _dev: ForgeDevHold,
    pub(in crate::jar_build::engine) mcp: McpHold,
    pub(in crate::jar_build::engine) forge_mappings: McpHold,
    pub(in crate::jar_build::engine) mcp_inputs: ForgeInputHold,
    pub(in crate::jar_build::engine) forge_inputs: ForgeInputHold,
}

impl ForgeBuildHolds {
    pub(in crate::jar_build::engine::engine_run) fn recheck_shared_preparation(
        &self,
        context: &ExecutionContext<'_>,
    ) -> eyre::Result<bool> {
        #[cfg(windows)]
        if let (Some(_), Some(_), Some(mcp), Some(forge)) = (
            &self.mcp,
            &self.forge_mappings,
            &self.mcp_inputs,
            &self.forge_inputs,
        ) {
            context.bail_if_cancelled()?;
            mcp.recheck(context)?;
            forge.recheck(context)?;
            return Ok(true);
        }
        #[cfg(not(windows))]
        let _ = context;
        Ok(false)
    }

    pub(in crate::jar_build::engine) fn release_prelaunch_input_owners(
        &mut self,
        context: &ExecutionContext<'_>,
    ) -> eyre::Result<()> {
        self.dependency_remaps.clear();
        #[cfg(target_os = "linux")]
        context.recheck_compiler_image()?;
        #[cfg(windows)]
        self.release_windows_prelaunch_input_owners(context)?;
        #[cfg(not(windows))]
        let _ = context;
        Ok(())
    }

    #[cfg(windows)]
    fn release_windows_prelaunch_input_owners(
        &mut self,
        context: &ExecutionContext<'_>,
    ) -> eyre::Result<()> {
        if let Some(owner) = &self.mcp_inputs {
            owner.recheck(context)?;
        }
        if let Some(owner) = &self.forge_inputs {
            owner.recheck(context)?;
        }
        // After output selection, no later stage may use a path-only
        // library cache without recapturing its authenticated bytes.
        *context
            .minecraft_libraries_cache
            .lock()
            .map_err(|error| eyre::eyre!("Minecraft library cache lock poisoned: {error}"))? = None;
        self.mcp_inputs = None;
        self.forge_inputs = None;
        Ok(())
    }
}
