// todo(2026-06-16) file very large
use super::ArtifactAuditOptions;
use super::ArtifactId;
use super::ArtifactPurpose;
use super::BuildMode;
use super::BuildOptions;
use super::CompareOptions;
use super::RunKind;
use super::RunOptions;
use super::RunTestAction;
use super::RunTestOptions;
use super::SourceCatalogQuery;
use super::SourceJarPath;
use super::SourceOutputCacheRoot;
use super::SourceOutputLayout;
use super::SourceOutputOptions;
pub(super) use super::artifact_audit_issue_kind::ArtifactAuditIssueKind;
pub(super) use super::artifact_audit_report::ArtifactAuditReport;
pub(super) use super::artifact_audit_severity::ArtifactAuditSeverity;
use super::authenticated_minecraft_inputs;
use super::build_snapshot_receipt::BuildSnapshotReceipt;
use super::hash::ContentHash;
use super::hash::ContentHashAlgorithm;
use super::json_branch_name::JsonBranchName;
use super::json_minecraft_version::JsonMinecraftVersion;
use super::json_path::JsonOptionalPath;
use super::json_path::JsonPath;
pub(super) use super::target_artifact_audit_report::TargetArtifactAuditReport;
use crate::artifact_lock::ArtifactLock;
use crate::branch_selector::BranchSelector;
use crate::branch_targets;
use crate::branch_targets::BranchName;
use crate::branch_targets::MinecraftVersion;
use crate::branch_targets::WorktreeTarget;
use crate::branch_targets::select_required_worktree_targets;
use crate::cancellation::CancellationToken;
use crate::colour::stable_color;
use crate::file_identity;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jdk;
use crate::jdk_artifact_cache;
use crate::paths::AppHome;
use crate::paths::CacheHome;
use crate::paths::CacheHomeRequired;
use crate::source_archive::archive_payload_sha256;
use crate::source_projection;
use crate::source_projection::catalog_owned_project::CatalogOwnedProject;
use crate::source_projection::projection_definitions::CATALOG_PATH;
use crate::terminal_output::stdout_line;
use crate::toolchain_lockfile_schema;
use color_eyre::owo_colors::OwoColorize;
use eyre::Context;
use facet::Facet;
use reqwest::blocking::Client;
use sfm_core::source_excludes::is_excluded_java_source as is_excluded_source;
use sfm_core::source_excludes::read_version_source_excludes as read_source_excludes_for_minecraft_dir;
pub(crate) use sfm_lockfile::ArtifactLockEntry;
pub(crate) use sfm_lockfile::ArtifactLockfile;
pub(crate) use sfm_lockfile::ArtifactSource;
pub(crate) use sfm_lockfile::DependencyLockEntry;
pub(crate) use sfm_lockfile::DependencySource;
pub(crate) use sfm_lockfile::Repository;
pub use sfm_lockfile::SourceBuildProvenance;
pub(crate) use sfm_lockfile::SourceBuildSystem;
pub use sfm_lockfile::SourceGitProvenance;
pub(crate) use sfm_lockfile::WeakArtifactValidation;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::VecDeque;
#[cfg(not(target_os = "linux"))]
use std::convert;
use std::ffi::OsString;
use std::fmt;
use std::fmt::Write as _;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::io;
use std::io::Cursor;
use std::io::Read;
use std::io::Seek;
use std::io::Write;
#[cfg(not(target_os = "linux"))]
use std::marker::PhantomData;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;
use std::path::Prefix;
use std::process::id as process_id;
use std::str::from_utf8;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering as AtomicOrdering;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;
use std::time::Instant;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;
use zip::ZipArchive;
#[path = "consumed_maven_pom.rs"]
mod consumed_maven_pom;
#[path = "fresh_jar_output.rs"]
mod fresh_jar_output;
#[path = "junit_inputs.rs"]
pub mod junit_inputs;
pub use junit_inputs::JunitAuthority;
#[path = "maven_metadata_catalog.rs"]
mod maven_metadata_catalog;
#[path = "maven_metadata_pin.rs"]
mod maven_metadata_pin;
#[path = "maven_metadata_trace.rs"]
mod maven_metadata_trace;
#[path = "maven_pom_dependency.rs"]
mod maven_pom_dependency;
#[path = "maven_pom_model.rs"]
mod maven_pom_model;
#[path = "resolve.rs"]
mod resolve;
#[path = "source_build_output.rs"]
mod source_build_output;
#[path = "xml_node.rs"]
mod xml_node;

use self::resolve::Resolver;
use self::resolve::maven_cache_path_for;

// Runner modules retain the engine target used before the split.
const ENGINE_TRACE_TARGET: &str = module_path!();

const VERSION_MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

// Version metadata and asset indexes can retain the same Minecraft id while
// their authenticated bytes change. Keep both immutable snapshots available.
fn frozen_version_metadata_path(cache: &Path, version: &str, url: &str) -> eyre::Result<PathBuf> {
    let prefix = "https://piston-meta.mojang.com/v1/packages/";
    let suffix = format!("/{version}.json");
    let digest = url
        .strip_prefix(prefix)
        .and_then(|tail| tail.strip_suffix(&suffix))
        .ok_or_else(|| eyre::eyre!("Minecraft version URL is not content addressed"))?;
    eyre::ensure!(
        digest.len() == 40
            && digest
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()),
        "Minecraft version URL has an invalid SHA-1 package identity"
    );
    Ok(cache
        .join("versions")
        .join(version)
        .join("snapshots")
        .join(format!("{digest}.json")))
}

fn frozen_asset_index_name(id: &str, hash: &ContentHash) -> eyre::Result<String> {
    eyre::ensure!(
        hash.algorithm == ContentHashAlgorithm::Sha1,
        "Minecraft asset index requires a SHA-1 pin"
    );
    source_projection::checked_path::validate_relative_path(id)?;
    eyre::ensure!(!id.contains('/'), "asset index id must be one component");
    Ok(format!("{id}-{}", hash.hex()))
}
const NEOFORM_RUNTIME_COORDINATE: &str = "net.neoforged:neoform-runtime:2.0.19:all";
const PROJECT_COMPILE_ANNOTATION_COORDINATES: [(&str, &str); 2] = [
    (
        "project-compile-annotations",
        "org.jetbrains:annotations:24.0.1",
    ),
    (
        "project-compile-jsr305",
        "com.google.code.findbugs:jsr305:3.0.2",
    ),
];
const DOWNLOAD_RETRY_ATTEMPTS: usize = 3;

#[tracing::instrument(
    level = "info",
    skip_all,
    fields(
        selection = ?options.selection,
        mode = ?options.mode,
        refresh = options.refresh,
        explain_rebuild = options.explain_rebuild,
        dry_run = options.dry_run,
        allow_local_artifact_cache = options.allow_local_artifact_cache,
        require_portable_artifacts = options.require_portable_artifacts,
        error_action = %options.error_action,
        parallelism = %options.parallelism,
    )
)]
pub(crate) fn invoke_build(
    options: &BuildOptions,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    eyre::ensure!(
        options.output_name.is_none()
            || matches!(&options.selection, super::BuildSelection::Projection { .. }),
        "--output-name requires one explicitly selected projection"
    );
    if matches!(options.selection, super::BuildSelection::Projection { .. }) {
        return invoke_projection_operation(
            options,
            ProjectionOperation::Build,
            cancellation_token,
        );
    }
    cancellation_token.bail_if_cancelled()?;
    let targets = resolve_build_targets(options)?;
    cancellation_token.bail_if_cancelled()?;
    let target_count = targets.len();
    let TargetExecutionSummary {
        plans,
        failures,
        reports,
    } = execute_build_targets(options, targets, cancellation_token)?;
    cancellation_token.bail_if_cancelled()?;

    write_requested_plan_outputs(&plans, options.plan_json.as_deref())?;
    finish_target_summary(
        build_action_name(options),
        target_count,
        plans.len(),
        &failures,
        &reports,
    )
}

#[tracing::instrument(
    level = "info",
    skip_all,
    fields(
        selection = ?options.selection,
        kind = kind.command_name(),
        refresh = options.refresh,
        explain_rebuild = options.explain_rebuild,
        dry_run = options.dry_run,
        allow_local_artifact_cache = options.allow_local_artifact_cache,
        require_portable_artifacts = options.require_portable_artifacts,
        error_action = %options.error_action,
        parallelism = %options.parallelism,
    )
)]
pub(crate) fn invoke_run(
    options: &BuildOptions,
    kind: RunKind,
    run_options: &RunOptions,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    if matches!(options.selection, super::BuildSelection::Projection { .. }) {
        return invoke_projection_operation(
            options,
            ProjectionOperation::Run(kind, run_options),
            cancellation_token,
        );
    }
    cancellation_token.bail_if_cancelled()?;
    let targets = resolve_build_targets(options)?;
    cancellation_token.bail_if_cancelled()?;
    let target_count = targets.len();
    let TargetExecutionSummary {
        plans,
        failures,
        reports,
    } = execute_run_targets(options, kind, run_options, targets, cancellation_token)?;
    cancellation_token.bail_if_cancelled()?;

    write_requested_plan_outputs(&plans, options.plan_json.as_deref())?;
    finish_target_summary(
        kind.command_name(),
        target_count,
        plans.len(),
        &failures,
        &reports,
    )
}

/// # Errors
///
/// Returns an error when the requested source catalog cannot be resolved or queried.
pub(crate) fn invoke_source_catalog(
    options: &BuildOptions,
    query: &SourceCatalogQuery,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    if matches!(options.selection, super::BuildSelection::Projection { .. }) {
        return invoke_projection_operation(
            options,
            ProjectionOperation::Catalog(query),
            cancellation_token,
        );
    }
    cancellation_token.bail_if_cancelled()?;
    let targets = resolve_build_targets(options)?;
    cancellation_token.bail_if_cancelled()?;
    for target in targets {
        cancellation_token.bail_if_cancelled()?;
        print_static_java_catalog_for_target(&target, query)?;
    }
    Ok(())
}

/// # Errors
///
/// Returns an error when a generated project root or its static catalog cannot be read.
pub(crate) fn invoke_project_source_catalog(
    project_root: &Path,
    query: &SourceCatalogQuery,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    cancellation_token.bail_if_cancelled()?;
    print_static_java_catalog_for_project(project_root, query)
}

#[tracing::instrument(
    level = "info",
    skip_all,
    fields(
        selection = ?options.selection,
        action = ?test_options.action,
        filter = test_options.filter.as_deref().unwrap_or(""),
        no_capture = test_options.no_capture,
        refresh = options.refresh,
        explain_rebuild = options.explain_rebuild,
        dry_run = options.dry_run,
        allow_local_artifact_cache = options.allow_local_artifact_cache,
        require_portable_artifacts = options.require_portable_artifacts,
        error_action = %options.error_action,
        parallelism = %options.parallelism,
    )
)]
pub(crate) fn invoke_run_test(
    options: &BuildOptions,
    test_options: &RunTestOptions,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    if matches!(options.selection, super::BuildSelection::Projection { .. }) {
        let mut admitted = test_options.clone();
        admitted.authority = junit_inputs::enforce_selected(options, cancellation_token)?;
        return invoke_projection_operation(
            options,
            ProjectionOperation::Test(&admitted),
            cancellation_token,
        );
    }
    cancellation_token.bail_if_cancelled()?;
    let targets = resolve_build_targets(options)?;
    cancellation_token.bail_if_cancelled()?;
    let target_count = targets.len();
    let TargetExecutionSummary {
        plans,
        failures,
        reports,
    } = execute_run_test_targets(options, test_options, targets, cancellation_token)?;
    cancellation_token.bail_if_cancelled()?;

    write_requested_plan_outputs(&plans, options.plan_json.as_deref())?;
    let action_name = match test_options.action {
        RunTestAction::Run => RunKind::Test.command_name(),
        RunTestAction::List => "runTest list",
        RunTestAction::Compile => "runCompile",
    };
    finish_target_summary(action_name, target_count, plans.len(), &failures, &reports)
}

#[tracing::instrument(
    level = "info",
    skip_all,
    fields(
        selection = ?options.build.selection,
        layout = %options.layout,
        refresh = options.build.refresh,
        explain_rebuild = options.build.explain_rebuild,
        allow_local_artifact_cache = options.build.allow_local_artifact_cache,
        require_portable_artifacts = options.build.require_portable_artifacts,
        error_action = %options.build.error_action,
        parallelism = %options.build.parallelism,
    )
)]
pub(crate) fn invoke_source_outputs(
    options: &SourceOutputOptions,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    if options.build.dry_run {
        eyre::bail!(
            "dependency source acquire does not support --dry-run because it must materialize outputs"
        );
    }
    if matches!(
        options.build.selection,
        super::BuildSelection::Projection { .. }
    ) {
        return invoke_projection_operation(
            &options.build,
            ProjectionOperation::SourceOutputs(options.layout),
            cancellation_token,
        );
    }

    cancellation_token.bail_if_cancelled()?;
    let targets = resolve_build_targets(&options.build)?;
    cancellation_token.bail_if_cancelled()?;
    let target_count = targets.len();
    let TargetExecutionSummary {
        plans,
        failures,
        reports,
    } = execute_source_output_targets(&options.build, targets, cancellation_token)?;
    cancellation_token.bail_if_cancelled()?;

    write_requested_plan_outputs(&plans, options.build.plan_json.as_deref())?;
    write_source_outputs(&plans, options.layout)?;
    finish_target_summary(
        "dependency source acquire",
        target_count,
        plans.len(),
        &failures,
        &reports,
    )
}

pub(crate) fn invoke_catalog_platform_source_output(
    options: &BuildOptions,
    tree: &Path,
    expected_sha256: &str,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    eyre::ensure!(
        matches!(options.selection, super::BuildSelection::Projection { .. })
            && matches!(options.mode, BuildMode::Build)
            && !options.dry_run,
        "catalog platform source publication requires one built projection"
    );
    invoke_projection_operation(
        options,
        ProjectionOperation::CatalogPlatformSources(tree, expected_sha256),
        cancellation_token,
    )
}

fn execute_build_targets(
    options: &BuildOptions,
    targets: Vec<WorktreeTarget>,
    cancellation_token: &CancellationToken,
) -> eyre::Result<TargetExecutionSummary> {
    execute_targets(
        options,
        targets,
        "sfm_jar_build_target",
        cancellation_token,
        |options, target, cancellation_token| {
            let _target_span = tracing::info_span!(
                "sfm_jar_build_target",
                branch = %target.branch,
                worktree = %target.worktree_path.display(),
            )
            .entered();
            execute_build_target(options, target, cancellation_token)
        },
    )
}

fn execute_run_targets(
    options: &BuildOptions,
    kind: RunKind,
    run_options: &RunOptions,
    targets: Vec<WorktreeTarget>,
    cancellation_token: &CancellationToken,
) -> eyre::Result<TargetExecutionSummary> {
    execute_targets(
        options,
        targets,
        "sfm_run_target",
        cancellation_token,
        |options, target, cancellation_token| {
            let _target_span = tracing::info_span!(
                "sfm_run_target",
                branch = %target.branch,
                worktree = %target.worktree_path.display(),
                kind = kind.command_name(),
            )
            .entered();
            if matches!(kind, RunKind::GameTestPreview)
                && let Some(selection) = run_options.game_puppet_filter.as_deref()
            {
                validate_static_puppet_selection_for_target(target, selection)?;
            }
            execute_run_target(options, kind, run_options, target, cancellation_token)
        },
    )
}

fn execute_run_test_targets(
    options: &BuildOptions,
    test_options: &RunTestOptions,
    targets: Vec<WorktreeTarget>,
    cancellation_token: &CancellationToken,
) -> eyre::Result<TargetExecutionSummary> {
    execute_targets(
        options,
        targets,
        "sfm_run_test_target",
        cancellation_token,
        |options, target, cancellation_token| {
            let _target_span = tracing::info_span!(
                "sfm_run_test_target",
                branch = %target.branch,
                worktree = %target.worktree_path.display(),
            )
            .entered();
            execute_run_test_target(options, test_options, target, cancellation_token)
        },
    )
}

fn execute_source_output_targets(
    options: &BuildOptions,
    targets: Vec<WorktreeTarget>,
    cancellation_token: &CancellationToken,
) -> eyre::Result<TargetExecutionSummary> {
    execute_targets(
        options,
        targets,
        "sfm_source_output_target",
        cancellation_token,
        |options, target, cancellation_token| {
            let _target_span = tracing::info_span!(
                "sfm_source_output_target",
                branch = %target.branch,
                worktree = %target.worktree_path.display(),
            )
            .entered();
            execute_source_output_target(options, target, cancellation_token)
        },
    )
}

fn execute_targets(
    options: &BuildOptions,
    targets: Vec<WorktreeTarget>,
    action: &'static str,
    cancellation_token: &CancellationToken,
    execute: impl Fn(&BuildOptions, &WorktreeTarget, &CancellationToken) -> eyre::Result<BuildPlan>
    + Send
    + Sync,
) -> eyre::Result<TargetExecutionSummary> {
    let Some(limit) = options.parallelism.limit() else {
        return execute_targets_sequential(options, targets, cancellation_token, execute);
    };
    execute_targets_parallel(options, targets, action, limit, cancellation_token, execute)
}

fn execute_targets_sequential(
    options: &BuildOptions,
    targets: Vec<WorktreeTarget>,
    cancellation_token: &CancellationToken,
    execute: impl Fn(&BuildOptions, &WorktreeTarget, &CancellationToken) -> eyre::Result<BuildPlan>,
) -> eyre::Result<TargetExecutionSummary> {
    let mut plans = Vec::new();
    let mut failures = Vec::new();
    let mut reports = Vec::new();

    for target in targets {
        cancellation_token.bail_if_cancelled()?;
        let started_at = SystemTime::now();
        let started = Instant::now();
        let result = execute(options, &target, cancellation_token);
        let report =
            TargetExecutionReport::from_result(&target, started_at, started.elapsed(), &result);
        reports.push(report);
        match result {
            Ok(plan) => plans.push(plan),
            Err(error) if error.downcast_ref::<CacheHomeRequired>().is_some() => {
                return Err(error);
            }
            Err(error) => {
                tracing::error!(error = %error, "target_failed");
                failures.push(TargetFailure::new(&target, &error));
                if !options.error_action.should_continue() {
                    break;
                }
            }
        }
        cancellation_token.bail_if_cancelled()?;
    }
    cancellation_token.bail_if_cancelled()?;

    Ok(TargetExecutionSummary {
        plans,
        failures,
        reports,
    })
}

fn execute_targets_parallel(
    options: &BuildOptions,
    targets: Vec<WorktreeTarget>,
    action: &'static str,
    limit: usize,
    cancellation_token: &CancellationToken,
    execute: impl Fn(&BuildOptions, &WorktreeTarget, &CancellationToken) -> eyre::Result<BuildPlan>
    + Send
    + Sync,
) -> eyre::Result<TargetExecutionSummary> {
    execute_targets_parallel_with_cancellation(
        options,
        targets,
        action,
        limit,
        execute,
        cancellation_token,
    )
}

fn execute_targets_parallel_with_cancellation(
    options: &BuildOptions,
    targets: Vec<WorktreeTarget>,
    action: &'static str,
    limit: usize,
    execute: impl Fn(&BuildOptions, &WorktreeTarget, &CancellationToken) -> eyre::Result<BuildPlan>
    + Send
    + Sync,
    cancellation_token: &CancellationToken,
) -> eyre::Result<TargetExecutionSummary> {
    if targets.is_empty() {
        return Ok(TargetExecutionSummary::default());
    }

    let target_count = targets.len();
    let worker_count = limit.min(target_count);
    tracing::info!(
        action,
        worker_count,
        target_count,
        error_action = %options.error_action,
        "parallel target execution starting"
    );

    let queue = Arc::new(Mutex::new(
        targets.into_iter().enumerate().collect::<VecDeque<_>>(),
    ));
    let stop_starting = Arc::new(AtomicBool::new(false));
    let (sender, receiver) = mpsc::channel::<TargetExecutionResult>();

    thread::scope(|scope| {
        let mut workers = Vec::with_capacity(worker_count);
        for worker_index in 0..worker_count {
            let queue = Arc::clone(&queue);
            let stop_starting = Arc::clone(&stop_starting);
            let sender = sender.clone();
            let execute = &execute;
            let cancellation_token = cancellation_token.clone();
            workers.push(scope.spawn(move || -> eyre::Result<()> {
                loop {
                    if stop_starting.load(AtomicOrdering::Acquire)
                        || cancellation_token.is_cancelled()
                    {
                        break;
                    }
                    let target = {
                        let mut queue = queue.lock().map_err(|_poisoned| {
                            eyre::eyre!("Target execution queue was poisoned")
                        })?;
                        queue.pop_front()
                    };
                    let Some((target_index, target)) = target else {
                        break;
                    };

                    let _worker_span = tracing::info_span!(
                        "sfm_parallel_worker",
                        worker = worker_index,
                        branch = %target.branch,
                        worktree = %target.worktree_path.display(),
                    )
                    .entered();
                    let started_at = SystemTime::now();
                    let started = Instant::now();
                    let result = execute(options, &target, &cancellation_token);
                    let report = TargetExecutionReport::from_result(
                        &target,
                        started_at,
                        started.elapsed(),
                        &result,
                    );
                    let failed = result.is_err();
                    if failed && !options.error_action.should_continue() {
                        stop_starting.store(true, AtomicOrdering::Release);
                    }
                    if sender
                        .send(TargetExecutionResult {
                            target_index,
                            target,
                            report,
                            result,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
                Ok(())
            }));
        }
        drop(sender);

        let mut results = receiver.into_iter().collect::<Vec<_>>();
        for worker in workers {
            worker
                .join()
                .map_err(|_panic| eyre::eyre!("Target execution worker panicked"))??;
        }
        results.sort_by_key(|result| result.target_index);

        cancellation_token.bail_if_cancelled()?;
        collect_target_execution_results(results)
    })
}

fn collect_target_execution_results(
    results: Vec<TargetExecutionResult>,
) -> eyre::Result<TargetExecutionSummary> {
    let mut plans = Vec::new();
    let mut failures = Vec::new();
    let mut reports = Vec::new();
    for result in results {
        reports.push(result.report);
        match result.result {
            Ok(plan) => plans.push(plan),
            Err(error) if error.downcast_ref::<CacheHomeRequired>().is_some() => {
                return Err(error);
            }
            Err(error) => {
                tracing::error!(
                    branch = %result.target.branch,
                    error = %error,
                    "target_failed"
                );
                failures.push(TargetFailure::new(&result.target, &error));
            }
        }
    }
    Ok(TargetExecutionSummary {
        plans,
        failures,
        reports,
    })
}

fn execute_build_target(
    options: &BuildOptions,
    target: &WorktreeTarget,
    cancellation_token: &CancellationToken,
) -> eyre::Result<BuildPlan> {
    cancellation_token.bail_if_cancelled()?;
    let plan = create_plan_for_target(options, target, cancellation_token)?;
    cancellation_token.bail_if_cancelled()?;
    write_last_plan_output(&plan)?;
    print_plan_summary(&plan);
    cancellation_token.bail_if_cancelled()?;

    match options.mode {
        BuildMode::Plan => write_artifact_lockfile(&plan)?,
        BuildMode::Build if options.dry_run => {
            tracing::info!(
                "Jar build dry-run: resolved plan and lockfile; skipped build execution."
            );
            tracing::info!("jar_build_dry_run_skip_execution");
            write_artifact_lockfile(&plan)?;
        }
        BuildMode::Build => {
            let _build_cache_lock = acquire_build_cache_lock(options, &plan, "jar build")?;
            execute_build(
                &plan,
                options.explain_rebuild,
                BuildTarget::Jar,
                cancellation_token,
            )?;
            cancellation_token.bail_if_cancelled()?;
            write_artifact_lockfile(&plan)?;
        }
    }

    Ok(plan)
}

fn execute_run_target(
    options: &BuildOptions,
    kind: RunKind,
    run_options: &RunOptions,
    target: &WorktreeTarget,
    cancellation_token: &CancellationToken,
) -> eyre::Result<BuildPlan> {
    cancellation_token.bail_if_cancelled()?;
    let plan = create_plan_for_target(options, target, cancellation_token)?;
    execute_prepared_run_target(options, kind, run_options, plan, cancellation_token)
}

fn execute_prepared_run_target(
    options: &BuildOptions,
    kind: RunKind,
    run_options: &RunOptions,
    plan: BuildPlan,
    cancellation_token: &CancellationToken,
) -> eyre::Result<BuildPlan> {
    if run_options.client_hotswap_port.is_some() {
        jdk::ensure_hotswap_runtime(&plan.java.version_output)?;
    }
    cancellation_token.bail_if_cancelled()?;
    write_last_plan_output(&plan)?;
    print_plan_summary(&plan);
    if options.dry_run || matches!(options.mode, BuildMode::Plan) {
        tracing::info!(
            kind = kind.command_name(),
            "Run plan prepared; compilation, success publication and runtime allocation were skipped"
        );
        return Ok(plan);
    }
    cancellation_token.bail_if_cancelled()?;
    let mut build_cache_lock = Some(acquire_build_cache_lock(
        options,
        &plan,
        kind.command_name(),
    )?);
    execute_build(
        &plan,
        options.explain_rebuild,
        BuildTarget::Run,
        cancellation_token,
    )?;
    cancellation_token.bail_if_cancelled()?;
    write_artifact_lockfile(&plan)?;
    cancellation_token.bail_if_cancelled()?;
    let snapshot = publish_run_snapshot(&plan, cancellation_token)?;
    if run_options.game_test_bisect.is_some() {
        execute_game_test_bisect(
            &ExecutionContext::new(&plan, cancellation_token.clone())?,
            &snapshot,
            kind,
            run_options,
            options.dry_run,
            &mut build_cache_lock,
        )?;
    } else {
        let _owned_log = execute_run(
            &plan,
            &snapshot,
            kind,
            run_options,
            options.dry_run,
            cancellation_token,
            &mut build_cache_lock,
        )?;
    }
    Ok(plan)
}

fn releases_build_cache_lock_before_launch(kind: RunKind, _run_options: &RunOptions) -> bool {
    !matches!(kind, RunKind::Test)
}

fn recheck_run_snapshot_source(plan: &BuildPlan) -> eyre::Result<()> {
    plan.recheck_named_inputs()
}

fn publish_run_snapshot(
    plan: &BuildPlan,
    cancellation: &CancellationToken,
) -> eyre::Result<BuildSnapshotReceipt> {
    cancellation.bail_if_cancelled()?;
    super::nfrt_preparation_phase::NfrtPreparationPhase::run(
        "snapshot.final_source_check",
        || recheck_run_snapshot_source(plan),
    )?;
    super::nfrt_preparation_phase::NfrtPreparationPhase::run("snapshot.final_sdk_check", || {
        plan.recheck_named_sdk()
    })?;
    let java = jdk::ResolvedJava {
        executable: plan.java.executable.clone(),
        home: plan.java.home.clone(),
        version_output: plan.java.version_output.clone(),
        major_version: plan.java.major_version,
        selection: plan.java.selection.clone(),
        pin_url: plan.java.pin_url.clone(),
        pin_sha512: plan.java.pin_sha512.clone(),
    };
    // Reuse the existing locked dependency/loader values; compare their
    // canonical bytes directly rather than adding a presentation-only digest.
    let runtime_contract = facet_json::to_string(&(
        plan.minecraft_version.as_str(),
        &plan.loader_toolchain,
        &plan.dependencies,
        &plan.properties,
    ))?;
    let (_source_ancestry, snapshot_cache_dir) = if let Some(root) = &plan.derived_cache_root
        && plan.cache_dir.starts_with(root)
    {
        let owner = plan
            .cache_owner
            .as_ref()
            .filter(|owner| owner.path() == root)
            .ok_or_else(|| eyre::eyre!("shared compiler source lost its guarded cache root"))?;
        eyre::ensure!(
            !super::build_snapshot_receipt::checked_descendant(root, &plan.cache_dir)?
                .as_os_str()
                .is_empty(),
            "shared compiler source is outside its guarded cache root"
        );
        let source = plan.cache_dir.join("project");
        let ancestry = owner.guard_artifact_parent(&source, cancellation)?;
        eyre::ensure!(
            !ancestry.is_empty(),
            "shared compiler source has no retained ancestry"
        );
        let destination = plan.minecraft_dir.join("build/sfm-runtime-native");
        super::build_snapshot_receipt::ensure_owned_directory(&plan.minecraft_dir, &destination)?;
        (ancestry, destination)
    } else {
        (Vec::new(), plan.cache_dir.clone())
    };
    let snapshot = BuildSnapshotReceipt::publish_from_source_cache_cancellable(
        super::build_snapshot_receipt::BuildSnapshotPublicationRequest {
            minecraft_dir: &plan.minecraft_dir,
            cache_dir: &snapshot_cache_dir,
            source_cache_dir: &plan.cache_dir,
            minecraft_version: plan.minecraft_version.as_str(),
            java: &java,
            project_dir: &plan.cache_dir.join("project"),
            identities: (&plan.java.cache_identity(), &runtime_contract),
        },
        cancellation,
    )?;
    tracing::info!(receipt = %snapshot.receipt_path().display(),
        "Successful runtime compile snapshot; applying it to a live game requires explicit run hotswap");
    Ok(snapshot)
}

fn execute_run_test_target(
    options: &BuildOptions,
    test_options: &RunTestOptions,
    target: &WorktreeTarget,
    cancellation_token: &CancellationToken,
) -> eyre::Result<BuildPlan> {
    cancellation_token.bail_if_cancelled()?;
    let plan = create_plan_for_target(options, target, cancellation_token)?;
    cancellation_token.bail_if_cancelled()?;
    write_last_plan_output(&plan)?;
    print_plan_summary(&plan);
    cancellation_token.bail_if_cancelled()?;
    let _build_cache_lock = acquire_build_cache_lock(options, &plan, "run compile/test")?;
    execute_build(
        &plan,
        options.explain_rebuild,
        BuildTarget::Run,
        cancellation_token,
    )?;
    cancellation_token.bail_if_cancelled()?;
    write_artifact_lockfile(&plan)?;
    cancellation_token.bail_if_cancelled()?;
    execute_junit_tests(&plan, options.dry_run, test_options, cancellation_token)?;
    if !options.dry_run {
        publish_run_snapshot(&plan, cancellation_token)?;
    }
    Ok(plan)
}

fn execute_source_output_target(
    options: &BuildOptions,
    target: &WorktreeTarget,
    cancellation_token: &CancellationToken,
) -> eyre::Result<BuildPlan> {
    cancellation_token.bail_if_cancelled()?;
    let plan = create_plan_for_target(options, target, cancellation_token)?;
    cancellation_token.bail_if_cancelled()?;
    write_last_plan_output(&plan)?;
    print_plan_summary(&plan);
    cancellation_token.bail_if_cancelled()?;
    let _build_cache_lock = acquire_build_cache_lock(options, &plan, "source output")?;
    execute_build(
        &plan,
        options.explain_rebuild,
        BuildTarget::SourceOutputs,
        cancellation_token,
    )?;
    cancellation_token.bail_if_cancelled()?;
    write_artifact_lockfile(&plan)?;
    Ok(plan)
}

fn build_action_name(options: &BuildOptions) -> &'static str {
    match options.mode {
        BuildMode::Plan => "jar plan",
        BuildMode::Build => "jar build",
    }
}

fn acquire_build_cache_lock(
    options: &BuildOptions,
    plan: &BuildPlan,
    operation: &str,
) -> eyre::Result<ArtifactLock> {
    let lock_path = build_cache_lock_path(plan);
    let artifact = format!("{} build cache for {operation}", plan.target_label());
    if options.wait_for_build_lock {
        return ArtifactLock::acquire(&lock_path, artifact);
    }
    ArtifactLock::try_acquire(&lock_path, artifact)?.ok_or_else(|| {
        eyre::eyre!(
            "SFM build cache for branch {} is already locked by another sfm process.\n\
             Worktree: {}\n\
             Cache: {}\n\
             Lock: {}\n\
             Another compile/check is preparing mutable outputs for this cache.\n\
             Live games own separate snapshots and runtime slots; rerun with `--wait-for-build-lock` to wait for the producer.",
            plan.target_label(),
            plan.repository_root().display(),
            plan.cache_dir.display(),
            lock_path.display()
        )
    })
}

fn build_cache_lock_path(plan: &BuildPlan) -> PathBuf {
    plan.cache_dir.join(".locks").join("build-cache.lock")
}

fn finish_target_summary(
    action_name: &str,
    total: usize,
    succeeded: usize,
    failures: &[TargetFailure],
    reports: &[TargetExecutionReport],
) -> eyre::Result<()> {
    if total > 1 || !failures.is_empty() {
        tracing::info!(
            "{action_name} target summary: {succeeded}/{total} succeeded, {} failed.",
            failures.len()
        );
    }
    emit_target_report_matrix(action_name, reports);

    if failures.is_empty() {
        return Ok(());
    }

    tracing::info!("{}", target_report_separator());
    for failure in failures {
        tracing::info!(
            "Failed target {} ({}): {}",
            format_branch_name(&failure.branch),
            failure.worktree_path.display(),
            failure.error
        );
    }

    eyre::bail!(
        "{action_name} failed for {} of {total} target(s).",
        failures.len()
    );
}

fn emit_target_report_matrix(action_name: &str, reports: &[TargetExecutionReport]) {
    if reports.is_empty() {
        return;
    }

    let branch_width = reports
        .iter()
        .map(|report| report.branch.to_string().len())
        .max()
        .unwrap_or("branch".len())
        .max("branch".len());
    tracing::info!("{action_name} target report:");
    tracing::info!("{}", format_report_header(branch_width));
    for report in reports {
        let failed = report.bail_message.is_some();
        let duration = format_report_duration(report.duration);
        let message = report
            .bail_message
            .as_deref()
            .map_or_default(report_message);
        tracing::info!(
            "{}",
            format!(
                "{}  {}  {}  {}  {}  {}",
                format_branch_cell(&report.branch, branch_width),
                format_status_cell(failed),
                format!("{duration:>9}"),
                format_warning_count_cell(report.warning_count),
                format_error_count_cell(report.error_count),
                format_report_message_cell(&message, failed),
            )
        );
    }
}

fn format_report_header(branch_width: usize) -> String {
    format!(
        "{}  {}  {}  {}  {}  {}",
        format!("{:<branch_width$}", "branch", branch_width = branch_width).dimmed(),
        format!("{:<6}", "status").dimmed(),
        format!("{:>9}", "time").dimmed(),
        format!("{:>8}", "warnings").dimmed(),
        format!("{:>6}", "errors").dimmed(),
        "message".dimmed(),
    )
}

fn format_branch_name(branch: &BranchName) -> String {
    let branch = branch.to_string();
    branch.color(stable_color(&branch)).bold().to_string()
}

fn format_branch_cell(branch: &BranchName, width: usize) -> String {
    let branch = branch.to_string();
    format!("{branch:<width$}")
        .color(stable_color(&branch))
        .bold()
        .to_string()
}

fn format_status_cell(failed: bool) -> String {
    if failed {
        format!("{:<6}", "failed").red().bold().to_string()
    } else {
        format!("{:<6}", "ok").green().bold().to_string()
    }
}

fn format_warning_count_cell(count: usize) -> String {
    let text = format!("{count:>8}");
    if count == 0 {
        text.dimmed().to_string()
    } else {
        text.yellow().bold().to_string()
    }
}

fn format_error_count_cell(count: usize) -> String {
    let text = format!("{count:>6}");
    if count == 0 {
        text.dimmed().to_string()
    } else {
        text.red().bold().to_string()
    }
}

fn format_report_message_cell(message: &str, failed: bool) -> String {
    if failed {
        message.red().to_string()
    } else if message.is_empty() {
        message.dimmed().to_string()
    } else {
        message.to_string()
    }
}

fn target_report_separator() -> String {
    "-".repeat(96).dimmed().to_string()
}

fn format_report_duration(duration: Duration) -> String {
    let millis = duration.as_millis();
    if millis < 1_000 {
        return format!("{millis}ms");
    }
    if millis < 60_000 {
        let tenths = (millis + 50) / 100;
        return format!("{}.{:01}s", tenths / 10, tenths % 10);
    }
    let seconds = millis / 1_000;
    format!("{}m{:02}s", seconds / 60, seconds % 60)
}

fn report_message(message: &str) -> String {
    const MESSAGE_LIMIT: usize = 180;
    let joined = message
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" | ");
    if joined.chars().count() <= MESSAGE_LIMIT {
        return joined;
    }
    let mut truncated = joined
        .chars()
        .take(MESSAGE_LIMIT.saturating_sub(3))
        .collect::<String>();
    truncated.push_str("...");
    truncated
}

fn target_diagnostics(
    target: &WorktreeTarget,
    plan: Option<&BuildPlan>,
    started_at: SystemTime,
) -> TargetDiagnosticCounts {
    let cache_dir = plan.map_or_else(
        || target_toolchain_cache_dir(target),
        |plan| plan.cache_dir.clone(),
    );
    let mut diagnostics = scan_target_diagnostic_logs(&cache_dir, started_at);
    if let Some(plan) = plan {
        diagnostics.warnings += plan.warnings.len();
    }
    diagnostics
}

fn target_toolchain_cache_dir(target: &WorktreeTarget) -> PathBuf {
    target
        .worktree_path
        .join("platform")
        .join("minecraft")
        .join("build")
        .join("sfm-toolchain")
}

fn scan_target_diagnostic_logs(cache_dir: &Path, started_at: SystemTime) -> TargetDiagnosticCounts {
    let mut diagnostics = TargetDiagnosticCounts::default();
    let files = match collect_files_under(cache_dir) {
        Ok(files) => files,
        Err(error) => {
            tracing::debug!(
                cache = %cache_dir.display(),
                error = %error,
                "failed to scan target diagnostic logs"
            );
            return diagnostics;
        }
    };

    for path in files {
        if !is_report_diagnostic_log(&path) || !was_modified_for_target_report(&path, started_at) {
            continue;
        }
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                tracing::debug!(
                    path = %path.display(),
                    error = %error,
                    "failed to read target diagnostic log"
                );
                continue;
            }
        };
        let content = String::from_utf8_lossy(&bytes);
        diagnostics.add(diagnostic_counts_from_log_text(&content));
    }

    diagnostics
}

fn is_report_diagnostic_log(path: &Path) -> bool {
    if path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("console.log"))
    {
        return true;
    }
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("log"))
}

fn was_modified_for_target_report(path: &Path, started_at: SystemTime) -> bool {
    let threshold = started_at
        .checked_sub(Duration::from_secs(2))
        .unwrap_or(started_at);
    let Ok(metadata) = fs::metadata(path) else {
        return true;
    };
    let Ok(modified) = metadata.modified() else {
        return true;
    };
    modified >= threshold
}

fn diagnostic_counts_from_log_text(content: &str) -> TargetDiagnosticCounts {
    let mut summary_counts = TargetDiagnosticCounts::default();
    let mut fallback_counts = TargetDiagnosticCounts::default();
    let mut has_warning_summary = false;
    let mut has_error_summary = false;

    for line in content.lines() {
        if let Some(count) = parse_diagnostic_summary(line, "warning", "warnings") {
            summary_counts.warnings += count;
            has_warning_summary = true;
        }
        if let Some(count) = parse_diagnostic_summary(line, "error", "errors") {
            summary_counts.errors += count;
            has_error_summary = true;
        }
        if line_looks_like_warning(line) {
            fallback_counts.warnings += 1;
        }
        if line_looks_like_error(line) {
            fallback_counts.errors += 1;
        }
    }

    TargetDiagnosticCounts {
        warnings: if has_warning_summary {
            summary_counts.warnings
        } else {
            fallback_counts.warnings
        },
        errors: if has_error_summary {
            summary_counts.errors
        } else {
            fallback_counts.errors
        },
    }
}

fn parse_diagnostic_summary(line: &str, singular: &str, plural: &str) -> Option<usize> {
    let mut previous_count = None;
    for token in line.split_whitespace() {
        let token = token.trim_matches(|ch: char| !ch.is_ascii_alphanumeric());
        if token.is_empty() {
            previous_count = None;
            continue;
        }
        if let Some(count) = parse_count_token(token) {
            previous_count = Some(count);
            continue;
        }
        let label = token.to_ascii_lowercase();
        if (label == singular || label == plural) && previous_count.is_some() {
            return previous_count;
        }
        previous_count = None;
    }
    None
}

fn parse_count_token(token: &str) -> Option<usize> {
    token
        .chars()
        .all(|ch| ch.is_ascii_digit())
        .then(|| token.parse().ok())
        .flatten()
}

fn line_looks_like_warning(line: &str) -> bool {
    let line = line.to_ascii_lowercase();
    line.contains("warning:") || line.contains("[warning]") || line.contains(" warn ")
}

fn line_looks_like_error(line: &str) -> bool {
    let line = line.to_ascii_lowercase();
    line.contains("error:") || line.contains("[error]") || line.contains(" error ")
}

#[tracing::instrument(
    level = "info",
    skip_all,
    fields(
        branch = %options.branch,
        strict_manifest = options.strict_manifest,
        error_action = %options.error_action,
        parallelism = %options.parallelism,
    )
)]
pub(crate) fn invoke_compare(
    options: &CompareOptions,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    cancellation_token.bail_if_cancelled()?;
    let targets = select_required_worktree_targets(&options.branch, &options.app_home)?;
    cancellation_token.bail_if_cancelled()?;
    if targets.len() == 1 {
        return invoke_single_target_compare(options, &targets[0], cancellation_token);
    }

    if options.gradle_jar.is_some() || options.rust_jar.is_some() {
        eyre::bail!(
            "--gradle-jar and --rust-jar overrides can only be used when --branch selects one target."
        );
    }

    let total = targets.len();
    let CompareExecutionSummary { reports, failures } =
        execute_compare_targets(options, targets, cancellation_token)?;
    cancellation_token.bail_if_cancelled()?;
    write_compare_reports(&reports, options.report_json.as_deref())?;
    finish_compare_summary(total, &reports, &failures)
}

fn execute_compare_targets(
    options: &CompareOptions,
    targets: Vec<WorktreeTarget>,
    cancellation_token: &CancellationToken,
) -> eyre::Result<CompareExecutionSummary> {
    let Some(limit) = options.parallelism.limit() else {
        return execute_compare_targets_sequential(options, targets, cancellation_token);
    };
    execute_compare_targets_parallel(options, targets, limit, cancellation_token)
}

fn execute_compare_targets_sequential(
    options: &CompareOptions,
    targets: Vec<WorktreeTarget>,
    cancellation_token: &CancellationToken,
) -> eyre::Result<CompareExecutionSummary> {
    let mut reports = Vec::new();
    let mut failures = Vec::new();
    for target in targets {
        cancellation_token.bail_if_cancelled()?;
        let _target_span = tracing::info_span!(
            "sfm_jar_compare_target",
            branch = %target.branch,
            worktree = %target.worktree_path.display(),
        )
        .entered();
        record_compare_result(
            &target,
            compare_target(options, &target),
            &mut reports,
            &mut failures,
        );
        cancellation_token.bail_if_cancelled()?;

        if !failures.is_empty() && !options.error_action.should_continue() {
            break;
        }
    }

    Ok(CompareExecutionSummary { reports, failures })
}

fn execute_compare_targets_parallel(
    options: &CompareOptions,
    targets: Vec<WorktreeTarget>,
    limit: usize,
    cancellation_token: &CancellationToken,
) -> eyre::Result<CompareExecutionSummary> {
    if targets.is_empty() {
        return Ok(CompareExecutionSummary::default());
    }

    let target_count = targets.len();
    let worker_count = limit.min(target_count);
    tracing::info!(
        action = "sfm_jar_compare_target",
        worker_count,
        target_count,
        error_action = %options.error_action,
        "parallel target execution starting"
    );

    let queue = Arc::new(Mutex::new(
        targets.into_iter().enumerate().collect::<VecDeque<_>>(),
    ));
    let stop_starting = Arc::new(AtomicBool::new(false));
    let (sender, receiver) = mpsc::channel::<CompareExecutionResult>();

    thread::scope(|scope| {
        let mut workers = Vec::with_capacity(worker_count);
        for worker_index in 0..worker_count {
            let queue = Arc::clone(&queue);
            let stop_starting = Arc::clone(&stop_starting);
            let sender = sender.clone();
            let cancellation_token = cancellation_token.clone();
            workers.push(scope.spawn(move || -> eyre::Result<()> {
                loop {
                    if stop_starting.load(AtomicOrdering::Acquire)
                        || cancellation_token.is_cancelled()
                    {
                        break;
                    }
                    let target = {
                        let mut queue = queue.lock().map_err(|_poisoned| {
                            eyre::eyre!("Target execution queue was poisoned")
                        })?;
                        queue.pop_front()
                    };
                    let Some((target_index, target)) = target else {
                        break;
                    };

                    let _worker_span = tracing::info_span!(
                        "sfm_parallel_worker",
                        worker = worker_index,
                        branch = %target.branch,
                        worktree = %target.worktree_path.display(),
                    )
                    .entered();
                    let result = compare_target(options, &target);
                    let failed = result
                        .as_ref()
                        .map_or(true, |report| !report.report.matches);
                    if failed && !options.error_action.should_continue() {
                        stop_starting.store(true, AtomicOrdering::Release);
                    }
                    if sender
                        .send(CompareExecutionResult {
                            target_index,
                            target,
                            result,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
                Ok(())
            }));
        }
        drop(sender);

        let mut results = receiver.into_iter().collect::<Vec<_>>();
        for worker in workers {
            worker
                .join()
                .map_err(|_panic| eyre::eyre!("Target execution worker panicked"))??;
        }
        results.sort_by_key(|result| result.target_index);

        let mut reports = Vec::new();
        let mut failures = Vec::new();
        for result in results {
            record_compare_result(&result.target, result.result, &mut reports, &mut failures);
        }

        cancellation_token.bail_if_cancelled()?;

        Ok(CompareExecutionSummary { reports, failures })
    })
}

fn record_compare_result(
    target: &WorktreeTarget,
    result: eyre::Result<TargetJarCompareReport>,
    reports: &mut Vec<TargetJarCompareReport>,
    failures: &mut Vec<TargetFailure>,
) {
    match result {
        Ok(report) => {
            emit_compare_report(&report.report);
            if !report.report.matches {
                failures.push(TargetFailure::from_message(
                    target,
                    "Jar comparison found normalized differences.",
                ));
            }
            reports.push(report);
        }
        Err(error) => {
            tracing::error!(error = %error, "target_failed");
            failures.push(TargetFailure::new(target, &error));
        }
    }
}

#[tracing::instrument(
    level = "info",
    skip_all,
    fields(
        branch = %target.branch,
        worktree = %target.worktree_path.display(),
    )
)]
fn invoke_single_target_compare(
    options: &CompareOptions,
    target: &WorktreeTarget,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    cancellation_token.bail_if_cancelled()?;
    let report = compare_target(options, target)?;
    cancellation_token.bail_if_cancelled()?;

    emit_compare_report(&report.report);
    let matches = report.report.matches;
    write_compare_reports(&[report], options.report_json.as_deref())?;

    if matches {
        Ok(())
    } else {
        eyre::bail!("Jar comparison found normalized differences.");
    }
}

fn compare_target(
    options: &CompareOptions,
    target: &WorktreeTarget,
) -> eyre::Result<TargetJarCompareReport> {
    let paths = resolve_compare_paths(
        target.worktree_path.as_path(),
        options.gradle_jar.as_deref(),
        options.rust_jar.as_deref(),
    )?;
    let report = compare_jars(&paths.gradle_jar, &paths.rust_jar, options.strict_manifest)?;
    Ok(TargetJarCompareReport {
        branch_name: target.branch.clone(),
        worktree_path: target.worktree_path.as_path().to_path_buf(),
        report,
    })
}

fn finish_compare_summary(
    total: usize,
    reports: &[TargetJarCompareReport],
    failures: &[TargetFailure],
) -> eyre::Result<()> {
    if total > 1 || !failures.is_empty() {
        let matched = reports
            .iter()
            .filter(|report| report.report.matches)
            .count();
        tracing::info!(
            "jar compare target summary: {matched}/{total} matched, {} failed.",
            failures.len()
        );
    }

    if failures.is_empty() {
        return Ok(());
    }

    for failure in failures {
        tracing::info!(
            "Failed target {} ({}): {}",
            failure.branch,
            failure.worktree_path.display(),
            failure.error
        );
    }

    eyre::bail!(
        "jar compare failed for {} of {total} target(s).",
        failures.len()
    );
}

#[tracing::instrument(
    level = "info",
    skip_all,
    fields(
        branch = %options.branch,
        require_portable_artifacts = options.require_portable_artifacts,
        error_action = %options.error_action,
        parallelism = %options.parallelism,
    )
)]
pub(crate) fn invoke_artifact_audit(
    options: &ArtifactAuditOptions,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    cancellation_token.bail_if_cancelled()?;
    let targets = select_required_worktree_targets(&options.branch, &options.app_home)?;
    cancellation_token.bail_if_cancelled()?;
    let total = targets.len();
    let ArtifactAuditExecutionSummary { reports, failures } =
        execute_artifact_audit_targets(options, targets, cancellation_token)?;
    cancellation_token.bail_if_cancelled()?;
    write_artifact_audit_reports(&reports, options.report_json.as_deref())?;
    finish_artifact_audit_summary(total, &reports, &failures)
}

fn current_locked_artifact_path(
    artifact: &ArtifactLockEntry,
    minecraft_dir: &Path,
    common_cache_dir: &Path,
) -> eyre::Result<PathBuf> {
    let cache_path =
        resolve_locked_artifact_path(&artifact.cache_path, minecraft_dir, common_cache_dir);
    if cache_path.is_file() {
        return Ok(cache_path);
    }
    if let (Some(source_git), Some(source_build)) = (&artifact.source_git, &artifact.source_build) {
        let source_root =
            resolve_locked_artifact_path(&source_git.root, minecraft_dir, common_cache_dir);
        let source_output = source_build_output::resolve(&source_root, &source_build.output_path)?;
        if source_output.is_file() {
            return Ok(source_output);
        }
    }
    eyre::bail!(
        "Locked artifact {} is missing and no source-build output is available",
        artifact_label(artifact)
    );
}

fn execute_artifact_audit_targets(
    options: &ArtifactAuditOptions,
    targets: Vec<WorktreeTarget>,
    cancellation_token: &CancellationToken,
) -> eyre::Result<ArtifactAuditExecutionSummary> {
    let Some(limit) = options.parallelism.limit() else {
        return execute_artifact_audit_targets_sequential(options, targets, cancellation_token);
    };
    execute_artifact_audit_targets_parallel(options, targets, limit, cancellation_token)
}

fn execute_artifact_audit_targets_sequential(
    options: &ArtifactAuditOptions,
    targets: Vec<WorktreeTarget>,
    cancellation_token: &CancellationToken,
) -> eyre::Result<ArtifactAuditExecutionSummary> {
    let mut reports = Vec::new();
    let mut failures = Vec::new();
    for target in targets {
        cancellation_token.bail_if_cancelled()?;
        let _target_span = tracing::info_span!(
            "sfm_jar_artifact_audit_target",
            branch = %target.branch,
            worktree = %target.worktree_path.display(),
        )
        .entered();
        record_artifact_audit_result(
            &target,
            audit_artifacts_for_target(options, &target, cancellation_token),
            &mut reports,
            &mut failures,
        );
        cancellation_token.bail_if_cancelled()?;

        if !failures.is_empty() && !options.error_action.should_continue() {
            break;
        }
    }

    Ok(ArtifactAuditExecutionSummary { reports, failures })
}

fn execute_artifact_audit_targets_parallel(
    options: &ArtifactAuditOptions,
    targets: Vec<WorktreeTarget>,
    limit: usize,
    cancellation_token: &CancellationToken,
) -> eyre::Result<ArtifactAuditExecutionSummary> {
    if targets.is_empty() {
        return Ok(ArtifactAuditExecutionSummary::default());
    }

    let target_count = targets.len();
    let worker_count = limit.min(target_count);
    tracing::info!(
        action = "sfm_jar_artifact_audit_target",
        worker_count,
        target_count,
        error_action = %options.error_action,
        "parallel target execution starting"
    );

    let queue = Arc::new(Mutex::new(
        targets.into_iter().enumerate().collect::<VecDeque<_>>(),
    ));
    let stop_starting = Arc::new(AtomicBool::new(false));
    let (sender, receiver) = mpsc::channel::<ArtifactAuditExecutionResult>();

    thread::scope(|scope| {
        let mut workers = Vec::with_capacity(worker_count);
        for worker_index in 0..worker_count {
            let queue = Arc::clone(&queue);
            let stop_starting = Arc::clone(&stop_starting);
            let sender = sender.clone();
            let cancellation_token = cancellation_token.clone();
            workers.push(scope.spawn(move || -> eyre::Result<()> {
                loop {
                    if stop_starting.load(AtomicOrdering::Acquire)
                        || cancellation_token.is_cancelled()
                    {
                        break;
                    }
                    let target = {
                        let mut queue = queue.lock().map_err(|_poisoned| {
                            eyre::eyre!("Target execution queue was poisoned")
                        })?;
                        queue.pop_front()
                    };
                    let Some((target_index, target)) = target else {
                        break;
                    };

                    let _worker_span = tracing::info_span!(
                        "sfm_parallel_worker",
                        worker = worker_index,
                        branch = %target.branch,
                        worktree = %target.worktree_path.display(),
                    )
                    .entered();
                    let result = audit_artifacts_for_target(options, &target, &cancellation_token);
                    let failed = result.as_ref().map_or(true, |report| !report.report.passed);
                    if failed && !options.error_action.should_continue() {
                        stop_starting.store(true, AtomicOrdering::Release);
                    }
                    if sender
                        .send(ArtifactAuditExecutionResult {
                            target_index,
                            target,
                            result,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
                Ok(())
            }));
        }
        drop(sender);

        let mut results = receiver.into_iter().collect::<Vec<_>>();
        for worker in workers {
            worker
                .join()
                .map_err(|_panic| eyre::eyre!("Target execution worker panicked"))??;
        }
        results.sort_by_key(|result| result.target_index);

        let mut reports = Vec::new();
        let mut failures = Vec::new();
        for result in results {
            record_artifact_audit_result(
                &result.target,
                result.result,
                &mut reports,
                &mut failures,
            );
        }

        cancellation_token.bail_if_cancelled()?;

        Ok(ArtifactAuditExecutionSummary { reports, failures })
    })
}

fn record_artifact_audit_result(
    target: &WorktreeTarget,
    result: eyre::Result<TargetArtifactAuditReport>,
    reports: &mut Vec<TargetArtifactAuditReport>,
    failures: &mut Vec<TargetFailure>,
) {
    match result {
        Ok(report) => {
            emit_artifact_audit_report(&report.report);
            if !report.report.passed {
                failures.push(TargetFailure::from_message(
                    target,
                    "Artifact audit found verification errors.",
                ));
            }
            reports.push(report);
        }
        Err(error) => {
            tracing::error!(error = %error, "target_failed");
            failures.push(TargetFailure::new(target, &error));
        }
    }
}

fn audit_artifacts_for_target(
    options: &ArtifactAuditOptions,
    target: &WorktreeTarget,
    cancellation_token: &CancellationToken,
) -> eyre::Result<TargetArtifactAuditReport> {
    let worktree_path = target.worktree_path.as_path().to_path_buf();
    let minecraft_dir = worktree_path.join("platform").join("minecraft");
    let expected_version = if worktree_path.join(CATALOG_PATH).is_file() {
        None
    } else {
        Some(target.mc_version.as_deref().ok_or_else(|| {
            eyre::eyre!(
                "Missing minecraft_version in {}",
                minecraft_dir.join("gradle.properties").display()
            )
        })?)
    };
    let lockfile_path = minecraft_dir.join("sfm-toolchain.lock.json");
    let common_cache_dir = common_toolchain_cache_dir(&options.cache_home);
    let report = audit_artifact_lockfile(
        &lockfile_path,
        &minecraft_dir,
        &common_cache_dir,
        expected_version,
        options.require_portable_artifacts,
        cancellation_token,
    )?;

    Ok(TargetArtifactAuditReport {
        branch_name: target.branch.clone(),
        worktree_path,
        report,
    })
}

fn audit_artifact_lockfile(
    lockfile_path: &Path,
    minecraft_dir: &Path,
    common_cache_dir: &Path,
    expected_version: Option<&str>,
    require_portable_artifacts: bool,
    cancellation_token: &CancellationToken,
) -> eyre::Result<ArtifactAuditReport> {
    let mut report = ArtifactAuditReport::new(lockfile_path.to_path_buf());
    let Some(lockfile) = read_optional_artifact_lockfile(lockfile_path, expected_version)? else {
        report.push_error(
            ArtifactAuditIssueKind::LockfileMissing,
            None,
            None,
            lockfile_path,
            format!("Artifact lockfile is missing: {}", lockfile_path.display()),
        );
        report.finalize(require_portable_artifacts);
        return Ok(report);
    };

    report.total_artifacts = lockfile.artifacts.len();
    let locked_artifact_paths = lockfile
        .artifacts
        .iter()
        .map(|artifact| artifact.cache_path.clone())
        .collect::<BTreeSet<_>>();
    for dependency in &lockfile.dependencies {
        if !locked_artifact_paths.contains(&dependency.cache_path) {
            report.push_error(
                ArtifactAuditIssueKind::DependencyArtifactMissing,
                Some(dependency.resolved_notation.clone()),
                None,
                &dependency.cache_path,
                format!(
                    "Dependency {} points at {}, but no locked artifact records that cache path",
                    dependency.resolved_notation,
                    dependency.cache_path.display()
                ),
            );
        }
    }

    for artifact in &lockfile.artifacts {
        audit_locked_artifact(
            &mut report,
            artifact,
            minecraft_dir,
            common_cache_dir,
            require_portable_artifacts,
            cancellation_token,
        )?;
    }

    report.finalize(require_portable_artifacts);
    Ok(report)
}

fn audit_locked_artifact(
    report: &mut ArtifactAuditReport,
    artifact: &ArtifactLockEntry,
    minecraft_dir: &Path,
    common_cache_dir: &Path,
    require_portable_artifacts: bool,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    if !artifact.source.is_fresh_slate_portable() {
        let message = format!(
            "Artifact {} has {} provenance",
            artifact_label(artifact),
            artifact.source.label()
        );
        if require_portable_artifacts {
            report.push_error(
                ArtifactAuditIssueKind::NonPortableProvenance,
                artifact.coordinate.clone(),
                Some(artifact.source.clone()),
                &artifact.cache_path,
                message,
            );
        } else {
            report.push_warning(
                ArtifactAuditIssueKind::NonPortableProvenance,
                artifact.coordinate.clone(),
                Some(artifact.source.clone()),
                &artifact.cache_path,
                message,
            );
        }
    }

    let cache_path =
        resolve_locked_artifact_path(&artifact.cache_path, minecraft_dir, common_cache_dir);
    let artifact_path = if cache_path.is_file() {
        cache_path
    } else if let Ok(source_output) =
        current_locked_artifact_path(artifact, minecraft_dir, common_cache_dir)
    {
        source_output
    } else {
        report.push_error(
            ArtifactAuditIssueKind::ArtifactMissing,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            &cache_path,
            format!("Locked artifact is missing: {}", cache_path.display()),
        );
        return Ok(());
    };

    let _cache_read_lock =
        acquire_artifact_path_read_lock_cancellable(None, &artifact_path, cancellation_token)?;
    let actual_hash = ContentHash::from_path(&artifact_path, artifact.hash.algorithm)?;
    if actual_hash != artifact.hash {
        if let Some(weak) = artifact.weak.as_ref() {
            validate_weak_mod_metadata(&artifact_path, weak)?;
            report.push_warning(
                ArtifactAuditIssueKind::ArtifactHashMismatch,
                artifact.coordinate.clone(),
                Some(artifact.source.clone()),
                &artifact_path,
                format!(
                    "Weak artifact {} has content hash {}, but lockfile records {}; mod metadata matched {} {}",
                    artifact_path.display(),
                    actual_hash,
                    artifact.hash,
                    weak.mod_id,
                    weak.version
                ),
            );
        } else {
            report.push_error(
                ArtifactAuditIssueKind::ArtifactHashMismatch,
                artifact.coordinate.clone(),
                Some(artifact.source.clone()),
                &artifact_path,
                format!(
                    "Locked artifact {} has content hash {}, but lockfile requires {}",
                    artifact_path.display(),
                    actual_hash,
                    artifact.hash
                ),
            );
            return Ok(());
        }
    }
    report.verified_artifacts += 1;

    if let Some(provenance) = read_artifact_provenance(&artifact_path)? {
        audit_artifact_provenance_sidecar(report, artifact, &artifact_path, &provenance);
    }

    audit_original_source_artifact(report, artifact)?;
    Ok(())
}

fn audit_artifact_provenance_sidecar(
    report: &mut ArtifactAuditReport,
    artifact: &ArtifactLockEntry,
    cache_path: &Path,
    provenance: &ArtifactProvenance,
) {
    if provenance.hash != artifact.hash {
        report.push_error(
            ArtifactAuditIssueKind::ProvenanceHashMismatch,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            cache_path,
            format!(
                "Artifact provenance sidecar for {} records SHA-1 {}, but lockfile requires {}",
                cache_path.display(),
                provenance.hash,
                artifact.hash
            ),
        );
    }
    if provenance.source != artifact.source {
        report.push_error(
            ArtifactAuditIssueKind::ProvenanceMismatch,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            cache_path,
            format!(
                "Artifact provenance sidecar for {} records source {}, but lockfile requires {}",
                cache_path.display(),
                provenance.source.label(),
                artifact.source.label()
            ),
        );
    }
    if let (Some(sidecar_coordinate), Some(lock_coordinate)) =
        (&provenance.coordinate, &artifact.coordinate)
        && sidecar_coordinate != lock_coordinate
    {
        report.push_error(
            ArtifactAuditIssueKind::ProvenanceMismatch,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            cache_path,
            format!(
                "Artifact provenance sidecar for {} records coordinate {}, but lockfile requires {}",
                cache_path.display(),
                sidecar_coordinate,
                lock_coordinate
            ),
        );
    }
    if provenance.source_relative_path != artifact.source_relative_path {
        report.push_error(
            ArtifactAuditIssueKind::ProvenanceMismatch,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            cache_path,
            format!(
                "Artifact provenance sidecar for {} records source_relative_path {}, but lockfile requires {}",
                cache_path.display(),
                optional_path_label(provenance.source_relative_path.as_deref()),
                optional_path_label(artifact.source_relative_path.as_deref())
            ),
        );
    }
    if provenance.source_git != artifact.source_git {
        report.push_error(
            ArtifactAuditIssueKind::ProvenanceMismatch,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            cache_path,
            format!(
                "Artifact provenance sidecar for {} records source_git {:?}, but lockfile requires {:?}",
                cache_path.display(),
                provenance.source_git,
                artifact.source_git
            ),
        );
    }
    if provenance.source_build != artifact.source_build {
        report.push_error(
            ArtifactAuditIssueKind::ProvenanceMismatch,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            cache_path,
            format!(
                "Artifact provenance sidecar for {} records source_build {:?}, but lockfile requires {:?}",
                cache_path.display(),
                provenance.source_build,
                artifact.source_build
            ),
        );
    }
}

fn validate_locked_artifact_content(
    path: &Path,
    locked: &ArtifactLockEntry,
    actual_hash: ContentHash,
) -> eyre::Result<()> {
    if actual_hash == locked.hash {
        return Ok(());
    }
    if let Some(weak) = locked.weak.as_ref() {
        validate_weak_mod_metadata(path, weak)?;
        tracing::warn!(
            artifact = %path.display(),
            actual_hash = %actual_hash,
            locked_hash = %locked.hash,
            mod_id = weak.mod_id,
            version = weak.version,
            "weak artifact hash mismatch accepted after mod metadata validation"
        );
        return Ok(());
    }

    eyre::bail!(
        "Artifact {} resolved with content hash {}, but sfm-toolchain.lock.json requires {}",
        locked.coordinate.as_deref().unwrap_or("<unknown>"),
        actual_hash,
        locked.hash
    );
}

fn validate_weak_mod_metadata(path: &Path, weak: &WeakArtifactValidation) -> eyre::Result<()> {
    let metadata = read_zip_text_entry(path, &weak.metadata_path)?;
    let actual_mod_id = metadata_assignment(&metadata, "modId")
        .ok_or_else(|| eyre::eyre!("{} has no modId assignment", weak.metadata_path.display()))?;
    let actual_version = metadata_assignment(&metadata, "version")
        .ok_or_else(|| eyre::eyre!("{} has no version assignment", weak.metadata_path.display()))?;

    if actual_mod_id != weak.mod_id || actual_version != weak.version {
        eyre::bail!(
            "Weak artifact {} metadata mismatch in {}: expected modId={} version={}, found modId={} version={}",
            path.display(),
            weak.metadata_path.display(),
            weak.mod_id,
            weak.version,
            actual_mod_id,
            actual_version
        );
    }
    Ok(())
}

fn read_zip_text_entry(path: &Path, entry_name: &Path) -> eyre::Result<String> {
    let entry_name = entry_name.to_string_lossy().replace('\\', "/");
    let bytes = fs::read(path).wrap_err_with(|| format!("Failed to read {}", path.display()))?;
    let cursor = Cursor::new(bytes);
    let mut archive = ZipArchive::new(cursor)
        .wrap_err_with(|| format!("Failed to read zip archive {}", path.display()))?;
    let mut entry = archive
        .by_name(&entry_name)
        .wrap_err_with(|| format!("Archive {} missing {entry_name}", path.display()))?;
    let mut content = String::new();
    entry
        .read_to_string(&mut content)
        .wrap_err_with(|| format!("Failed to read {entry_name} from {}", path.display()))?;
    Ok(content)
}

fn metadata_assignment(content: &str, key: &str) -> Option<String> {
    content.lines().find_map(|line| {
        let line = line.split('#').next()?.trim();
        let (left, right) = line.split_once('=')?;
        if left.trim() != key {
            return None;
        }
        Some(
            right
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .to_string(),
        )
    })
}

fn audit_original_source_artifact(
    report: &mut ArtifactAuditReport,
    artifact: &ArtifactLockEntry,
) -> eyre::Result<()> {
    if artifact.source != ArtifactSource::ExplicitSource {
        return Ok(());
    }

    let Some(original_path) = artifact.original_path.as_deref() else {
        report.push_error(
            ArtifactAuditIssueKind::OriginalSourceMissing,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            &artifact.cache_path,
            format!(
                "Explicit-source artifact {} has no original_path in the lockfile",
                artifact_label(artifact)
            ),
        );
        return Ok(());
    };

    if !original_path.is_file() {
        report.push_error(
            ArtifactAuditIssueKind::OriginalSourceMissing,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            original_path,
            format!(
                "Explicit-source artifact {} original source is missing: {}",
                artifact_label(artifact),
                original_path.display()
            ),
        );
        return Ok(());
    }

    let source_hash = ContentHash::from_path(original_path, artifact.hash.algorithm)?;
    if source_hash != artifact.hash {
        report.push_error(
            ArtifactAuditIssueKind::OriginalSourceHashMismatch,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            original_path,
            format!(
                "Explicit-source artifact {} original source has content hash {}, but lockfile requires {}",
                artifact_label(artifact),
                source_hash,
                artifact.hash
            ),
        );
    }

    let Some(locked_git) = &artifact.source_git else {
        report.push_warning(
            ArtifactAuditIssueKind::SourceGitMissing,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            original_path,
            format!(
                "Explicit-source artifact {} has no source_git provenance in the lockfile",
                artifact_label(artifact)
            ),
        );
        return Ok(());
    };
    let Some(current_git) = source_git_provenance(original_path) else {
        report.push_error(
            ArtifactAuditIssueKind::SourceGitMismatch,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            original_path,
            format!(
                "Explicit-source artifact {} source Git checkout could not be resolved from {}",
                artifact_label(artifact),
                original_path.display()
            ),
        );
        return Ok(());
    };
    if &current_git != locked_git {
        report.push_error(
            ArtifactAuditIssueKind::SourceGitMismatch,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            original_path,
            format!(
                "Explicit-source artifact {} source Git changed: lockfile branch={} commit={} dirty={} remote={}, current branch={} commit={} dirty={} remote={}",
                artifact_label(artifact),
                locked_git.branch,
                locked_git.commit,
                locked_git.dirty,
                locked_git.remote_url.as_deref().unwrap_or("<none>"),
                current_git.branch,
                current_git.commit,
                current_git.dirty,
                current_git.remote_url.as_deref().unwrap_or("<none>")
            ),
        );
    }

    Ok(())
}

fn resolve_locked_artifact_path(
    path: &Path,
    minecraft_dir: &Path,
    common_cache_dir: &Path,
) -> PathBuf {
    // Frozen marker paths are host-independent; retain original lock bytes/hashes.
    if let Some(relative) = path.to_str().and_then(|text| {
        text.strip_prefix("$sfm-cache/")
            .or_else(|| text.strip_prefix("$sfm-cache\\"))
    }) {
        return common_cache_dir.join(relative.replace('\\', "/"));
    }
    if let Ok(relative) = path.strip_prefix(Path::new("$sfm-cache")) {
        return common_cache_dir.join(relative);
    }
    if path.is_absolute() {
        return path.to_path_buf();
    }
    minecraft_dir.join(path)
}

fn artifact_label(artifact: &ArtifactLockEntry) -> String {
    artifact
        .coordinate
        .clone()
        .unwrap_or_else(|| artifact.cache_path.display().to_string())
}

fn optional_path_label(path: Option<&Path>) -> String {
    path.map_or_else(|| "<none>".to_string(), |path| path.display().to_string())
}

fn emit_artifact_audit_report(report: &ArtifactAuditReport) {
    tracing::info!(
        "Artifact audit: {} verified, {} error(s), {} warning(s), {} non-portable artifact(s).",
        report.verified_artifacts,
        report.error_count,
        report.warning_count,
        report.non_portable_artifacts
    );
    for issue in &report.issues {
        match issue.severity {
            ArtifactAuditSeverity::Error => tracing::error!(
                "{} [{}] {}",
                issue.kind.label(),
                issue.path.display(),
                issue.message
            ),
            ArtifactAuditSeverity::Warning => tracing::warn!(
                "{} [{}] {}",
                issue.kind.label(),
                issue.path.display(),
                issue.message
            ),
        }
    }
}

fn finish_artifact_audit_summary(
    total: usize,
    reports: &[TargetArtifactAuditReport],
    failures: &[TargetFailure],
) -> eyre::Result<()> {
    if total > 1 || !failures.is_empty() {
        let passed = reports.iter().filter(|report| report.report.passed).count();
        tracing::info!(
            "jar audit-artifacts target summary: {passed}/{total} passed, {} failed.",
            failures.len()
        );
    }

    if failures.is_empty() {
        return Ok(());
    }

    for failure in failures {
        tracing::info!(
            "Failed target {} ({}): {}",
            failure.branch,
            failure.worktree_path.display(),
            failure.error
        );
    }

    eyre::bail!(
        "jar audit-artifacts failed for {} of {total} target(s).",
        failures.len()
    );
}

fn write_artifact_audit_reports(
    reports: &[TargetArtifactAuditReport],
    requested_path: Option<&Path>,
) -> eyre::Result<()> {
    let Some(path) = requested_path else {
        return Ok(());
    };

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = if reports.len() == 1 {
        facet_json::to_string_pretty(&reports[0].report)?
    } else {
        facet_json::to_string_pretty(reports)?
    };
    fs::write(path, json).wrap_err_with(|| format!("Failed to write {}", path.display()))?;
    Ok(())
}

#[derive(Debug)]
struct ComparePaths {
    gradle_jar: PathBuf,
    rust_jar: PathBuf,
}

#[derive(Debug, Facet)]
struct TargetJarCompareReport {
    #[facet(proxy = JsonBranchName)]
    branch_name: BranchName,
    #[facet(proxy = JsonPath)]
    worktree_path: PathBuf,
    report: JarCompareReport,
}

#[derive(Debug, Default)]
struct CompareExecutionSummary {
    reports: Vec<TargetJarCompareReport>,
    failures: Vec<TargetFailure>,
}

#[derive(Debug)]
struct CompareExecutionResult {
    target_index: usize,
    target: WorktreeTarget,
    result: eyre::Result<TargetJarCompareReport>,
}

#[derive(Debug, Default)]
struct ArtifactAuditExecutionSummary {
    reports: Vec<TargetArtifactAuditReport>,
    failures: Vec<TargetFailure>,
}

#[derive(Debug)]
struct ArtifactAuditExecutionResult {
    target_index: usize,
    target: WorktreeTarget,
    result: eyre::Result<TargetArtifactAuditReport>,
}

#[derive(Debug, Default)]
struct TargetExecutionSummary {
    plans: Vec<BuildPlan>,
    failures: Vec<TargetFailure>,
    reports: Vec<TargetExecutionReport>,
}

#[derive(Debug)]
struct TargetExecutionResult {
    target_index: usize,
    target: WorktreeTarget,
    report: TargetExecutionReport,
    result: eyre::Result<BuildPlan>,
}

#[derive(Debug)]
struct TargetExecutionReport {
    branch: BranchName,
    duration: Duration,
    warning_count: usize,
    error_count: usize,
    bail_message: Option<String>,
}

impl TargetExecutionReport {
    fn from_result(
        target: &WorktreeTarget,
        started_at: SystemTime,
        duration: Duration,
        result: &eyre::Result<BuildPlan>,
    ) -> Self {
        let plan = result.as_ref().ok();
        let diagnostics = target_diagnostics(target, plan, started_at);
        Self {
            branch: target.branch.clone(),
            duration,
            warning_count: diagnostics.warnings,
            error_count: diagnostics.errors,
            bail_message: result.as_ref().err().map(ToString::to_string),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct TargetDiagnosticCounts {
    warnings: usize,
    errors: usize,
}

impl TargetDiagnosticCounts {
    fn add(&mut self, other: Self) {
        self.warnings += other.warnings;
        self.errors += other.errors;
    }
}

#[derive(Debug)]
struct TargetFailure {
    branch: BranchName,
    worktree_path: PathBuf,
    error: String,
}

impl TargetFailure {
    fn new(target: &WorktreeTarget, error: &eyre::Report) -> Self {
        Self::from_message(target, format!("{error:?}"))
    }

    fn from_message(target: &WorktreeTarget, error: impl Into<String>) -> Self {
        Self {
            branch: target.branch.clone(),
            worktree_path: target.worktree_path.as_path().to_path_buf(),
            error: error.into(),
        }
    }
}

include!("engine_model.rs");
include!("engine_named_compile.rs");
include!("engine_development_project.rs");
include!("engine_named_nfrt_compile.rs");
include!("engine_named_jar.rs");
include!("engine_named_sources.rs");
include!("engine_catalog_release_packaging.rs");
include!("engine_catalog_release_receipt.rs");
include!("engine_named_sdk_launch.rs");
#[path = "engine_plan/mod.rs"]
mod engine_plan;
use engine_plan::ParsedDependency;
#[cfg(test)]
use engine_plan::add_project_tool_coordinates;
#[cfg(test)]
use engine_plan::add_transitive_runtime_dependency_plans;
#[cfg(test)]
use engine_plan::artifact_portability_audit;
use engine_plan::common_toolchain_cache_dir;
#[cfg(windows)]
use engine_plan::core_coordinates;
use engine_plan::create_plan_for_project;
use engine_plan::create_plan_for_target;
#[cfg(any(windows, target_os = "linux"))]
pub(super) use engine_plan::development_nfrt_dependency_rows;
#[cfg(test)]
use engine_plan::enforce_portable_artifacts;
#[cfg(test)]
use engine_plan::parchment_coordinate;
use engine_plan::project_v3_artifact_lockfile;
use engine_plan::project_v3_dependencies;
#[cfg(windows)]
use engine_plan::read_forge_userdev;
#[cfg(windows)]
use engine_plan::read_mcp_config;
use engine_plan::read_projected_dependencies;
use engine_plan::resolve_build_targets;
#[cfg(any(windows, test))]
use engine_plan::resolve_loader_toolchain;
#[cfg(windows)]
use engine_plan::resolve_mapping_settings;
#[cfg(any(windows, test))]
use engine_plan::should_plan_project_dependency;
#[cfg(windows)]
#[path = "engine_forge_recipe_inputs.rs"]
mod forge_recipe_inputs;
#[cfg(windows)]
use forge_recipe_inputs::locked_forge_recipe;
#[cfg(windows)]
include!("engine_check_development_forge_cache.rs");
include!("engine_projection_operation.rs");
#[path = "engine_run/mod.rs"]
mod engine_run;
#[path = "run_launch_policy.rs"]
mod run_launch_policy;
#[path = "run_launch_state.rs"]
mod run_launch_state;
#[cfg(test)]
use super::run_kind::game_puppet_launch_timeout;
use engine_run::BuildTarget;
use engine_run::CancellableOutput;
use engine_run::ExecutionContext;
use engine_run::ForgeBuildHolds;
use engine_run::ForgeRunConfig;
pub(crate) use engine_run::GamePuppetPreviewCamera;
pub use engine_run::GamePuppetPreviewCaptureProfile;
pub use engine_run::GamePuppetPreviewManifest;
pub(crate) use engine_run::GamePuppetPreviewManifestArtifact;
pub use engine_run::GamePuppetPreviewManifestCapture;
pub(crate) use engine_run::GamePuppetPreviewManifestTerminalArtifact;
pub(crate) use engine_run::GamePuppetPreviewSourceIdentity;
pub use engine_run::GamePuppetPreviewVariantObservation;
pub(crate) use engine_run::GamePuppetPreviewViewport;
pub use engine_run::GamePuppetPreviewViewportCrop;
use engine_run::ProcessSpawnReport;
#[cfg(test)]
use engine_run::apply_client_automation_timing_properties;
#[cfg(test)]
use engine_run::apply_client_projection_key_property;
#[cfg(test)]
use engine_run::apply_client_title_screen_property;
#[cfg(test)]
use engine_run::apply_game_puppet_filter_property;
#[cfg(test)]
use engine_run::apply_game_puppet_game_test_property;
#[cfg(test)]
use engine_run::apply_game_test_filter_property;
#[cfg(test)]
use engine_run::build_junit_runtime_classpath;
#[cfg(all(test, windows))]
use engine_run::cache_path_in_launch_value;
#[cfg(test)]
use engine_run::capture_mutable_launch_input;
#[cfg(test)]
use engine_run::clean_gametest_server_world;
#[cfg(test)]
use engine_run::dependency_selected_for_run;
use engine_run::ensure_forge_gradle_execution_supported;
use engine_run::execute_build;
use engine_run::execute_build_with_context;
use engine_run::execute_game_test_bisect;
use engine_run::execute_junit_tests;
use engine_run::execute_junit_tests_with_context;
use engine_run::execute_project_build;
use engine_run::execute_run;
use engine_run::execute_run_with_context;
#[cfg(test)]
use engine_run::extract_client_puppet_failure;
#[cfg(test)]
use engine_run::extract_client_puppet_pass_count;
#[cfg(test)]
use engine_run::extract_failed_gametest_names;
#[cfg(test)]
use engine_run::extract_sfm_game_test_names;
use engine_run::finish_project_build;
#[cfg(test)]
use engine_run::game_puppet_preview_source_identity;
#[cfg(test)]
use engine_run::is_api_classifier;
pub use engine_run::junit_summary_from_log;
#[cfg(test)]
use engine_run::launch_authority_matches;
#[cfg(test)]
use engine_run::neogradle_has_mod_descriptor;
#[cfg(test)]
use engine_run::observe_process_spawn_result;
#[cfg(test)]
use engine_run::partition_game_test_candidates;
pub use engine_run::png_dimensions;
#[cfg(test)]
use engine_run::prepare_client_automation_options;
#[cfg(test)]
use engine_run::prepare_gametest_loader_config;
use engine_run::prepare_project_compile;
#[cfg(test)]
use engine_run::preview_program_args;
#[cfg(test)]
use engine_run::preview_runtime_owns_capture_options;
use engine_run::publish_owned_preview_console;
#[cfg(test)]
use engine_run::read_owned_game_test_bisect_log;
#[cfg(test)]
use engine_run::release_launch_preparation_lock;
#[cfg(test)]
use engine_run::replace_launch_path;
#[cfg(test)]
use engine_run::rewrite_captured_launch_value;
#[cfg(all(test, windows))]
use engine_run::rewrite_owned_launch_values;
#[cfg(test)]
use engine_run::rewrite_owned_launch_values_with_shared_roots;
#[cfg(test)]
use engine_run::run_dependency_configurations;
#[cfg(test)]
use engine_run::run_max_launch_attempts;
#[cfg(test)]
use engine_run::set_minecraft_option;
pub(super) use engine_run::should_include_plain_run_dependencies;
pub(super) use engine_run::should_include_project_run_dependencies;
#[cfg(test)]
use engine_run::trace_subprocess_line;
#[cfg(test)]
use engine_run::validate_game_puppet_completion;
#[cfg(test)]
use engine_run::write_junit_runner_argfile;
use run_launch_state::RunLaunchState;
include!("engine_test_maven_metadata.rs");
#[path = "junit_fixture.rs"]
mod junit_fixture;
#[path = "junit_logging.rs"]
mod junit_logging;
#[path = "junit_runner_compile.rs"]
mod junit_runner_compile;
#[path = "project_compilation_cache.rs"]
mod project_compilation_cache;
#[path = "project_compile_identity.rs"]
mod project_compile_identity;
#[cfg(test)]
#[path = "engine_test_maven_metadata_tests.rs"]
mod test_maven_metadata_tests;

#[path = "dependency_deobf_producer.rs"]
mod dependency_deobf_producer;
#[cfg(test)]
#[path = "dependency_deobf_producer_tests.rs"]
mod dependency_deobf_producer_tests;
#[cfg(test)]
#[path = "dependency_remap_mapping_tests.rs"]
mod dependency_remap_mapping_tests;

use dependency_deobf_producer::DependencyDeobfProducer;

#[cfg(windows)]
#[path = "dependency_remap_cache.rs"]
mod dependency_remap_cache;
#[cfg(target_os = "linux")]
#[path = "linux_forge_cache.rs"]
mod linux_forge_cache;

#[cfg(target_os = "linux")]
pub(crate) use linux_forge_cache::doctor_linux_forge_cache;
#[cfg(target_os = "linux")]
pub(crate) use linux_forge_cache::invalidate_linux_forge_cache;

#[cfg(windows)]
#[path = "forge_preparation_cache.rs"]
mod forge_preparation_cache;

#[cfg(windows)]
pub use forge_preparation_cache::audit_forge_cache;
#[cfg(windows)]
pub use forge_preparation_cache::invalidate_forge_cache;

#[cfg(windows)]
#[path = "forge_cache_migration.rs"]
mod forge_cache_migration;
#[cfg(windows)]
pub use forge_cache_migration::migrate_forge_cache;
#[cfg(windows)]
use forge_preparation_cache::RemapAuditSummary;

#[cfg(windows)]
/// # Errors
/// Returns an error if the managed remap cache or its records cannot be inspected.
pub fn audit_managed_remaps(root: &Path, key: Option<&str>) -> eyre::Result<RemapAuditSummary> {
    forge_preparation_cache::audit_managed_remaps(root, key)
}

#[path = "engine_execute/mod.rs"]
mod engine_execute;
use engine_execute::NodeOutputState;
use engine_execute::NodeState;
use engine_execute::PendingDependencyJar;
#[cfg(test)]
use engine_execute::add_loader_jarjar_entries;
#[cfg(test)]
use engine_execute::build_project_manifest;
use engine_execute::cache_state_matches;
use engine_execute::collect_files_under;
use engine_execute::compile_optional_java_source_set;
use engine_execute::copied_neogradle_dependency_output_path;
use engine_execute::encoded_java_argfile;
use engine_execute::execute_dependency_deobf;
use engine_execute::execute_forge_userdev;
#[cfg(target_os = "linux")]
use engine_execute::execute_forge_userdev_uncached;
use engine_execute::execute_mcp_config_joined;
#[cfg(target_os = "linux")]
use engine_execute::execute_mcp_config_joined_uncached;
use engine_execute::execute_neoform_userdev;
use engine_execute::execute_package_and_reobfuscate;
use engine_execute::execute_project_compile;
use engine_execute::expand_gradle_resource_template;
use engine_execute::input_fingerprint;
use engine_execute::java_tool_argfile_argument;
use engine_execute::java_tool_argfile_transport;
use engine_execute::java_tool_launch_cwd;
use engine_execute::java_tool_option_host;
use engine_execute::loader_dev_compile_jar;
#[cfg(test)]
use engine_execute::main_compilation_cache_matches;
#[cfg(test)]
use engine_execute::package_cache_matches;
#[cfg(any(test, target_os = "linux"))]
use engine_execute::parse_unique_srg_member_mappings;
#[cfg(test)]
use engine_execute::project_java_cache_reuse_allowed;
#[cfg(test)]
use engine_execute::read_unique_srg_member_mappings;
use engine_execute::remapped_dependency_output_path;
#[cfg(test)]
use engine_execute::required_main_class_output;
use engine_execute::required_minecraft_mapping_url;
use engine_execute::requires_forge_dependency_deobf;
use engine_execute::reset_cache_directory;
use engine_execute::resolved_artifact_hash;
use engine_execute::rewrite_srg_member_constants_in_jar;
pub(super) use engine_execute::should_package_project_entry;
use engine_execute::specialsource_dependency_output_path;
use engine_execute::stage_optional_resource_source_set;
#[cfg(test)]
use engine_execute::stage_project_resources;
use engine_execute::verified_java_cache_matches;
#[cfg(test)]
use engine_execute::verify_complete_dependency_jar;
use engine_execute::write_cache_state;
use engine_execute::write_java_tool_argument_file;
#[cfg(test)]
use engine_execute::write_package_cache_state;
#[cfg(test)]
use engine_execute::write_project_development_jar;
use engine_execute::write_project_java_cache;
include!("engine_specialsource_launch.rs");
#[path = "engine_sources/mod.rs"]
mod engine_sources;
use engine_sources::MojangClassMapping;
use engine_sources::apply_mcp_joined_patches;
use engine_sources::atomic_write_file_in_parent;
use engine_sources::collect_jars;
#[cfg(test)]
use engine_sources::collect_java_sources_under;
use engine_sources::collect_project_java_sources;
use engine_sources::collect_source_set_java_sources;
use engine_sources::compilation_argfile_fingerprint_path;
use engine_sources::copy_filtered_jar;
use engine_sources::dedup_paths_preserve_order;
use engine_sources::escape_argfile_arg;
use engine_sources::extract_zip_entry_to_path;
use engine_sources::inject_mcp_sources;
use engine_sources::is_signature_file;
use engine_sources::join_classpath;
use engine_sources::merge_zip_archives;
#[cfg(test)]
use engine_sources::minecraft_library_jars_from_version_json;
use engine_sources::neoforge_requires_split_runtime;
use engine_sources::no_ap_javac_arguments;
use engine_sources::parse_class_constant_pool;
use engine_sources::patch_inner_class_access_in_jar;
use engine_sources::publish_catalog_platform_source;
use engine_sources::publish_checked_catalog_source_archive;
use engine_sources::read_main_class;
#[cfg(test)]
use engine_sources::read_source_excludes;
use engine_sources::read_tsrg_original_classes;
use engine_sources::read_u16;
use engine_sources::read_u32;
use engine_sources::resolve_antlr_classpath;
use engine_sources::resolve_current_minecraft_libraries;
use engine_sources::resolve_forge_userdev_libraries;
use engine_sources::resolve_forge_userdev_test_libraries;
use engine_sources::resolve_project_compile_classpath;
use engine_sources::run_antlr;
use engine_sources::safe_path_segment;
#[cfg(test)]
use engine_sources::should_keep_split_minecraft_runtime_entry;
use engine_sources::skip_class_members;
use engine_sources::source_exclusion_fingerprint_path;
use engine_sources::write_client_extra_jar;
use engine_sources::write_compilation_arguments;
use engine_sources::write_javac_argfile;
use engine_sources::write_javac_no_ap_argfile;
use engine_sources::write_minecraft_libraries_cfg;
use engine_sources::write_run_forge_dev_jar;
use engine_sources::write_run_neoforge_dev_jar;
use engine_sources::write_run_neoforge_minecraft_dev_jar;
use engine_sources::write_source_outputs;
use engine_sources::zip_entry_has_extension;
#[cfg(test)]
include!("engine_authenticated_library_batch_tests.rs");
#[cfg(test)]
include!("engine_authenticated_library_cache_tests.rs");
include!("engine_source_catalog.rs");
#[path = "source_build_checkout.rs"]
mod source_build_checkout;
use source_build_checkout::SourceBuildCheckout;

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "engine_artifact_provenance_tests.rs"]
mod artifact_provenance_tests;

#[path = "engine_mappings_compare_artifacts/mod.rs"]
mod engine_mappings_compare_artifacts;
use engine_mappings_compare_artifacts::GuardedArtifactReadLock;
#[cfg(test)]
use engine_mappings_compare_artifacts::VerifiedProducerToolchain;
use engine_mappings_compare_artifacts::acquire_artifact_path_lock_cancellable;
use engine_mappings_compare_artifacts::acquire_artifact_path_read_lock_cancellable;
#[cfg(test)]
use engine_mappings_compare_artifacts::artifact_lock_path;
use engine_mappings_compare_artifacts::artifact_provenance;
#[cfg(test)]
use engine_mappings_compare_artifacts::artifact_provenance_path;
#[cfg(test)]
use engine_mappings_compare_artifacts::build_artifact_lockfile;
use engine_mappings_compare_artifacts::canonicalize_lenient;
#[cfg(test)]
use engine_mappings_compare_artifacts::cargo_source_build_target_dir;
use engine_mappings_compare_artifacts::compare_jars;
use engine_mappings_compare_artifacts::compare_version_text;
#[cfg(test)]
use engine_mappings_compare_artifacts::copy_file_to_path_checked;
use engine_mappings_compare_artifacts::copy_file_to_path_checked_locked;
use engine_mappings_compare_artifacts::download_text_optional;
use engine_mappings_compare_artifacts::download_to_path;
use engine_mappings_compare_artifacts::download_to_path_overwrite_locked;
use engine_mappings_compare_artifacts::download_to_path_overwrite_with_expected_hash;
use engine_mappings_compare_artifacts::emit_compare_report;
use engine_mappings_compare_artifacts::existing_file_matches_hash;
#[cfg(test)]
use engine_mappings_compare_artifacts::gradle_output_jar_path;
use engine_mappings_compare_artifacts::javac_executable;
#[cfg(test)]
use engine_mappings_compare_artifacts::materialize_gradle_wrapper_source_build;
use engine_mappings_compare_artifacts::materialize_source_build;
#[cfg(test)]
use engine_mappings_compare_artifacts::normalize_manifest_bytes;
use engine_mappings_compare_artifacts::parse_maven_versions;
use engine_mappings_compare_artifacts::plain_artifact;
#[cfg(test)]
use engine_mappings_compare_artifacts::portable_cache_path;
use engine_mappings_compare_artifacts::prepare_existing_artifact_for_reuse;
use engine_mappings_compare_artifacts::print_plan_summary;
#[cfg(test)]
use engine_mappings_compare_artifacts::project_current_lockfile_for_audit;
use engine_mappings_compare_artifacts::read_artifact_provenance;
use engine_mappings_compare_artifacts::read_json_file;
use engine_mappings_compare_artifacts::read_optional_artifact_lockfile;
use engine_mappings_compare_artifacts::read_zip_json_entry;
#[cfg(test)]
use engine_mappings_compare_artifacts::refresh_maintained_lockfile_document;
use engine_mappings_compare_artifacts::relative_zip_name;
use engine_mappings_compare_artifacts::remote_exists;
#[cfg(test)]
use engine_mappings_compare_artifacts::replace_artifact_file;
use engine_mappings_compare_artifacts::required_property;
use engine_mappings_compare_artifacts::resolve_compare_paths;
#[cfg(test)]
use engine_mappings_compare_artifacts::run_verified_gradle_source_build;
use engine_mappings_compare_artifacts::rust_output_jar_path;
#[cfg(test)]
use engine_mappings_compare_artifacts::source_build_provenance;
use engine_mappings_compare_artifacts::source_git_provenance;
use engine_mappings_compare_artifacts::write_artifact_lockfile;
use engine_mappings_compare_artifacts::write_artifact_lockfile_with_extra_cache_paths;
use engine_mappings_compare_artifacts::write_artifact_provenance;
use engine_mappings_compare_artifacts::write_compare_reports;
use engine_mappings_compare_artifacts::write_last_plan_output;
use engine_mappings_compare_artifacts::write_requested_plan_outputs;
use engine_mappings_compare_artifacts::write_runtime_mcp_csv_mappings;
use engine_mappings_compare_artifacts::write_srg_to_named_mapping_file;
use engine_mappings_compare_artifacts::write_unique_temp_file;

/// Reuse the existing normalized comparator for review, allowing expected changes.
/// Raw archive hashes and metadata fingerprints remain separate from payloads.
/// # Errors
/// Returns an error if either JAR cannot be read or compared.
pub fn release_jar_comparison_json(baseline: &Path, candidate: &Path) -> eyre::Result<String> {
    fn physical(path: &Path) -> eyre::Result<(String, String)> {
        eyre::ensure!(
            fs::metadata(path)?.len() <= 128 * 1024 * 1024,
            "JAR exceeds 128 MiB budget"
        );
        let bytes = fs::read(path)?;
        let raw_hash = source_projection::provenance::sha256(&bytes);
        let mut archive = ZipArchive::new(Cursor::new(bytes))?;
        eyre::ensure!(archive.len() <= 20000, "JAR exceeds entry budget");
        let mut metadata = BTreeMap::new();
        let mut expanded = 0_u64;
        for index in 0..archive.len() {
            let file = archive.by_index(index)?;
            expanded = expanded
                .checked_add(file.size())
                .ok_or_else(|| eyre::eyre!("JAR size overflow"))?;
            eyre::ensure!(
                expanded <= 512 * 1024 * 1024,
                "JAR exceeds expanded byte budget"
            );
            eyre::ensure!(
                !metadata.contains_key(file.name()),
                "duplicate JAR entry: {}",
                file.name()
            );
            metadata.insert(
                file.name().to_owned(),
                format!(
                    "{:?}|{:?}|{}|{}|{}|{:?}",
                    file.last_modified(),
                    file.compression(),
                    file.compressed_size(),
                    file.size(),
                    file.crc32(),
                    file.unix_mode()
                ),
            );
        }
        let metadata_bytes = facet_json::to_string(&metadata)?;
        Ok((
            raw_hash,
            source_projection::provenance::sha256(metadata_bytes.as_bytes()),
        ))
    }
    let (baseline_sha, baseline_metadata_sha) = physical(baseline)?;
    let (candidate_sha, candidate_metadata_sha) = physical(candidate)?;
    let mut report = compare_jars(baseline, candidate, false)?;
    report.gradle_jar = baseline
        .file_name()
        .ok_or_else(|| eyre::eyre!("baseline needs file name"))?
        .into();
    report.rust_jar = candidate
        .file_name()
        .ok_or_else(|| eyre::eyre!("candidate needs file name"))?
        .into();
    Ok(format!(
        "Legacy comparator labels: gradle = baseline, rust = candidate.\nBaseline raw SHA256: {baseline_sha}\nCandidate raw SHA256: {candidate_sha}\nBaseline ZIP metadata fingerprint: {baseline_metadata_sha}\nCandidate ZIP metadata fingerprint: {candidate_metadata_sha}\nZIP metadata differs: {}\nZIP timestamps/compression/CRC/size/permissions are fingerprinted separately; payload comparison ignores ZIP metadata and only Implementation-Timestamp in the manifest. Class changes are byte changes, not proven behavioral changes.\n{}",
        baseline_metadata_sha != candidate_metadata_sha,
        facet_json::to_string_pretty(&report)?
    ))
}
