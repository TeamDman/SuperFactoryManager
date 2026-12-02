//! Named-project generation from the authored template tree.
//!
//! This route deliberately has no overlay, snapshot, preset, source-root or
//! arbitrary output-root argument. Historical imports remain comparison tools,
//! not production inputs to this collector.

use super::core_project_gradle::GradleRunOptions;
use super::core_project_gradle::development_mod_version;
use super::core_project_gradle::game_test_exit_override;
use super::core_project_gradle::gradle_property;
use super::core_project_gradle::report_build_artifacts;
use super::core_project_gradle::run_project_gradle;
use super::core_project_gradle::validate_gradle_profile;
use super::core_project_gradle::validate_gradle_task;
use crate::cancellation::CancellationToken;
use crate::cli::InvocationHomes;
use crate::cli::output::CliOutput;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::NamedCompileOptions;
use crate::jar_build::engine::NamedPinnedSdk;
use crate::jar_build::engine::SdkAvailability;
#[cfg(windows)]
use crate::jar_build::engine::check_named_forge_cache;
use crate::jar_build::engine::preflight_named_cache_root;
use crate::jar_build::engine::preflight_named_jar_output_name;
use crate::jar_build::engine::resolve_native_cache_path;
use crate::jar_build::engine::select_named_pinned_sdk;
use crate::jar_build::invoke_development_project;
use crate::jdk::resolve_exact_java;
use crate::jdk::resolve_exact_java_for_minecraft_dir;
use crate::paths::AppHome;
use crate::paths::CacheHome;
use crate::source_projection::catalog_owned_project::CatalogOwnedProject;
use crate::source_projection::catalog_owned_project::CollectedCatalogProject;
use crate::source_projection::catalog_owned_project::collect_catalog_project_from_metadata;
use crate::source_projection::catalog_project_metadata::CatalogProjectMetadata;
use crate::source_projection::checked_path::checked_directory;
use crate::source_projection::checked_path::checked_file;
use crate::source_projection::core_catalog::CoreCatalog;
use crate::source_projection::core_inputs::CORE_ROOT;
use crate::source_projection::core_inputs::CoreProjectInputs;
use crate::source_projection::core_inputs::discover_core_source_files;
use crate::source_projection::manifestation::manifest_with_inventory;
use crate::source_projection::manifestation::render_selected;
use crate::source_projection::named_root::catalog_selection_root;
use crate::source_projection::native_project_target::NATIVE_DEPENDENCY_PROFILE;
use crate::source_projection::native_project_target::development_native_loader;
use crate::source_projection::native_project_target::native_tool_java_major;
use crate::source_projection::projection_environment::ProjectionEnvironment;
use crate::source_projection::provenance::sha256;
use crate::source_projection::sfm_repo_path::SfmRepoPath;
use crate::source_projection::sync::ProjectedArtifact;
use crate::source_projection::sync::SyncMode;
use crate::source_projection::sync::SyncReport;
use crate::source_projection::sync::sync_catalog_selection;
use crate::source_projection::verify_matrix::verify;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use figue::{self as args};
use std::collections::BTreeMap;
#[cfg(test)]
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

#[path = "core_project_sources.rs"]
mod released_sources;
pub use released_sources::CoreProjectSourcesArgs;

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
    Sync(CoreProjectSelectionArgs),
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

#[derive(Debug, Facet)]
pub struct CoreVerifyArgs {
    /// Repository root containing projections.json; defaults to the containing SFM checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
    /// Maximum simultaneous projections. Defaults to eight.
    #[facet(default, args::named)]
    pub jobs: Option<usize>,
}

#[derive(Debug, Facet)]
pub struct CoreManifestArgs {
    /// Repository root containing projections.json; defaults to the containing SFM checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
    /// Repeat for paths relative to the core template. Omit or use * for all files.
    #[facet(default, args::named)]
    pub file: Vec<String>,
    /// Repeat for exact projection keys; omitted or * means all projections.
    #[facet(default, args::named)]
    pub projection: Vec<String>,
    /// Allow dirty selected outputs, optionally restricted to a repository-relative path.
    #[facet(default, args::named)]
    #[expect(
        clippy::option_option,
        reason = "Figue distinguishes absent, bare and path-scoped --allow-dirty"
    )]
    pub allow_dirty: Option<Option<String>>,
    #[facet(default = false, args::named)]
    pub dry_run: bool,
}

#[derive(Debug, Facet)]
pub struct CoreProjectSelectionArgs {
    /// Repository root containing projections.json and the core template tree.
    /// Defaults to the containing SFM checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
    /// Exact catalog key; its values, not its spelling, select the context.
    #[facet(args::named)]
    pub projection: String,
}

impl CoreProjectSelectionArgs {
    pub(crate) fn resolve_root(&mut self, invocation_dir: &Path, app_home: &AppHome) -> Result<()> {
        if self.repo_root.is_none() {
            self.repo_root = Some(discover_source_repo_root(invocation_dir, app_home)?);
        }
        Ok(())
    }

    fn root(&self) -> Result<&Path> {
        self.repo_root
            .as_deref()
            .ok_or_else(|| eyre::eyre!("SFM repository root was not resolved; pass --repo-root"))
    }
}

pub(super) fn discover_source_repo_root(
    invocation_dir: &Path,
    app_home: &AppHome,
) -> Result<PathBuf> {
    let loaded = CoreCatalog::load_for_invocation_with_app_home(None, invocation_dir, app_home)?;
    Ok(loaded.repo_root.into())
}

#[derive(Debug, Facet)]
pub struct CoreProjectGradleArgs {
    #[facet(flatten)]
    pub project: CoreProjectSelectionArgs,
    /// Explicit JDK home; otherwise use the projected exact toolchain lock.
    #[facet(default, args::named)]
    pub java_home: Option<PathBuf>,
    /// Defaults to jar for build or runClient for run.
    #[facet(default, args::named)]
    pub task: Option<String>,
    /// Optional declared Gradle profile, such as rust-toolchain.
    #[facet(default, args::named)]
    pub gradle_profile: Option<String>,
    /// Use only previously cached Gradle dependencies and Minecraft assets.
    #[facet(default = false, args::named)]
    pub offline: bool,
}

#[derive(Debug, Facet)]
pub struct CoreProjectCompileArgs {
    #[facet(flatten)]
    pub project: CoreProjectSelectionArgs,
    /// Declared schema-4 dependency profile (defaults to rust-toolchain).
    #[facet(default, args::named)]
    pub dependency_profile: Option<String>,
    /// Explicit SDK home; otherwise use the selected lock pin or legacy exact-major JDK.
    #[facet(default, args::named)]
    pub java_home: Option<PathBuf>,
    /// Guarded native root override; defaults to the configured SFM cache root.
    #[facet(default, args::named)]
    pub cache_root: Option<PathBuf>,
    /// Compile in an isolated build directory under the selected projection.
    /// Stable names can be reused for an unchanged reconstruction check.
    #[facet(default, args::named)]
    pub isolated_project_cache: Option<String>,
    /// Rebuild the checked shared MCP producer without refreshing locked dependencies.
    /// Requires an isolated dev 1.19.2 compile.
    #[facet(default = false, args::named)]
    pub rebuild_shared_mcp: bool,
    /// Create-only alternate JAR basename; preserves an existing canonical output.
    #[facet(default, args::named)]
    pub output_name: Option<String>,
    #[facet(default = false, args::named)]
    pub explain_rebuild: bool,
    #[facet(default = false, args::named)]
    pub wait_for_build_lock: bool,
}

#[derive(Debug, Facet)]
struct CoreArtifactReport {
    authored_input: String,
    source_sha256: String,
    output_sha256: String,
    output_bytes: u64,
}

#[derive(Debug, Eq, Facet, PartialEq)]
#[facet(rename_all = "snake_case")]
#[repr(u8)]
enum GenerationValidationStatus {
    NotPerformed,
}

#[derive(Debug, Facet)]
struct CoreProjectReport {
    schema: String,
    scope: String,
    operation: String,
    projection_key: String,
    target_id: String,
    minecraft_version: String,
    environment: String,
    context_identity: String,
    project_dir: String,
    catalog_sha256: String,
    feature_definitions_sha256: String,
    authored_source_inventory_sha256: String,
    enabled_features: Vec<String>,
    omitted_source_paths: Vec<String>,
    artifacts: BTreeMap<String, CoreArtifactReport>,
    created: Vec<String>,
    updated: Vec<String>,
    removed: Vec<String>,
    unchanged: Vec<String>,
    manifest_changed: bool,
    writes_performed: bool,
    compilation: GenerationValidationStatus,
    release_compatibility: GenerationValidationStatus,
}

#[derive(Clone, Copy)]
enum GenerationPolicy {
    Requested(SyncMode),
    CheckSnapshot,
    BuildRun,
}

impl CoreProjectArgs {
    pub(crate) fn invoke_in(
        self,
        cancellation: &CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> Result<CliOutput> {
        let mut command = self.command;
        let selected = match &mut command {
            CoreProjectCommand::Manifest(_) | CoreProjectCommand::Verify(_) => None,
            CoreProjectCommand::DryRun(args)
            | CoreProjectCommand::Check(args)
            | CoreProjectCommand::Sync(args) => Some(args),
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
        let (args, policy, operation) = match command {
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
            ),
            CoreProjectCommand::Check(args) => (args, GenerationPolicy::CheckSnapshot, "check"),
            CoreProjectCommand::Sync(args) => {
                (args, GenerationPolicy::Requested(SyncMode::Apply), "sync")
            }
        };
        let report = project_report(&args, policy, operation, cancellation, invocation_dir)?;
        Ok(CliOutput::facet(report))
    }
}

fn invoke_native_compile(
    args: &CoreProjectCompileArgs,
    cancellation: &CancellationToken,
    invocation_dir: &Path,
    homes: &InvocationHomes,
) -> Result<CliOutput> {
    ensure!(
        args.output_name.is_none(),
        "--output-name is only supported by source project jar"
    );
    invoke_native_catalog(args, false, cancellation, invocation_dir, homes)
}

fn invoke_native_jar(
    args: &CoreProjectCompileArgs,
    cancellation: &CancellationToken,
    invocation_dir: &Path,
    homes: &InvocationHomes,
) -> Result<CliOutput> {
    ensure!(
        args.isolated_project_cache.is_none() && !args.rebuild_shared_mcp,
        "--isolated-project-cache and --rebuild-shared-mcp are compile-only"
    );
    preflight_named_jar_output_name(args.output_name.as_deref())?;
    invoke_native_catalog(args, true, cancellation, invocation_dir, homes)
}

fn invoke_native_catalog(
    args: &CoreProjectCompileArgs,
    package: bool,
    cancellation: &CancellationToken,
    invocation_dir: &Path,
    homes: &InvocationHomes,
) -> Result<CliOutput> {
    cancellation.bail_if_cancelled()?;
    let (metadata, collected) = collect_native_catalog(args, package, invocation_dir)?;
    collected.native_profile()?;
    let compiler_major = collected.build_target().java_major;
    let cache_home = homes.available_cache_home();
    let (checked, sdk) = match collected.environment() {
        ProjectionEnvironment::Release => {
            ensure!(
                args.isolated_project_cache.is_none() && !args.rebuild_shared_mcp,
                "--isolated-project-cache and --rebuild-shared-mcp require a development projection"
            );
            let checked = collected.admit_release_invocation()?;
            let sdk = select_native_sdk(
                NativeSdkEnvironment {
                    host: homes.host(),
                    cache_home,
                    invocation_dir,
                },
                args,
                &metadata.catalog,
                compiler_major,
                SdkAvailability::InstallIfMissing,
                cancellation,
            )?;
            (checked, sdk)
        }
        ProjectionEnvironment::Dev => {
            let sdk = select_native_sdk(
                NativeSdkEnvironment {
                    host: homes.host(),
                    cache_home,
                    invocation_dir,
                },
                args,
                &metadata.catalog,
                compiler_major,
                SdkAvailability::InstallIfMissing,
                cancellation,
            )?;
            cancellation.bail_if_cancelled()?;
            let checked = collected.prepare_development_invocation(false)?;
            ensure!(
                sdk.recheck(
                    args,
                    &metadata.catalog,
                    cache_home,
                    invocation_dir,
                    cancellation
                )?,
                "selected Java changed after generation; retry with the current lock"
            );
            (checked, sdk)
        }
    };
    let options = sdk.compile_options(homes, args);
    Ok(CliOutput::facet(invoke_development_project(
        checked,
        NATIVE_DEPENDENCY_PROFILE,
        &options,
        package,
        args.output_name.as_deref(),
        cancellation,
    )?))
}

#[cfg(windows)]
pub(crate) fn check_development_forge_cache(
    args: &CoreProjectCompileArgs,
    cancellation: &CancellationToken,
    invocation_dir: &Path,
    homes: &InvocationHomes,
) -> Result<usize> {
    let (metadata, collected) = collect_native_catalog(args, false, invocation_dir)?;
    ensure!(
        collected.environment() == ProjectionEnvironment::Dev,
        "development native admission requires a development projection"
    );
    let checked = collected.check_current_development_invocation()?;
    let profile = checked.native_profile()?;
    let sdk = select_native_sdk(
        NativeSdkEnvironment {
            host: homes.host(),
            cache_home: homes.available_cache_home(),
            invocation_dir,
        },
        args,
        &metadata.catalog,
        checked.receipt().java_major,
        SdkAvailability::ExistingOnly(profile.pins.as_deref()),
        cancellation,
    )?;
    let options = sdk.compile_options(homes, args);
    check_named_forge_cache(
        &checked,
        &options,
        &profile.lock,
        profile.pins.as_deref(),
        cancellation,
    )
}

fn collect_native_catalog(
    args: &CoreProjectCompileArgs,
    package: bool,
    invocation_dir: &Path,
) -> Result<(CatalogProjectMetadata, CollectedCatalogProject)> {
    let profile = args
        .dependency_profile
        .as_deref()
        .unwrap_or(NATIVE_DEPENDENCY_PROFILE);
    ensure!(
        profile == NATIVE_DEPENDENCY_PROFILE,
        "native build requires the declared rust-toolchain profile"
    );
    if let Some(label) = args.isolated_project_cache.as_deref() {
        ensure!(
            !package
                && !label.is_empty()
                && label.len() <= 64
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')),
            "--isolated-project-cache requires a compile and a 1-64 character ASCII label"
        );
    }
    ensure!(
        !args.rebuild_shared_mcp || (!package && args.isolated_project_cache.is_some()),
        "--rebuild-shared-mcp requires a development compile with --isolated-project-cache"
    );
    let initial = CoreCatalog::load(args.project.root()?, invocation_dir)?;
    let entry = initial.catalog.entry(&args.project.projection)?;
    ensure!(
        !args.rebuild_shared_mcp
            || (entry.target_id()? == "1.19.2" && entry.minecraft_version == "1.19.2"),
        "--rebuild-shared-mcp supports only the dev 1.19.2 Forge projection"
    );
    development_native_loader(entry.target_id()?, &entry.minecraft_version)?;
    let metadata = CatalogProjectMetadata::load(initial)?;
    let collected =
        collect_catalog_project_from_metadata(&metadata, &args.project.projection, false)?;
    Ok((metadata, collected))
}

fn admit_named_project(
    host: &MinecraftToolchainEnvironment,
    args: &CoreProjectCompileArgs,
    catalog: CoreCatalog,
    cache_home: Option<&CacheHome>,
    invocation_dir: &Path,
    cancellation: &CancellationToken,
) -> Result<(CatalogOwnedProject, NativeSdkSelection)> {
    let metadata = CatalogProjectMetadata::load(catalog)?;
    let collected =
        collect_catalog_project_from_metadata(&metadata, &args.project.projection, false)?;
    let compiler_major = collected.build_target().java_major;
    cancellation.bail_if_cancelled()?;
    let (checked, sdk) = match collected.environment() {
        ProjectionEnvironment::Release => {
            let checked = collected.admit_release_invocation()?;
            let sdk = select_native_sdk(
                NativeSdkEnvironment {
                    host,
                    cache_home,
                    invocation_dir,
                },
                args,
                &metadata.catalog,
                compiler_major,
                SdkAvailability::InstallIfMissing,
                cancellation,
            )?;
            (checked, sdk)
        }
        ProjectionEnvironment::Dev => {
            let sdk = select_native_sdk(
                NativeSdkEnvironment {
                    host,
                    cache_home,
                    invocation_dir,
                },
                args,
                &metadata.catalog,
                compiler_major,
                SdkAvailability::InstallIfMissing,
                cancellation,
            )?;
            let checked = collected.prepare_development_invocation(false)?;
            ensure!(
                sdk.recheck(
                    args,
                    &metadata.catalog,
                    cache_home,
                    invocation_dir,
                    cancellation
                )?,
                "selected Java changed during development synchronization"
            );
            (checked, sdk)
        }
    };
    Ok((checked, sdk))
}

struct NativeSdkSelection {
    host: MinecraftToolchainEnvironment,
    home: PathBuf,
    cache_root: PathBuf,
    pinned: Option<Arc<NamedPinnedSdk>>,
    required_major: u32,
}

impl NativeSdkSelection {
    fn compile_options(
        self,
        homes: &InvocationHomes,
        args: &CoreProjectCompileArgs,
    ) -> NamedCompileOptions {
        NamedCompileOptions {
            cache_home: homes.available_cache_home().cloned(),
            host: self.host,
            java_trust: homes.java_trust().clone(),
            java_home: self.home,
            cache_root: Some(self.cache_root),
            pinned_sdk: self.pinned,
            isolated_project_cache: args.isolated_project_cache.clone(),
            rebuild_shared_mcp: args.rebuild_shared_mcp,
            explain_rebuild: args.explain_rebuild,
            wait_for_build_lock: args.wait_for_build_lock,
        }
    }

    fn recheck(
        &self,
        args: &CoreProjectCompileArgs,
        selected: &CoreCatalog,
        cache_home: Option<&CacheHome>,
        invocation_dir: &Path,
        cancellation: &CancellationToken,
    ) -> Result<bool> {
        let current_root =
            resolve_native_cache_path(&selected.repo_root, args.cache_root.as_deref(), cache_home);
        if current_root != self.cache_root {
            return Ok(false);
        }
        if let Some(pinned) = &self.pinned {
            let project = selected
                .repo_root
                .join(selected.catalog.project_dir(&args.project.projection)?);
            pinned.recheck_lock(
                &project.join("sfm-toolchain.lock.json"),
                self.required_major,
                cancellation,
            )?;
            return Ok(pinned.home() == self.home);
        }
        Ok(resolve_native_sdk_home(
            &self.host,
            args,
            selected,
            self.required_major,
            SdkAvailability::InstallIfMissing,
            cache_home,
            invocation_dir,
        )? == self.home)
    }
}

struct NativeSdkEnvironment<'a> {
    host: &'a MinecraftToolchainEnvironment,
    cache_home: Option<&'a CacheHome>,
    invocation_dir: &'a Path,
}

fn select_native_sdk(
    NativeSdkEnvironment {
        host,
        cache_home,
        invocation_dir,
    }: NativeSdkEnvironment<'_>,
    args: &CoreProjectCompileArgs,
    selected: &CoreCatalog,
    compiler_major: u16,
    availability: SdkAvailability<'_>,
    cancellation: &CancellationToken,
) -> Result<NativeSdkSelection> {
    let entry = selected.catalog.entry(&args.project.projection)?;
    let required_major =
        native_tool_java_major(entry.target_id()?, &entry.minecraft_version, compiler_major)?;
    let project = selected
        .repo_root
        .join(selected.catalog.project_dir(&args.project.projection)?);
    let root =
        resolve_native_cache_path(&selected.repo_root, args.cache_root.as_deref(), cache_home);
    if args.java_home.is_none()
        && let Some(pinned) = select_named_pinned_sdk(
            host,
            &root,
            &selected.repo_root,
            &project,
            required_major,
            availability,
            cancellation,
        )?
    {
        return Ok(NativeSdkSelection {
            host: host.clone(),
            home: pinned.home().to_path_buf(),
            cache_root: pinned.cache_root().to_path_buf(),
            pinned: Some(pinned),
            required_major,
        });
    }
    let home = resolve_native_sdk_home(
        host,
        args,
        selected,
        required_major,
        availability,
        cache_home,
        invocation_dir,
    )?;
    let cache_root = preflight_named_cache_root(&root, &selected.repo_root, &project, &home)?;
    Ok(NativeSdkSelection {
        host: host.clone(),
        home,
        cache_root,
        pinned: None,
        required_major,
    })
}

fn resolve_native_sdk_home(
    host: &MinecraftToolchainEnvironment,
    args: &CoreProjectCompileArgs,
    selected: &CoreCatalog,
    tool_major: u32,
    availability: SdkAvailability<'_>,
    cache_home: Option<&CacheHome>,
    invocation_dir: &Path,
) -> Result<PathBuf> {
    if let Some(explicit) = args.java_home.as_deref() {
        return preflight_native_sdk_home(explicit, invocation_dir);
    }
    let project_root = selected
        .repo_root
        .join(selected.catalog.project_dir(&args.project.projection)?);
    let cache_home = CacheHome(resolve_native_cache_path(
        &selected.repo_root,
        args.cache_root.as_deref(),
        cache_home,
    ));
    let resolved = match availability {
        SdkAvailability::InstallIfMissing => {
            resolve_exact_java_for_minecraft_dir(host, &project_root, tool_major, None, &cache_home)
        }
        SdkAvailability::ExistingOnly(_) => resolve_exact_java(host, tool_major),
    }
    .wrap_err("cannot select the projection's JDK; synchronize its lock or pass --java-home")?;
    let home = resolved.home.as_deref().ok_or_else(|| {
        eyre::eyre!(
            "selected Java {} has no JDK home; install a verified JDK or pass --java-home",
            resolved.executable.display()
        )
    })?;
    preflight_native_sdk_home(home, invocation_dir)
}

fn preflight_native_sdk_home(path: &Path, invocation_dir: &Path) -> Result<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        invocation_dir.join(path)
    };
    let home = checked_directory(&absolute)?;
    for relative in [
        if cfg!(windows) {
            "bin/java.exe"
        } else {
            "bin/java"
        },
        if cfg!(windows) {
            "bin/javac.exe"
        } else {
            "bin/javac"
        },
        "release",
        "lib/modules",
    ] {
        checked_file(&home, relative)?;
    }
    Ok(home)
}

#[cfg(test)]
mod named_native_sdk_preflight_tests {
    use super::*;

    #[test]
    fn named_native_missing_sdk_refuses_before_any_generation() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let missing = directory.path().join("missing-sdk");
        drop(preflight_native_sdk_home(&missing, directory.path()).unwrap_err());
        assert_eq!(fs::read_dir(directory.path())?.count(), 0);
        Ok(())
    }

    #[test]
    fn named_native_sdk_preflight_requires_all_regular_execution_inputs() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let home = directory.path().join("sdk");
        fs::create_dir_all(home.join("bin"))?;
        fs::create_dir_all(home.join("lib"))?;
        let paths = [
            if cfg!(windows) {
                "bin/java.exe"
            } else {
                "bin/java"
            },
            if cfg!(windows) {
                "bin/javac.exe"
            } else {
                "bin/javac"
            },
            "release",
            "lib/modules",
        ];
        for relative in paths {
            drop(preflight_native_sdk_home(&home, directory.path()).unwrap_err());
            fs::write(home.join(relative), b"fixture")?;
        }
        assert_eq!(
            preflight_native_sdk_home(&home, directory.path())?,
            fs::canonicalize(home)?
        );
        Ok(())
    }
}

fn invoke_gradle(
    host: &MinecraftToolchainEnvironment,
    args: CoreProjectGradleArgs,
    run: bool,
    cancellation: &CancellationToken,
    invocation_dir: &Path,
    cache_home: &CacheHome,
) -> Result<CliOutput> {
    cancellation.bail_if_cancelled()?;
    let task = args
        .task
        .as_deref()
        .unwrap_or(if run { "runClient" } else { "jar" });
    validate_gradle_task(task)?;
    if let Some(profile) = &args.gradle_profile {
        validate_gradle_profile(profile)?;
    }
    // Release builds and runs cannot silently regenerate checked-in sources.
    // Development writes are confined to a declared, ignored catalog root.
    let report = project_report(
        &args.project,
        GenerationPolicy::BuildRun,
        "prepare_build_run",
        cancellation,
        invocation_dir,
    )?;
    let loaded = CoreCatalog::load(args.project.root()?, invocation_dir)?;
    ensure!(
        loaded.catalog_sha256() == report.catalog_sha256.as_str()
            && loaded.feature_definitions_sha256() == report.feature_definitions_sha256.as_str()
            && loaded.catalog.context_identity(&args.project.projection)?
                == report.context_identity,
        "named build inputs changed after generation; retry with the current catalog"
    );
    let entry = loaded.catalog.entry(&args.project.projection)?;
    let target = entry.target_id()?;
    let project_root = loaded.repo_root.join(&report.project_dir);
    let inventory = discover_core_source_files(&loaded.repo_root.join(CORE_ROOT))?;
    ensure!(
        inventory.identity()? == report.authored_source_inventory_sha256,
        "authored membership changed after generation"
    );
    let metadata = CoreProjectInputs::for_catalog(&loaded)?;
    let java_major = u32::from(
        metadata
            .targets
            .get(target)
            .ok_or_else(|| eyre::eyre!("missing named build target"))?
            .java_major,
    );
    let explicit_home = args.java_home.map(|path| {
        if path.is_absolute() {
            path
        } else {
            invocation_dir.join(path)
        }
    });
    let resolved = resolve_exact_java_for_minecraft_dir(
        host,
        &project_root,
        java_major,
        explicit_home.as_deref(),
        cache_home,
    )?;
    let home = resolved
        .home
        .as_deref()
        .ok_or_else(|| eyre::eyre!("selected JDK has no home; specify --java-home"))?;
    let version = match entry.environment {
        ProjectionEnvironment::Release => gradle_property(&project_root, "mod_version")?,
        ProjectionEnvironment::Dev => development_mod_version(&project_root)?,
    };
    let init_script = game_test_exit_override(&loaded.repo_root, target, task);
    cancellation.bail_if_cancelled()?;
    // JDK acquisition can take long enough for an editor to change inputs.
    // Refuse stale or edited output immediately before launching Gradle.
    project_report(
        &args.project,
        GenerationPolicy::Requested(SyncMode::Check),
        "pre_launch_check",
        cancellation,
        invocation_dir,
    )?;
    run_project_gradle(
        &project_root,
        task,
        &version,
        home,
        &GradleRunOptions {
            profile: args.gradle_profile.as_deref(),
            offline: args.offline,
            init_script: init_script.as_deref(),
        },
        cancellation,
    )?;
    if !run {
        report_build_artifacts(&project_root, task, &version)?;
    }
    Ok(CliOutput::none())
}

fn project_report(
    args: &CoreProjectSelectionArgs,
    policy: GenerationPolicy,
    operation: &str,
    cancellation: &CancellationToken,
    invocation_dir: &Path,
) -> Result<CoreProjectReport> {
    cancellation.bail_if_cancelled()?;
    let metadata = CatalogProjectMetadata::load(CoreCatalog::load(args.root()?, invocation_dir)?)?;
    let loaded = &metadata.catalog;
    let entry = loaded.catalog.entry(&args.projection)?;
    let mode = match policy {
        GenerationPolicy::Requested(mode) => mode,
        GenerationPolicy::CheckSnapshot => SyncMode::Check,
        GenerationPolicy::BuildRun => match entry.environment {
            ProjectionEnvironment::Release => SyncMode::Check,
            ProjectionEnvironment::Dev => SyncMode::Apply,
        },
    };
    let collected = collect_catalog_project_from_metadata(&metadata, &args.projection, false)?;
    cancellation.bail_if_cancelled()?;
    let artifacts = collected.artifacts();
    let omitted = collected.omitted_paths();
    let inventory = collected.source_inventory();
    let identity = collected.identity();
    let root = catalog_selection_root(
        &loaded.repo_root,
        &loaded.catalog,
        &args.projection,
        artifacts,
        omitted,
    )?;
    let sync = if matches!(policy, GenerationPolicy::CheckSnapshot) {
        collected.check_generated_snapshot(&root)?;
        SyncReport {
            unchanged: artifacts.keys().cloned().collect(),
            ..SyncReport::default()
        }
    } else {
        // The writer repeats conflict checks before replacing generated files.
        sync_catalog_selection(&root, identity, artifacts, omitted, mode, Some(inventory))?
    };
    let mut enabled_features = entry.features.clone();
    enabled_features.sort();
    Ok(CoreProjectReport {
        schema: "sfm:core_project_generation@2".to_owned(),
        scope: "core_owned_source_generation_not_compilation_or_release_acceptance".to_owned(),
        operation: operation.to_owned(),
        projection_key: args.projection.clone(),
        target_id: identity.target_id.clone(),
        minecraft_version: entry.minecraft_version.clone(),
        environment: entry.environment.as_str().to_owned(),
        context_identity: identity.context_identity.clone(),
        project_dir: loaded
            .catalog
            .project_dir(&args.projection)?
            .to_string_lossy()
            .replace('\\', "/"),
        catalog_sha256: loaded.catalog_sha256().to_owned(),
        feature_definitions_sha256: loaded.feature_definitions_sha256().to_owned(),
        authored_source_inventory_sha256: inventory.identity()?,
        enabled_features,
        omitted_source_paths: omitted.iter().cloned().collect(),
        artifacts: artifact_reports(&metadata, artifacts)?,
        writes_performed: sync.needs_write()
            && matches!(mode, SyncMode::Apply | SyncMode::Reconcile),
        created: sync.created,
        updated: sync.updated,
        removed: sync.removed,
        unchanged: sync.unchanged,
        manifest_changed: sync.manifest_changed,
        compilation: GenerationValidationStatus::NotPerformed,
        release_compatibility: GenerationValidationStatus::NotPerformed,
    })
}

fn artifact_reports(
    metadata: &CatalogProjectMetadata,
    artifacts: &BTreeMap<String, ProjectedArtifact>,
) -> Result<BTreeMap<String, CoreArtifactReport>> {
    artifacts
        .iter()
        .map(|(output, artifact)| {
            Ok((
                output.clone(),
                CoreArtifactReport {
                    authored_input: artifact.source_path.clone(),
                    source_sha256: metadata.input_identity(&artifact.source_path)?.to_owned(),
                    output_sha256: sha256(&artifact.output_bytes),
                    output_bytes: artifact.output_bytes.len() as u64,
                },
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git_fixture;
    use crate::paths::CACHE_ROOT_MARKER;
    use crate::paths::CACHE_ROOT_MARKER_CONTENT;
    use crate::source_projection::core_inputs::authored_input_selector;
    use crate::source_projection::projection_definitions::CATALOG_PATH;
    use crate::source_projection::verify_matrix::verify_selected;
    use std::slice;

    fn unavailable_cache_homes() -> InvocationHomes {
        InvocationHomes::new(
            AppHome(PathBuf::from("fixture-settings")),
            Err(eyre::eyre!("fixture cache unavailable")),
        )
    }

    #[test]
    fn omitted_project_root_selects_only_a_valid_current_checkout() -> Result<()> {
        let (fixture, _) = fixture();
        let nested = fixture
            .path()
            .join("platform/minecraft/projections/ignored/nested");
        fs::create_dir_all(&nested)?;
        let mut project = CoreProjectSelectionArgs {
            repo_root: None,
            projection: "ignored/nested".to_owned(),
        };
        let unused_home = AppHome(fixture.path().join("unused-app-home"));
        project.resolve_root(&nested, &unused_home)?;
        let loaded = CoreCatalog::load(fixture.path(), &nested)?;
        assert_eq!(project.root()?, loaded.repo_root.as_path());

        let outside = tempfile::tempdir()?;
        let error = discover_source_repo_root(outside.path(), &unused_home).unwrap_err();
        assert!(error.to_string().contains("--repo-root"), "{error:?}");

        let other_git = tempfile::tempdir()?;
        git_fixture::init(other_git.path());
        let error = discover_source_repo_root(other_git.path(), &unused_home).unwrap_err();
        assert!(
            error.to_string().contains("not an SFM checkout"),
            "{error:?}"
        );
        Ok(())
    }

    #[test]
    fn explicit_project_root_is_not_discovered_again() -> Result<()> {
        let (fixture, _) = fixture();
        let outside = tempfile::tempdir()?;
        let unused_home = AppHome(outside.path().join("unused-app-home"));
        let mut project = CoreProjectSelectionArgs {
            repo_root: Some(fixture.path().to_path_buf()),
            projection: "ignored/nested".to_owned(),
        };
        project.resolve_root(outside.path(), &unused_home)?;
        assert_eq!(project.root()?, fixture.path());
        Ok(())
    }

    #[test]
    fn isolated_project_cache_rejects_unsafe_label_and_package_before_effects() {
        let mut args = CoreProjectCompileArgs {
            project: CoreProjectSelectionArgs {
                repo_root: Some(PathBuf::from("must-not-be-read")),
                projection: "unused".to_owned(),
            },
            dependency_profile: Some("rust-toolchain".to_owned()),
            java_home: Some(PathBuf::from("must-not-be-read")),
            cache_root: None,
            isolated_project_cache: Some("../escape".to_owned()),
            rebuild_shared_mcp: false,
            output_name: None,
            explain_rebuild: false,
            wait_for_build_lock: false,
        };
        let cancellation = CancellationToken::new();
        let invalid = invoke_native_catalog(
            &args,
            false,
            &cancellation,
            Path::new("."),
            &unavailable_cache_homes(),
        )
        .unwrap_err()
        .to_string();
        assert!(invalid.contains("ASCII label"), "{invalid}");
        args.isolated_project_cache = Some("pinned_rebuild_1".to_owned());
        let package = invoke_native_jar(
            &args,
            &cancellation,
            Path::new("."),
            &unavailable_cache_homes(),
        )
        .unwrap_err()
        .to_string();
        assert!(package.contains("compile-only"), "{package}");
        args.isolated_project_cache = None;
        args.rebuild_shared_mcp = true;
        let missing = invoke_native_catalog(
            &args,
            false,
            &cancellation,
            Path::new("."),
            &unavailable_cache_homes(),
        )
        .unwrap_err()
        .to_string();
        assert!(missing.contains("--isolated-project-cache"));
    }

    #[test]
    fn alternate_named_jar_rejects_unsafe_or_unsupported_routes_before_effects() {
        let mut args = CoreProjectCompileArgs {
            project: CoreProjectSelectionArgs {
                repo_root: Some(PathBuf::from("must-not-be-read")),
                projection: "unused".to_owned(),
            },
            dependency_profile: None,
            java_home: Some(PathBuf::from("must-not-be-read")),
            cache_root: None,
            isolated_project_cache: None,
            rebuild_shared_mcp: false,
            output_name: Some("../escape.jar".to_owned()),
            explain_rebuild: false,
            wait_for_build_lock: false,
        };
        let cancellation = CancellationToken::new();
        let invalid = invoke_native_jar(
            &args,
            &cancellation,
            Path::new("."),
            &unavailable_cache_homes(),
        )
        .unwrap_err()
        .to_string();
        assert!(invalid.contains("fresh JAR name"), "{invalid}");

        args.output_name = Some("historical-check.jar".to_owned());
        let compile = invoke_native_compile(
            &args,
            &cancellation,
            Path::new("."),
            &unavailable_cache_homes(),
        )
        .unwrap_err()
        .to_string();
        assert!(compile.contains("only supported"), "{compile}");
    }

    #[test]
    fn unknown_dependency_profile_is_rejected_before_effects() {
        let args = CoreProjectCompileArgs {
            project: CoreProjectSelectionArgs {
                repo_root: Some(PathBuf::from("must-not-be-read")),
                projection: "unused".to_owned(),
            },
            dependency_profile: Some("unsupported".to_owned()),
            java_home: Some(PathBuf::from("must-not-be-read")),
            cache_root: None,
            isolated_project_cache: None,
            rebuild_shared_mcp: false,
            output_name: None,
            explain_rebuild: false,
            wait_for_build_lock: false,
        };
        let cancellation = CancellationToken::new();
        for package in [false, true] {
            let result = if package {
                invoke_native_jar(
                    &args,
                    &cancellation,
                    Path::new("."),
                    &unavailable_cache_homes(),
                )
            } else {
                invoke_native_compile(
                    &args,
                    &cancellation,
                    Path::new("."),
                    &unavailable_cache_homes(),
                )
            };
            let error = result.unwrap_err().to_string();
            assert!(error.contains("rust-toolchain"), "{error}");
        }
    }

    #[test]
    fn native_default_java_refuses_a_missing_project_lock_and_preserves_explicit_home() {
        let (temp, project) = fixture();
        let selected = CoreCatalog::load(project.root().unwrap(), temp.path()).unwrap();
        let mut args = CoreProjectCompileArgs {
            project,
            dependency_profile: None,
            java_home: None,
            cache_root: None,
            isolated_project_cache: None,
            rebuild_shared_mcp: false,
            output_name: None,
            explain_rebuild: false,
            wait_for_build_lock: false,
        };
        let error = resolve_native_sdk_home(
            &MinecraftToolchainEnvironment::default(),
            &args,
            &selected,
            17,
            SdkAvailability::InstallIfMissing,
            None,
            temp.path(),
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("synchronize its lock"), "{error}");
        let missing = select_native_sdk(
            NativeSdkEnvironment {
                host: &MinecraftToolchainEnvironment::default(),
                cache_home: None,
                invocation_dir: temp.path(),
            },
            &args,
            &selected,
            17,
            SdkAvailability::InstallIfMissing,
            &CancellationToken::new(),
        )
        .err()
        .expect("an absent generated lock cannot select a pinned SDK");
        assert!(missing.to_string().contains("sfm-toolchain.lock.json"));
        assert!(!selected.repo_root.join("sfm-toolchain-data").exists());

        let jdk = write_fixture_jdk(temp.path());
        args.java_home = Some(jdk.clone());
        assert!(
            resolve_native_sdk_home(
                &MinecraftToolchainEnvironment::default(),
                &args,
                &selected,
                17,
                SdkAvailability::InstallIfMissing,
                None,
                temp.path()
            )
            .unwrap()
            .ends_with("jdk")
        );
        let explicit = select_native_sdk(
            NativeSdkEnvironment {
                host: &MinecraftToolchainEnvironment::default(),
                cache_home: None,
                invocation_dir: temp.path(),
            },
            &args,
            &selected,
            17,
            SdkAvailability::InstallIfMissing,
            &CancellationToken::new(),
        )
        .unwrap();
        assert!(explicit.pinned.is_none());
        assert_eq!(
            dunce::simplified(&explicit.home),
            dunce::simplified(&dunce::canonicalize(jdk).unwrap())
        );
        assert_eq!(
            dunce::simplified(&explicit.cache_root),
            dunce::simplified(&selected.repo_root.join("sfm-toolchain-data"))
        );

        assert_configured_native_cache(temp.path(), &args, &selected);
    }

    fn assert_configured_native_cache(
        root: &Path,
        args: &CoreProjectCompileArgs,
        selected: &CoreCatalog,
    ) {
        let configured = dunce::canonicalize(root).unwrap().join("configured");
        fs::create_dir(&configured).unwrap();
        fs::write(
            configured.join(CACHE_ROOT_MARKER),
            CACHE_ROOT_MARKER_CONTENT,
        )
        .unwrap();
        let cache_home = CacheHome(configured.clone());
        let sdk = select_native_sdk(
            NativeSdkEnvironment {
                host: &MinecraftToolchainEnvironment::default(),
                cache_home: Some(&cache_home),
                invocation_dir: root,
            },
            args,
            selected,
            17,
            SdkAvailability::InstallIfMissing,
            &CancellationToken::new(),
        )
        .unwrap();
        assert_eq!(sdk.cache_root, configured);
        assert!(!configured.join(".sfm-native-cache-root.json").exists());
    }

    fn write_fixture_jdk(root: &Path) -> PathBuf {
        let jdk = root.join("jdk");
        fs::create_dir_all(jdk.join("bin")).unwrap();
        fs::create_dir_all(jdk.join("lib")).unwrap();
        for relative in [
            if cfg!(windows) {
                "bin/java.exe"
            } else {
                "bin/java"
            },
            if cfg!(windows) {
                "bin/javac.exe"
            } else {
                "bin/javac"
            },
            "release",
            "lib/modules",
        ] {
            fs::write(jdk.join(relative), b"fixture").unwrap();
        }
        jdk
    }

    fn fixture() -> (tempfile::TempDir, CoreProjectSelectionArgs) {
        let temp = tempfile::tempdir().unwrap();
        git_fixture::init(temp.path());
        fs::write(
            temp.path().join(".gitignore"),
            "/platform/minecraft/projections/ignored/\n",
        )
        .unwrap();
        let core = temp.path().join(CORE_ROOT);
        fs::create_dir_all(core.join("src/main/java")).unwrap();
        fs::write(
            temp.path()
                .join(CATALOG_PATH),
            r#"{"schema_version":1,"features":{},"projections":{
            "released/nested":{"minecraft_version":"1.19.2","mod_version":"4.34.0","environment":"release","features":[]},
            "ignored/nested":{"minecraft_version":"1.19.2","mod_version":"4.34.0","environment":"dev","features":[]}
        }}"#,
        )
        .unwrap();
        fs::write(core.join("src/main/java/Shared.java"), b"class Shared {}\n").unwrap();
        for (output, bytes) in [
            ("build.gradle", &b"// fixture\n"[..]),
            ("settings.gradle", &b"rootProject.name = 'sfm-1.19.2'\n"[..]),
            (
                "gradle.properties",
                &b"minecraft_version=1.19.2\nmod_version=4.34.0\n"[..],
            ),
            ("gradlew", &b"fixture\n"[..]),
            ("gradlew.bat", &b"fixture\n"[..]),
            ("sfm-toolchain.lock.json", &b"{}\n"[..]),
            (
                "gradle/wrapper/gradle-wrapper.properties",
                &b"distributionUrl=https\\://example.invalid/gradle-7.5-bin.zip\n"[..],
            ),
            ("gradle/wrapper/gradle-wrapper.jar", &b"\x00\xffwrapper"[..]),
        ] {
            let path = core.join(output);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        let args = CoreProjectSelectionArgs {
            repo_root: Some(PathBuf::from(".")),
            projection: "released/nested".to_owned(),
        };
        (temp, args)
    }

    fn invoke(
        args: &CoreProjectSelectionArgs,
        mode: SyncMode,
        root: &Path,
    ) -> Result<CoreProjectReport> {
        project_report(
            args,
            match mode {
                SyncMode::Check => GenerationPolicy::CheckSnapshot,
                other => GenerationPolicy::Requested(other),
            },
            "test",
            &CancellationToken::new(),
            root,
        )
    }

    #[test]
    fn batch_verification_matches_single_project_checks_and_detects_edit_on_next_invocation()
    -> Result<()> {
        let (temp, mut args) = fixture();
        let root = temp.path();
        for key in ["released/nested", "ignored/nested"] {
            args.projection = key.into();
            invoke(&args, SyncMode::Apply, root)?;
        }
        let cancel = CancellationToken::new();
        let catalog = CoreCatalog::load(root, root)?;
        let keys = catalog.catalog.0.keys().cloned().collect::<Vec<_>>();
        let verify = || {
            let snapshot = CatalogProjectMetadata::load(CoreCatalog::load(root, root)?)?;
            verify_selected(&snapshot, &keys, 2, &cancel)
        };
        assert!(verify()?.values().all(Result::is_ok));
        let current = invoke(&args, SyncMode::Check, root)?;
        assert_eq!(current.unchanged.len(), current.artifacts.len());
        assert!(!current.writes_performed);
        let output = root
            .join(&current.project_dir)
            .join("src/main/java/Shared.java");
        let bytes = fs::read(&output)?;
        fs::remove_file(&output)?;
        drop(invoke(&args, SyncMode::Check, root).unwrap_err());
        verify()?[&args.projection].as_ref().unwrap_err();
        fs::write(output, bytes)?;
        fs::write(
            root.join(CORE_ROOT).join("src/main/java/Shared.java"),
            b"class Changed {}",
        )?;
        drop(invoke(&args, SyncMode::Check, root).unwrap_err());
        for result in verify()?.into_values() {
            assert!(
                result
                    .unwrap_err()
                    .to_string()
                    .contains("src/main/java/Shared.java")
            );
        }
        Ok(())
    }

    #[test]
    fn named_dry_run_is_core_owned_and_does_not_write_or_claim_compilation() {
        let (temp, args) = fixture();
        let report = invoke(&args, SyncMode::DryRun, temp.path()).unwrap();
        assert!(!report.writes_performed);
        assert_eq!(report.compilation, GenerationValidationStatus::NotPerformed);
        assert_eq!(
            report.release_compatibility,
            GenerationValidationStatus::NotPerformed
        );
        assert_eq!(
            report.project_dir,
            "platform/minecraft/projections/released/nested"
        );
        assert!(
            report
                .artifacts
                .values()
                .all(|file| authored_input_selector(&file.authored_input).is_ok())
        );
        assert!(!temp.path().join(&report.project_dir).exists());
    }

    #[test]
    fn root_template_omission_is_shared_by_manifest_sync_and_check() {
        let (temp, mut args) = fixture();
        args.projection = "ignored/nested".to_owned();
        let path = "Run-Optional.ps1";
        let core_file = temp.path().join(CORE_ROOT).join(path);
        let enabled = "{% project_file_if targets.forge %}\nWrite-Output 1\n";
        let disabled = "{% project_file_if targets.neoforge %}\nWrite-Output 1\n";
        fs::write(&core_file, enabled).unwrap();
        let first = invoke(&args, SyncMode::Apply, temp.path()).unwrap();
        let project = temp.path().join(first.project_dir);
        let output = project.join(path);
        assert_eq!(fs::read(&output).unwrap(), b"Write-Output 1\n");
        fs::write(project.join("notes.txt"), "keep").unwrap();
        fs::write(&core_file, disabled).unwrap();
        let (_repo, _inventory, selected) = render_selected(
            temp.path(),
            temp.path(),
            &[path.to_owned()],
            slice::from_ref(&args.projection),
            &CancellationToken::new(),
        )
        .unwrap();
        assert!(selected[0].artifacts.is_empty());
        assert!(selected[0].removed.contains(path));
        assert!(output.exists());
        let dry = invoke(&args, SyncMode::DryRun, temp.path()).unwrap();
        assert_eq!(dry.removed, [path]);
        assert!(!dry.writes_performed && output.exists());
        assert!(
            invoke(&args, SyncMode::Check, temp.path())
                .unwrap_err()
                .to_string()
                .contains(path)
        );
        let applied = invoke(&args, SyncMode::Apply, temp.path()).unwrap();
        assert_eq!(applied.removed, [path]);
        assert!(applied.writes_performed && !output.exists());
        invoke(&args, SyncMode::Check, temp.path()).unwrap();
        assert_eq!(fs::read(project.join("notes.txt")).unwrap(), b"keep");
        fs::write(core_file, enabled).unwrap();
        assert_eq!(
            invoke(&args, SyncMode::Apply, temp.path()).unwrap().created,
            [path]
        );
    }

    #[test]
    fn exact_named_sync_check_and_contributor_hydration_preserve_edits() {
        let (temp, args) = fixture();
        let first = invoke(&args, SyncMode::Apply, temp.path()).unwrap();
        assert!(first.writes_performed);
        let project = temp.path().join(&first.project_dir);
        assert!(
            !project
                .join(".sfm-source-projection-manifest.json")
                .exists()
        );
        assert!(
            !invoke(&args, SyncMode::Check, temp.path())
                .unwrap()
                .writes_performed
        );
        let output = project.join("src/main/java/Shared.java");
        let replacement = b"// GENERATED by sfm-propagate-changes; edit the primary source or reconcile this file.\nclass Shared { int contributed; }\n";
        fs::write(&output, replacement).unwrap();
        drop(invoke(&args, SyncMode::Apply, temp.path()).unwrap_err());
        assert_eq!(fs::read(&output).unwrap(), replacement);
        fs::write(
            temp.path()
                .join(CORE_ROOT)
                .join("src/main/java/Shared.java"),
            b"class Shared { int contributed; }\n",
        )
        .unwrap();
        invoke(&args, SyncMode::Apply, temp.path()).unwrap();
        assert_eq!(fs::read(&output).unwrap(), replacement);
        invoke(&args, SyncMode::Check, temp.path()).unwrap();
    }

    #[test]
    fn named_check_rejects_unowned_generated_source_like_native_compile() {
        let (temp, args) = fixture();
        let report = invoke(&args, SyncMode::Apply, temp.path()).unwrap();
        let extra = temp
            .path()
            .join(&report.project_dir)
            .join("src/main/java/Extra.java");
        fs::write(&extra, b"class Extra {}\n").unwrap();
        let error = CoreProjectArgs {
            command: CoreProjectCommand::Check(args),
        }
        .invoke_in(
            &CancellationToken::new(),
            temp.path(),
            &InvocationHomes::new(
                AppHome(temp.path().join("settings")),
                Ok(CacheHome(temp.path().join("cache"))),
            ),
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("missing or extra unowned source inputs"),
            "{error}"
        );
        assert_eq!(fs::read(extra).unwrap(), b"class Extra {}\n");
    }

    #[test]
    fn ignored_development_and_trackable_release_destinations_do_not_collide() {
        let (temp, mut args) = fixture();
        let release = invoke(&args, SyncMode::Apply, temp.path()).unwrap();
        let release_manifest = fs::read(
            temp.path()
                .join(&release.project_dir)
                .join("src/main/java/Shared.java"),
        )
        .unwrap();
        args.projection = "ignored/nested".to_owned();
        let dev = invoke(&args, SyncMode::Apply, temp.path()).unwrap();
        assert_eq!(dev.environment, "dev");
        assert_eq!(
            fs::read(
                temp.path()
                    .join(&release.project_dir)
                    .join("src/main/java/Shared.java")
            )
            .unwrap(),
            release_manifest
        );
        git_fixture::stage_forced(
            temp.path(),
            Path::new("platform/minecraft/projections/ignored/nested/src/main/java/Shared.java"),
        );
        drop(invoke(&args, SyncMode::DryRun, temp.path()).unwrap_err());
    }

    #[test]
    fn obsolete_manifests_and_missing_or_invalid_core_inputs_cannot_supply_fallbacks() {
        let (temp, args) = fixture();
        fs::write(
            temp.path()
                .join("platform/minecraft/source-projection.json"),
            b"not JSON",
        )
        .unwrap();
        invoke(&args, SyncMode::DryRun, temp.path()).unwrap();
        fs::write(
            temp.path().join(CORE_ROOT).join("build.gradle"),
            b"{% unknown %}",
        )
        .unwrap();
        drop(invoke(&args, SyncMode::DryRun, temp.path()).unwrap_err());
        assert!(
            !temp
                .path()
                .join("platform/minecraft/projections/released")
                .exists()
        );
    }

    #[test]
    fn build_run_policy_never_implicitly_syncs_release_sources() {
        let (temp, mut args) = fixture();
        drop(
            project_report(
                &args,
                GenerationPolicy::BuildRun,
                "prepare",
                &CancellationToken::new(),
                temp.path(),
            )
            .unwrap_err(),
        );
        assert!(
            !temp
                .path()
                .join("platform/minecraft/projections/released")
                .exists()
        );
        invoke(&args, SyncMode::Apply, temp.path()).unwrap();
        let release = project_report(
            &args,
            GenerationPolicy::BuildRun,
            "prepare",
            &CancellationToken::new(),
            temp.path(),
        )
        .unwrap();
        assert!(!release.writes_performed);
        let before = fs::read(
            temp.path()
                .join(&release.project_dir)
                .join("src/main/java/Shared.java"),
        )
        .unwrap();
        args.projection = "ignored/nested".to_owned();
        let dev = project_report(
            &args,
            GenerationPolicy::BuildRun,
            "prepare",
            &CancellationToken::new(),
            temp.path(),
        )
        .unwrap();
        assert!(dev.writes_performed);
        assert_eq!(
            fs::read(
                temp.path()
                    .join(&release.project_dir)
                    .join("src/main/java/Shared.java")
            )
            .unwrap(),
            before
        );
    }

    #[test]
    fn invalid_task_or_profile_is_rejected_before_generation_or_jdk_acquisition() {
        for (task, profile) in [("jar --scan", None), ("jar", Some("unsafe profile"))] {
            let temp = tempfile::tempdir().unwrap();
            let args = CoreProjectGradleArgs {
                project: CoreProjectSelectionArgs {
                    repo_root: Some(temp.path().to_path_buf()),
                    projection: "anything".to_owned(),
                },
                java_home: None,
                task: Some(task.to_owned()),
                gradle_profile: profile.map(str::to_owned),
                offline: true,
            };
            let error = invoke_gradle(
                &MinecraftToolchainEnvironment::default(),
                args,
                false,
                &CancellationToken::new(),
                temp.path(),
                &CacheHome(temp.path().join("cache")),
            )
            .unwrap_err();
            assert!(error.to_string().contains("Gradle"));
            assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
        }
    }
}
