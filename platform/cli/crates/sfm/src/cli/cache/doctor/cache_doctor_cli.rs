use eyre::Result;
use facet::Facet;
use figue as args;
use sfm_build::jar_build::DependencyCacheKind;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::InvocationDirectory;
use std::path::PathBuf;
use std::slice::from_ref;

#[derive(Facet, Debug)]
pub struct CacheDoctorArgs {
    /// Toolchain cache directory containing the dependency stores to verify.
    #[facet(args::named)]
    pub cache_root: PathBuf,
    /// Audit one store (mcp, forge, remap or neoform). Defaults to all present stores.
    #[facet(default, args::named)]
    pub kind: Option<DependencyCacheKind>,
    /// Audit only this recipe in the selected store.
    #[facet(default, args::named)]
    pub key: Option<String>,
}

impl CacheDoctorArgs {
    #[cfg(any(windows, target_os = "linux"))]
    pub(crate) fn invoke(
        self,
        invocation_dir: &InvocationDirectory<'_>,
        cancel: &CancellationToken,
    ) -> Result<()> {
        use eyre::ensure;
        use sfm_build::jar_build::doctor_neoform_cache;
        #[cfg(windows)]
        use sfm_build::jar_build::engine::audit_forge_cache;
        use sfm_core::terminal_output::stdout_line;
        use sfm_projection::checked_path::checked_directory;

        ensure!(
            self.key.is_none() || self.kind.is_some(),
            "--key requires --kind"
        );
        let root = checked_directory(&invocation_dir.resolve(&self.cache_root)?)?;
        let mut stores = 0;
        #[cfg(windows)]
        let mut errors = 0;
        for &kind in self
            .kind
            .as_ref()
            .map_or(DependencyCacheKind::ALL.as_slice(), from_ref)
        {
            let store = root.join(kind.store());
            if self.kind.is_none() && !store.try_exists()? {
                continue;
            }
            stores += 1;
            cancel.bail_if_cancelled()?;
            if kind == DependencyCacheKind::Neoform {
                let verified = doctor_neoform_cache(&root, self.key.as_deref(), cancel)?;
                ensure!(
                    self.key.is_none() || !verified.is_empty(),
                    "Requested NeoForm recipe has no current entry"
                );
                stdout_line(format!("NeoForm: {} recipes verified", verified.len()))?;
                continue;
            }
            #[cfg(not(windows))]
            {
                use sfm_build::jar_build::engine::doctor_linux_forge_cache;
                let verified = doctor_linux_forge_cache(&root, kind, self.key.as_deref(), cancel)?;
                ensure!(
                    self.key.is_none() || !verified.is_empty(),
                    "Requested {kind:?} recipe has no current entry"
                );
                stdout_line(format!("{kind:?}: {} recipes verified", verified.len()))?;
            }
            #[cfg(windows)]
            {
                let result = audit_forge_cache(&store, kind, self.key.as_deref(), cancel)?;
                errors += result.incomplete.len() + result.damaged.len();
                ensure!(
                    self.key.is_none() || result.verified + errors > 0,
                    "Requested {kind:?} recipe has no entries"
                );
                stdout_line(format!(
                    "{kind:?}: {} recipes, {} verified, {} incomplete, {} damaged",
                    result.keys,
                    result.verified,
                    result.incomplete.len(),
                    result.damaged.len()
                ))?;
                for path in result.incomplete {
                    stdout_line(format!("Incomplete entry {}", path.display()))?;
                }
                for (path, reason) in result.damaged {
                    stdout_line(format!("Damaged entry {}: {reason}", path.display()))?;
                }
            }
        }
        ensure!(
            stores != 0,
            "No dependency stores found under {}",
            root.display()
        );
        #[cfg(windows)]
        ensure!(errors == 0, "{errors} incomplete or damaged cache entries");
        Ok(())
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    pub(crate) fn invoke(self, _: &InvocationDirectory<'_>, _: &CancellationToken) -> Result<()> {
        eyre::bail!("Minecraft dependency cache maintenance supports Windows and Linux")
    }
}
