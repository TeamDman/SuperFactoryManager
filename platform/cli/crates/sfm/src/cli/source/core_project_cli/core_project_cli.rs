//! Named-project generation from the authored template tree.
//!
//! This route deliberately has no overlay, snapshot, preset, source-root or
//! arbitrary output-root argument. Historical imports remain comparison tools,
//! not production inputs to this collector.

use super::CoreManifestArgs;
use super::CoreProjectCompileArgs;
use super::CoreProjectGradleArgs;
use super::CoreProjectSelectionArgs;
use super::CoreProjectSourcesArgs;
use super::CoreProjectSyncArgs;
use super::CoreVerifyArgs;
use super::core_project_report::project_report;
use super::generation_policy::GenerationPolicy;
use super::invoke_gradle::invoke_gradle;
use super::native_catalog_invocation::invoke_native_compile;
use super::native_catalog_invocation::invoke_native_jar;
use super::released_sources;
use crate::cli::InvocationHomes;
use crate::cli::output::CliOutput;
use eyre::Result;
use facet::Facet;
use figue::{self as args};
use sfm_core::cancellation::CancellationToken;
use sfm_projection::manifestation::manifest_with_inventory;
use sfm_projection::manifestation::render_selected;
use sfm_projection::sfm_repo_path::SfmRepoPath;
use sfm_projection::sync::SyncMode;
use sfm_projection::verify_matrix::verify;
use std::path::Path;

#[derive(Debug, Facet)]
pub struct CoreProjectArgs {
    #[facet(args::subcommand)]
    pub command: CoreProjectCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum CoreProjectCommand {
    /// Render selected authored files into selected projections using Git dirty protection.
    Manifest(CoreManifestArgs),
    /// Compare every catalog projection's selected files and omissions against disk.
    Verify(CoreVerifyArgs),
    /// Preview core-owned generation and conflict checks without writing.
    DryRun(CoreProjectSelectionArgs),
    /// Require a named project's sources and ownership to match current inputs.
    Check(CoreProjectSelectionArgs),
    /// Synchronize an exact catalog destination after contributor-edit checks.
    Sync(CoreProjectSyncArgs),
    /// Build a selected project; release inputs must already be synchronized.
    Build(CoreProjectGradleArgs),
    /// Native compile of an exact released recipe or declared development profile.
    Compile(CoreProjectCompileArgs),
    /// Return verified Linux released `NeoForm` sources as an archive or persistent filetree.
    Sources(CoreProjectSourcesArgs),
    /// Package an exact release recipe or declared development profile; no app launch.
    Jar(CoreProjectCompileArgs),
    /// Run a selected project without changing another projection or its saves.
    Run(CoreProjectGradleArgs),
}

impl CoreProjectArgs {
    fn resolve_selected_root(
        command: &mut CoreProjectCommand,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> Result<()> {
        let selected = match command {
            CoreProjectCommand::Manifest(_) | CoreProjectCommand::Verify(_) => None,
            CoreProjectCommand::DryRun(args) | CoreProjectCommand::Check(args) => Some(args),
            CoreProjectCommand::Sync(args) => Some(&mut args.project),
            CoreProjectCommand::Build(args) | CoreProjectCommand::Run(args) => {
                Some(&mut args.project)
            }
            CoreProjectCommand::Compile(args) | CoreProjectCommand::Jar(args) => {
                Some(&mut args.project)
            }
            CoreProjectCommand::Sources(args) => Some(&mut args.project),
        };
        if let Some(selected) = selected {
            selected.resolve_root(invocation_dir, homes.app_home())?;
        }
        Ok(())
    }

    pub(crate) fn invoke_in(
        self,
        cancellation: &CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> Result<CliOutput> {
        let mut command = self.command;
        Self::resolve_selected_root(&mut command, invocation_dir, homes)?;
        let (args, policy, operation, allow_dirty) = match command {
            CoreProjectCommand::Verify(args) => {
                let repo_root = SfmRepoPath::discover_for_app_home(
                    args.repo_root.as_deref(),
                    invocation_dir,
                    homes.app_home(),
                )?;
                return Ok(CliOutput::facet(verify(
                    repo_root.as_path(),
                    invocation_dir,
                    args.jobs.unwrap_or(homes.available_parallelism()),
                    cancellation,
                )?));
            }
            CoreProjectCommand::Manifest(args) => {
                let repo_root = SfmRepoPath::discover_for_app_home(
                    args.repo_root.as_deref(),
                    invocation_dir,
                    homes.app_home(),
                )?;
                let (root, inventory, rendered) = render_selected(
                    repo_root.as_path(),
                    invocation_dir,
                    &args.file,
                    &args.projection,
                    cancellation,
                )?;
                return Ok(CliOutput::facet(manifest_with_inventory(
                    &root,
                    &rendered,
                    &args.allow_dirty,
                    args.dry_run,
                    Some(&inventory),
                )?));
            }
            CoreProjectCommand::Compile(args) => {
                return invoke_native_compile(&args, cancellation, invocation_dir, homes);
            }
            CoreProjectCommand::Sources(args) => {
                return released_sources::invoke(&args, cancellation, invocation_dir, homes);
            }
            CoreProjectCommand::Jar(args) => {
                return invoke_native_jar(&args, cancellation, invocation_dir, homes);
            }
            CoreProjectCommand::Build(args) => {
                return invoke_gradle(
                    homes.host(),
                    args,
                    false,
                    cancellation,
                    invocation_dir,
                    homes.cache_home()?,
                );
            }
            CoreProjectCommand::Run(args) => {
                return invoke_gradle(
                    homes.host(),
                    args,
                    true,
                    cancellation,
                    invocation_dir,
                    homes.cache_home()?,
                );
            }
            CoreProjectCommand::DryRun(args) => (
                args,
                GenerationPolicy::Requested(SyncMode::DryRun),
                "dry_run",
                None,
            ),
            CoreProjectCommand::Check(args) => {
                (args, GenerationPolicy::CheckSnapshot, "check", None)
            }
            CoreProjectCommand::Sync(args) => (
                args.project,
                GenerationPolicy::Requested(SyncMode::Apply),
                "sync",
                args.allow_dirty,
            ),
        };
        let report = project_report(
            &args,
            policy,
            operation,
            &allow_dirty,
            cancellation,
            invocation_dir,
        )?;
        Ok(CliOutput::facet(report))
    }
}
