use crate::cancellation::CancellationToken;
use crate::jar_build::DependencyCacheKind;
use crate::paths::InvocationDirectory;
use eyre::Result;
use facet::Facet;
use figue as args;
use std::path::PathBuf;

#[derive(Facet, Debug)]
pub struct CacheInvalidateArgs {
    /// Toolchain cache directory that owns the selected store.
    #[facet(args::named)]
    pub cache_root: PathBuf,
    /// Store containing the recipe (mcp, forge, remap or neoform).
    #[facet(args::named)]
    pub kind: DependencyCacheKind,
    /// Exact 64-character recipe directory name.
    #[facet(args::named)]
    pub key: String,
}

impl CacheInvalidateArgs {
    #[cfg(any(windows, target_os = "linux"))]
    pub(crate) fn invoke(
        self,
        invocation_dir: &InvocationDirectory<'_>,
        cancel: &CancellationToken,
    ) -> Result<()> {
        #[cfg(windows)]
        use crate::jar_build::engine::invalidate_forge_cache;
        use crate::jar_build::invalidate_neoform_cache;
        use crate::terminal_output::stdout_line;
        let root = invocation_dir.resolve(&self.cache_root)?;
        cancel.bail_if_cancelled()?;
        if self.kind == DependencyCacheKind::Neoform {
            let retired = invalidate_neoform_cache(&root, &self.key, cancel)?;
            return stdout_line(if retired {
                format!("Retired NeoForm recipe {}", self.key)
            } else {
                format!("No current entry for NeoForm recipe {}", self.key)
            });
        }
        #[cfg(windows)]
        {
            let archived = invalidate_forge_cache(&root, self.kind, &self.key, cancel)?;
            stdout_line(format!("Retired {} to {}", self.key, archived.display()))
        }
        #[cfg(not(windows))]
        {
            use crate::jar_build::engine::invalidate_linux_forge_cache;
            let retired = invalidate_linux_forge_cache(&root, self.kind, &self.key, cancel)?;
            stdout_line(format!("{:?} {}: retired = {retired}", self.kind, self.key))
        }
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    pub(crate) fn invoke(self, _: &InvocationDirectory<'_>, _: &CancellationToken) -> Result<()> {
        eyre::bail!("Minecraft dependency cache maintenance supports Windows and Linux")
    }
}
