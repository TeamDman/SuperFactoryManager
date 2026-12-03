use crate::jar_build::engine::engine_run::ExecutionContext;
#[cfg(target_os = "linux")]
use crate::jar_build::engine::linux_forge_cache;
#[cfg(target_os = "linux")]
use crate::jar_build::local_dependency_cache::linux_io::Directory;
#[cfg(not(target_os = "linux"))]
use std::convert;
#[cfg(not(target_os = "linux"))]
use std::marker::PhantomData;
use std::path::Path;

/// A private fresh remap destination anchored to its retained new-generation
/// attempt. It cannot select arbitrary extraction or packaging paths.
#[cfg(target_os = "linux")]
pub(in crate::jar_build::engine) struct OwnedDependencyRemapOutput<'a> {
    pub(in crate::jar_build::engine) directory: &'a Directory,
}

#[cfg(not(target_os = "linux"))]
pub(in crate::jar_build::engine) struct OwnedDependencyRemapOutput<'a> {
    pub(in crate::jar_build::engine) unavailable: convert::Infallible,
    pub(in crate::jar_build::engine) _lifetime: PhantomData<&'a ()>,
}

impl OwnedDependencyRemapOutput<'_> {
    pub(in crate::jar_build::engine) fn require(
        &self,
        context: &ExecutionContext<'_>,
        output: &Path,
        diagnostic: &Path,
        mapping: &Path,
    ) -> eyre::Result<()> {
        #[cfg(target_os = "linux")]
        {
            eyre::ensure!(
                linux_forge_cache::eligible(context.plan),
                "owned remap requires reviewed Linux Forge authority"
            );
            self.directory.recheck()?;
            self.directory.require_owner()?;
            eyre::ensure!(
                output == self.directory.path.join("specialsource.jar")
                    && diagnostic == self.directory.path.join("diagnostics")
                    && mapping == context.forge_mapping_path("srg_to_official.tsrg")?,
                "owned remap output/mapping role differs"
            );
            linux_forge_cache::recheck_remap_inputs(context)?;
            Ok(())
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (context, output, diagnostic, mapping);
            match self.unavailable {}
        }
    }
}
