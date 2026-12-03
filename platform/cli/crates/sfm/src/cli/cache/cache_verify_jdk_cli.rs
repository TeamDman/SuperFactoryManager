//! Explicit expensive audit of a selected projection's managed JBRSDK cache.

use eyre::Context as _;
use facet::Facet;
use figue as args;
use sfm_build::jar_build::engine::resolve_native_cache_path;
use sfm_build::jdk::host_jbrsdk_platform;
use sfm_build::jdk_artifact_cache::audit_pinned_jbrsdk_zip;
use sfm_core::paths::CacheHome;
use sfm_core::paths::InvocationDirectory;
use sfm_core::terminal_output::stdout_line;
use sfm_lockfile::toolchain_lockfile_schema::read_jdk_pins;
use sfm_projection::core_catalog::CoreCatalog;
use std::fs;
use std::path::PathBuf;

#[derive(Facet, Debug)]
pub struct CacheVerifyJdkArgs {
    /// Existing catalogued projection root whose lock selects the SDK.
    #[facet(args::named)]
    pub project_root: PathBuf,
    /// Existing managed cache root that defaults to the configured SFM cache root.
    #[facet(default, args::named)]
    pub cache_root: Option<PathBuf>,
}

impl CacheVerifyJdkArgs {
    /// Rehash the archive and compare every installed file. This never repairs or deletes.
    /// # Errors
    /// Returns an error if the selected SDK inventory cannot be read or verified.
    pub fn invoke(
        self,
        invocation_dir: &InvocationDirectory<'_>,
        cache_home: Option<&CacheHome>,
    ) -> eyre::Result<()> {
        let (catalog, selected_key) =
            CoreCatalog::for_project(&invocation_dir.resolve(&self.project_root)?)?;
        let project = catalog
            .repo_root
            .join(catalog.catalog.project_dir(&selected_key)?);
        let lock_path = project.join("sfm-toolchain.lock.json");
        let input = fs::read_to_string(&lock_path)
            .wrap_err_with(|| format!("Failed to read {}", lock_path.display()))?;
        let pins = read_jdk_pins(&input)?
            .ok_or_else(|| eyre::eyre!("Selected projection has no pinned JBRSDK catalog"))?;
        let explicit = self
            .cache_root
            .as_deref()
            .map(|path| invocation_dir.resolve(path))
            .transpose()?;
        let root = resolve_native_cache_path(&catalog.repo_root, explicit.as_deref(), cache_home);
        let sdk_cache = root.join("minecraft-toolchain").join("jbrsdk");
        let platform = host_jbrsdk_platform()
            .ok_or_else(|| eyre::eyre!("No pinned JBRSDK platform mapping for this host"))?;
        let mut count = 0usize;
        for pin in &pins {
            for artifact in pin
                .artifacts
                .iter()
                .filter(|artifact| artifact.platform == platform)
            {
                audit_pinned_jbrsdk_zip(pin, artifact, &sdk_cache).wrap_err_with(|| {
                    format!("JBRSDK audit failed for {} {}", pin.version, platform)
                })?;
                count += 1;
            }
        }
        eyre::ensure!(
            count > 0,
            "Selected projection has no JBRSDK pin for {platform}"
        );
        stdout_line(format!(
            "Verified {count} pinned JBRSDK archive/install pair(s) for {selected_key}"
        ))
    }
}
