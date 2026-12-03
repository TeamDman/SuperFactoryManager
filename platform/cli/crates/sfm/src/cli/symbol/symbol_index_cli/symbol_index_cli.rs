use super::SymbolIndexRefreshArgs;
use super::SymbolIndexShowArgs;
use crate::cli::InvocationHomes;
use crate::cli::output::CliOutput;
use crate::cli::projection_selector::resolve_projection_root;
use facet::Facet;
use figue::{self as args};
use sfm_build::jar_build::engine::select_branch_source_cache_with_home;
use sfm_build::jar_build::engine::select_project_source_cache_with_home;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::AppHome;
use std::path::Path;
use std::path::PathBuf;

#[derive(Facet, Debug)]
pub struct SymbolIndexArgs {
    /// Guarded cache override; defaults to the configured SFM cache root.
    #[facet(default, args::named)]
    pub cache_root: Option<PathBuf>,
    #[facet(args::subcommand)]
    pub command: SymbolIndexCommand,
}

#[derive(Facet, Debug)]
#[repr(u8)]
pub enum SymbolIndexCommand {
    /// Acquire preferred dependency sources and reuse a matching managed index, or rebuild it.
    Refresh(SymbolIndexRefreshArgs),
    /// Deeply verify the payload and show its identity, status, and paths.
    Show(SymbolIndexShowArgs),
}

impl SymbolIndexArgs {
    pub(super) fn resolve_paths_in(
        &mut self,
        invocation_dir: &Path,
        app_home: &AppHome,
    ) -> eyre::Result<()> {
        let resolve = |path: &mut Option<PathBuf>| {
            if let Some(path) = path
                && path.is_relative()
            {
                *path = invocation_dir.join(&*path);
            }
        };
        resolve(&mut self.cache_root);
        let (branch, project_root, projection, repo_root) = match &mut self.command {
            SymbolIndexCommand::Refresh(args) => {
                resolve(&mut args.java_home);
                (
                    &args.branch,
                    &mut args.project_root,
                    &mut args.projection,
                    &mut args.repo_root,
                )
            }
            SymbolIndexCommand::Show(args) => (
                &args.branch,
                &mut args.project_root,
                &mut args.projection,
                &mut args.repo_root,
            ),
        };
        if repo_root.is_some() && projection.is_none() {
            eyre::bail!("--repo-root requires --projection");
        }
        match (
            branch.as_ref(),
            project_root.as_deref(),
            projection.as_deref(),
        ) {
            (Some(_), None, None) => {}
            (None, Some(root), None) => {
                eyre::ensure!(
                    !root.as_os_str().is_empty(),
                    "--project-root cannot be empty"
                );
                resolve(project_root);
            }
            (None, None, Some(key)) => {
                *project_root = Some(resolve_projection_root(
                    key,
                    repo_root.as_deref(),
                    invocation_dir,
                    app_home,
                )?);
                *projection = None;
                *repo_root = None;
            }
            _ => {
                eyre::bail!(
                    "symbol index requires exactly one of --branch, --project-root, or --projection"
                );
            }
        }
        Ok(())
    }

    /// # Errors
    ///
    /// Returns an error when branch resolution, acquisition, indexing, or
    /// immutable publication fails.
    pub fn invoke_in(
        mut self,
        cancellation_token: &CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> eyre::Result<CliOutput> {
        let app_home = homes.app_home();
        self.resolve_paths_in(invocation_dir, app_home)?;
        let (branch, project_root) = match &self.command {
            SymbolIndexCommand::Refresh(args) => (&args.branch, &args.project_root),
            SymbolIndexCommand::Show(args) => (&args.branch, &args.project_root),
        };
        let selected = if let Some(project_root) = project_root {
            select_project_source_cache_with_home(
                project_root,
                self.cache_root.as_deref(),
                homes.available_cache_home(),
                cancellation_token,
            )?
        } else {
            select_branch_source_cache_with_home(
                branch
                    .as_ref()
                    .ok_or_else(|| eyre::eyre!("symbol index workspace is required"))?,
                self.cache_root.as_deref(),
                homes.available_cache_home(),
                cancellation_token,
                app_home,
            )?
        };
        match self.command {
            SymbolIndexCommand::Refresh(args) => {
                args.invoke_in(cancellation_token, invocation_dir, selected.home(), homes)
            }
            SymbolIndexCommand::Show(args) => args.invoke_in(
                homes.host(),
                invocation_dir,
                selected.home().clone(),
                app_home,
            ),
        }
    }
}
