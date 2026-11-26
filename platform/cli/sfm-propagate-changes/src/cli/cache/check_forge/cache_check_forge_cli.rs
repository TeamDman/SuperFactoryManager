use crate::cancellation::CancellationToken;
use crate::cli::InvocationHomes;
use crate::cli::source::CoreProjectSelectionArgs;
use crate::paths::InvocationDirectory;
use eyre::Result;
use facet::Facet;
use figue as args;
use std::path::PathBuf;

#[derive(Facet, Debug)]
pub struct CacheCheckForgeArgs {
    #[facet(flatten)]
    pub project: CoreProjectSelectionArgs,
    /// Shared toolchain cache. Defaults to the checkout's sfm-toolchain-data.
    #[facet(default, args::named)]
    pub cache_root: Option<PathBuf>,
    /// Use the same Java installation selected for the development build.
    #[facet(default, args::named)]
    pub java_home: Option<PathBuf>,
}

impl CacheCheckForgeArgs {
    #[cfg(windows)]
    pub(crate) fn invoke(
        mut self,
        dir: &InvocationDirectory<'_>,
        homes: &InvocationHomes,
        cancel: &CancellationToken,
    ) -> Result<()> {
        use crate::cli::source::CoreProjectCompileArgs;
        use crate::cli::source::check_development_forge_cache;
        use crate::source_projection::native_project_target::NATIVE_DEPENDENCY_PROFILE;
        use crate::terminal_output::stdout_line;

        self.project.resolve_root(dir.as_path())?;
        let args = CoreProjectCompileArgs {
            project: self.project,
            released_recipe: None,
            dependency_profile: Some(NATIVE_DEPENDENCY_PROFILE.to_owned()),
            java_home: self.java_home,
            cache_root: self.cache_root,
            isolated_project_cache: None,
            rebuild_shared_mcp: false,
            output_name: None,
            explain_rebuild: false,
            wait_for_build_lock: false,
        };
        let remaps = check_development_forge_cache(&args, cancel, dir.as_path(), homes)?;
        stdout_line(format!(
            "{}: MCP, Forge and {remaps} dependency remaps available",
            args.project.projection
        ))
    }

    #[cfg(not(windows))]
    pub(crate) fn invoke(
        self,
        _: &InvocationDirectory<'_>,
        _: &InvocationHomes,
        _: &CancellationToken,
    ) -> Result<()> {
        eyre::bail!("Checking a migrated Windows Forge cache requires Windows")
    }
}
