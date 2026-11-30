//! Catalog-scoped synchronization and validation with per-invocation receipts.

use crate::artifact_lock::ArtifactLock;
use crate::artifact_lock::ArtifactLockWaitPolicy;
use crate::cancellation::CancellationToken;
use crate::cli::InvocationHomes;
use crate::cli::output::CliOutput;
use crate::cli::output::OutputFormat;
use crate::cli::source::CoreProjectArgs;
use crate::cli::source::CoreProjectCommand;
use crate::cli::source::CoreProjectCompileArgs;
use crate::cli::source::CoreProjectSelectionArgs;
use crate::duration_watchdog::DurationWatchdogGuard;
use crate::duration_watchdog::expected_duration_for_stage;
use crate::jar_build::BuildMode;
use crate::jar_build::BuildOptions;
use crate::jar_build::BuildSelection;
use crate::jar_build::ErrorAction;
use crate::jar_build::Parallelism;
use crate::jar_build::RunKind;
use crate::jar_build::RunOptions;
use crate::jar_build::RunTestAction;
use crate::jar_build::RunTestOptions;
use crate::jar_build::engine::CompiledProjection;
use crate::jar_build::engine::JunitAuthority;
use crate::jar_build::engine::PreparedProjection;
use crate::jar_build::engine::ProjectionOperation;
use crate::jar_build::engine::preflight_named_jar_output_name;
use crate::jar_build::engine::resolve_native_cache_path;
use crate::source_projection::ProjectionName;
use crate::source_projection::catalog_project_metadata::CatalogProjectMetadata;
use crate::source_projection::core_catalog::CoreCatalog;
use crate::source_projection::projection_definition::ProjectionDefinition;
use crate::source_projection::projection_definitions::ProjectionDefinitions;
use crate::source_projection::provenance::sha256;
use crate::source_projection::verify_matrix::ProjectionCounts;
use crate::source_projection::verify_matrix::verify_selected;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use figue as args;
use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::fs;
use std::fs::OpenOptions;
use std::io::Write;
#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::path::PathBuf;
use std::process::id as process_id;
#[cfg(windows)]
use std::ptr::null_mut;
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;
use std::time::Instant;

const SCHEMA: &str = "sfm:check_everything_native@2";

#[derive(Debug, Facet)]
pub struct CheckEverythingArgs {
    /// Projection key glob or Minecraft-version glob; matrix defaults to the whole catalog.
    #[facet(default = "", args::named)]
    pub projection: String,
    /// Repeat to select stages. Defaults depend on sync, build, or matrix.
    #[facet(default, args::named)]
    pub stage: Vec<String>,
    /// Repository root, otherwise the containing Git checkout.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
    /// Verify the entire source catalog before building the selected family.
    #[facet(default = false, args::named)]
    pub check_all_projections: bool,
    /// Complete every selected stage, then fail the matrix if total elapsed time exceeds this limit.
    #[facet(default, args::named)]
    pub max_seconds: Option<u64>,
    /// Read-only projection checks in parallel. Defaults to the available CPU count.
    #[facet(default, args::named)]
    pub read_workers: Option<usize>,
    /// Maximum number of independent projections building or testing at once in matrix mode.
    #[facet(default = 1, args::named)]
    pub build_workers: usize,
    /// Explicit `JUnit` test selector for the optional junit stage.
    #[facet(default, args::named)]
    pub junit_filter: Option<String>,
    /// Candidate JAR basename in each projection's build/libs. Release builds may reuse a verified match. Use --fresh to require an unused name.
    #[facet(default, args::named)]
    pub output_name: Option<String>,
    /// Compare candidate JARs from one complete release family against this published download inventory.
    #[facet(default, args::named)]
    pub published_inventory: Option<PathBuf>,
    /// Exact `GameTest` selector. Unbounded visual/extended selection is refused.
    #[facet(default = "*", args::named)]
    pub headless_filter: String,
    /// Minimum free bytes on the projection drive before a mutable stage.
    #[facet(default = 2_000_000_000, args::named)]
    pub min_free_bytes: u64,
    /// Explicit native cache root for compile, package and `GameTest` stages.
    #[facet(default, args::named)]
    pub cache_root: Option<PathBuf>,
    /// Explicit JDK home for compile, package and `GameTest` stages.
    #[facet(default, args::named)]
    pub java_home: Option<PathBuf>,
    /// Print the selected manifest without executing or writing receipts.
    #[facet(default = false, args::named)]
    pub plan_only: bool,
    /// Require a clean JAR destination for fresh image qualification. Every stage executes on each run.
    #[facet(default = false, args::named)]
    pub fresh: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Stage {
    Sync,
    Check,
    Compile,
    Jar,
    Junit,
    Headless,
}

impl Stage {
    fn parse(text: &str) -> eyre::Result<Self> {
        match text.to_ascii_lowercase().as_str() {
            "sync" => Ok(Self::Sync),
            "check" => Ok(Self::Check),
            "compile" => Ok(Self::Compile),
            "jar" => Ok(Self::Jar),
            "junit" => Ok(Self::Junit),
            "headless" => Ok(Self::Headless),
            _ => {
                eyre::bail!(
                    "unknown stage {text:?}; use sync, check, compile, jar, junit, headless"
                );
            }
        }
    }
    const fn label(self) -> &'static str {
        match self {
            Self::Sync => "sync",
            Self::Check => "check",
            Self::Compile => "compile",
            Self::Jar => "jar",
            Self::Junit => "junit",
            Self::Headless => "headless",
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum RunMode {
    Sync,
    Build,
    Matrix,
}

#[derive(Clone, Debug, Facet)]
struct Manifest {
    schema: String,
    projections: Vec<String>,
    stages: Vec<String>,
    source_check_projections: Vec<String>,
    read_workers: usize,
    mutable_workers: usize,
    junit_filter: Option<String>,
    output_name: Option<String>,
    published_inventory: Option<String>,
    headless_filter: String,
    state_root: String,
    fresh: bool,
}

#[derive(Clone, Debug, Facet)]
struct Receipt {
    schema: String,
    projection: String,
    stage: String,
    identity: String,
    status: String,
    reason: String,
    inputs: BTreeMap<String, String>,
    started_utc: String,
    ended_utc: String,
    exit_code: Option<i32>,
    log: String,
    artifact_path: Option<String>,
}

#[derive(Clone, Debug, Facet)]
struct JarPreservation {
    schema: String,
    projection: String,
    source: String,
    retained: String,
    recorded_utc: String,
}

#[derive(Clone, Debug, Facet)]
struct Row {
    projection: String,
    stage: String,
    status: String,
    reason: String,
    receipt: Option<String>,
    identity: Option<String>,
}

#[derive(Clone, Debug, Facet)]
struct Summary {
    schema: String,
    manifest: Manifest,
    rows: Vec<Row>,
    elapsed_ms: u64,
    max_seconds: Option<u64>,
    time_limit_exceeded: bool,
    jar_distance: Option<super::source::catalog_release_distance::DistanceReport>,
    passed: usize,
    reused: usize,
    failed: usize,
    blocked: usize,
    skipped: usize,
    #[facet(rename = "summary_path")]
    path: String,
}

struct MatrixInputs {
    catalog: Arc<CoreCatalog>,
    snapshot: OnceLock<Result<CatalogProjectMetadata, String>>,
}

impl MatrixInputs {
    fn snapshot(&self) -> Result<&CatalogProjectMetadata> {
        self.snapshot
            .get_or_init(|| {
                CatalogProjectMetadata::load_shared(Arc::clone(&self.catalog))
                    .map_err(|error| format!("{error:#}"))
            })
            .as_ref()
            .map_err(|error| eyre::eyre!("{error}"))
    }
}

struct TargetPipeline<'a> {
    key: &'a str,
    native: OnceCell<Result<PreparedProjection, String>>,
}

impl<'a> TargetPipeline<'a> {
    fn new(key: &'a str) -> Self {
        Self {
            key,
            native: OnceCell::new(),
        }
    }

    fn native(
        &self,
        ctx: &ContextState<'_>,
        cancel: &CancellationToken,
    ) -> Result<&PreparedProjection> {
        self.native
            .get_or_init(|| {
                (|| -> Result<_> {
                    PreparedProjection::new(
                        ctx.inputs.snapshot()?,
                        self.key,
                        build_options(ctx, self.key)?,
                        !ctx.fresh,
                        cancel,
                    )
                })()
                .map_err(|error| format!("{error:#}"))
            })
            .as_ref()
            .map_err(|error| eyre::eyre!("{error}"))
    }
}

struct ContextState<'a> {
    selected: &'a [String],
    junit: OnceLock<Result<Option<Arc<JunitAuthority>>, String>>,
    inputs: &'a MatrixInputs,
    catalog: &'a CoreCatalog,
    homes: &'a InvocationHomes,
    state_root: PathBuf,
    filter: String,
    junit_filter: Option<String>,
    output_name: Option<String>,
    java_home: Option<PathBuf>,
    cache_root: Option<PathBuf>,
    min_free_bytes: u64,
    fresh: bool,
    run_id: String,
    checks: BTreeMap<String, Result<ProjectionCounts>>,
    checks_started: String,
    checks_ended: String,
}

impl CheckEverythingArgs {
    /// Run the selected catalog stages and publish durable operation receipts.
    ///
    /// # Errors
    /// Rejects invalid selection, inaccessible checked inputs, lock contention, or receipt I/O.
    pub fn invoke_in(
        self,
        cancellation: &CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> eyre::Result<CliOutput> {
        self.invoke_mode(cancellation, invocation_dir, homes, RunMode::Matrix)
    }

    /// Run the ordinary incremental sync path with the same durable stage engine.
    ///
    /// # Errors
    /// Rejects invalid selection, inaccessible checked inputs, lock contention, or receipt I/O.
    pub fn invoke_sync_in(
        self,
        cancellation: &CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> eyre::Result<CliOutput> {
        self.invoke_mode(cancellation, invocation_dir, homes, RunMode::Sync)
    }

    /// Run strict source checking, incremental compilation, and create-only packaging.
    ///
    /// # Errors
    /// Rejects invalid selection, inaccessible checked inputs, lock contention, or receipt I/O.
    pub fn invoke_build_in(
        self,
        cancellation: &CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> eyre::Result<CliOutput> {
        self.invoke_mode(cancellation, invocation_dir, homes, RunMode::Build)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "selection, guarded scheduling and summary publication form one command boundary"
    )]
    fn invoke_mode(
        self,
        cancellation: &CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
        mode: RunMode,
    ) -> eyre::Result<CliOutput> {
        ensure!(
            mode == RunMode::Matrix || !self.fresh,
            "--fresh is only valid for matrix"
        );
        let read_workers = self.read_workers.unwrap_or(homes.available_parallelism());
        ensure!(read_workers > 0, "--read-workers must be positive");
        let started = Instant::now();
        ensure!(
            self.max_seconds
                .is_none_or(|limit| mode == RunMode::Matrix && limit > 0),
            "--max-seconds requires a matrix and a positive time limit"
        );
        let inputs = MatrixInputs {
            catalog: Arc::new(CoreCatalog::load_for_invocation_with_app_home(
                self.repo_root.as_deref(),
                invocation_dir,
                homes.app_home(),
            )?),
            snapshot: OnceLock::new(),
        };
        let catalog = &inputs.catalog;
        let root = catalog.repo_root.as_path();

        let selected = select_keys(
            &catalog.catalog.0,
            selection_pattern(&self.projection, mode)?,
        )?;
        let stages = selected_stages(&self.stage, mode)?;
        ensure!(self.build_workers > 0, "--build-workers must be positive");
        let build_workers = self.build_workers.min(selected.len());
        let distance = if let Some(published_inventory) = self.published_inventory {
            use crate::source_projection::projection_definition::SUPPORTED_TARGETS;
            use crate::source_projection::projection_environment::ProjectionEnvironment;
            let same_release_family = selected.iter().all(|key| {
                key.split_once('/')
                    .is_some_and(|(family, _)| family == self.projection)
                    && catalog
                        .catalog
                        .entry(key)
                        .is_ok_and(|entry| entry.environment == ProjectionEnvironment::Release)
            });
            ensure!(
                mode == RunMode::Matrix
                    && selected.len() == SUPPORTED_TARGETS.len()
                    && same_release_family,
                "--published-inventory needs a complete plain release family"
            );
            let output_name = self
                .output_name
                .clone()
                .ok_or_else(|| eyre::eyre!("--published-inventory requires --output-name"))?;
            Some(super::source::catalog_release_distance::JarDistanceArgs {
                repo_root: root.to_owned(),
                family: self.projection.clone(),
                published_inventory,
                output_name,
                jobs: build_workers,
            })
        } else {
            None
        };
        ensure!(
            mode == RunMode::Matrix || self.build_workers == 1,
            "--build-workers applies to matrix"
        );
        ensure!(
            !stages.contains(&Stage::Junit)
                || self
                    .junit_filter
                    .as_deref()
                    .is_some_and(|value| !value.trim().is_empty()),
            "--stage junit requires an explicit --junit-filter"
        );
        ensure!(
            self.output_name.is_none() || stages.contains(&Stage::Jar),
            "--output-name requires the jar stage"
        );
        preflight_named_jar_output_name(self.output_name.as_deref())?;
        let cache_root = resolve_native_cache_path(root, None, homes.available_cache_home());
        let state_root = cache_root.join("check-everything-native");
        ensure!(
            !self.check_all_projections
                || (mode == RunMode::Matrix && stages.contains(&Stage::Check)),
            "--check-all-projections requires a matrix check stage"
        );
        let check_keys = if self.check_all_projections {
            catalog.catalog.0.keys().cloned().collect()
        } else if stages.contains(&Stage::Check) {
            selected.clone()
        } else {
            Vec::new()
        };
        let manifest = Manifest {
            source_check_projections: check_keys.clone(),
            schema: SCHEMA.to_owned(),
            projections: selected.clone(),
            stages: stages
                .iter()
                .map(|stage| stage.label().to_owned())
                .collect(),
            read_workers: read_workers.min(check_keys.len()),
            mutable_workers: build_workers,
            junit_filter: self.junit_filter.clone(),
            output_name: self.output_name.clone(),
            published_inventory: distance.as_ref().map(|args| {
                invocation_dir
                    .join(&args.published_inventory)
                    .display()
                    .to_string()
            }),
            headless_filter: self.headless_filter.clone(),
            state_root: state_root.display().to_string(),
            fresh: self.fresh,
        };
        if self.plan_only {
            return Ok(CliOutput::facet(manifest));
        }
        let distance = distance
            .map(|args| -> Result<_> {
                let inventory = args.read_inventory(invocation_dir)?;
                Ok((args, inventory))
            })
            .transpose()?;
        fs::create_dir_all(&state_root)?;
        let _mutation_lock = if stages.iter().any(|stage| *stage != Stage::Check) {
            let worktree = dunce::canonicalize(root)?;
            let digest = sha256(worktree.as_os_str().as_encoded_bytes());
            let policy = ArtifactLockWaitPolicy::default()
                .with_max_wait(Duration::from_secs(30))
                .with_cancellation(cancellation.clone());
            Some(ArtifactLock::acquire_with_policy(
                state_root.join(format!("worktree-{}.lock", &digest[7..23])),
                "check-everything",
                &policy,
            )?)
        } else {
            None
        };
        let reservation = tempfile::Builder::new()
            .prefix(&format!("{}-{}-", stamp(), process_id()))
            .tempfile_in(&state_root)?;
        let run_id = reservation
            .path()
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| eyre::eyre!("matrix run identifier is not UTF-8"))?
            .to_owned();
        let checks_started = stamp();
        let checks = if stages.contains(&Stage::Check) {
            inputs
                .snapshot()
                .and_then(|metadata| {
                    verify_selected(metadata, &check_keys, read_workers, cancellation)
                })
                .unwrap_or_else(|error| {
                    let reason = format!("{error:#}");
                    check_keys
                        .iter()
                        .map(|key| (key.clone(), Err(eyre::eyre!("{reason}"))))
                        .collect()
                })
        } else {
            BTreeMap::new()
        };
        let ctx = ContextState {
            selected: &selected,
            junit: OnceLock::new(),
            checks_started,
            checks_ended: stamp(),
            inputs: &inputs,
            catalog,
            homes,
            state_root: state_root.clone(),
            filter: self.headless_filter,
            junit_filter: self.junit_filter,
            output_name: self.output_name,
            java_home: self.java_home.map(|path| invocation_dir.join(path)),
            cache_root: self.cache_root.map(|path| invocation_dir.join(path)),
            min_free_bytes: self.min_free_bytes,
            fresh: self.fresh,
            run_id,
            checks,
        };
        let mut rows = Vec::new();
        if mode == RunMode::Matrix {
            if stages.contains(&Stage::Check) {
                rows.extend(check_keys.iter().map(|key| match ctx.checks.get(key) {
                    Some(Ok(counts)) => row(
                        key,
                        Stage::Check,
                        "passed",
                        &format!("selected={}, omitted={}", counts.selected, counts.omitted),
                        None,
                        Some(ctx.run_id.clone()),
                    ),
                    Some(Err(error)) => row(
                        key,
                        Stage::Check,
                        "failed",
                        &format!("{error:#}"),
                        None,
                        Some(ctx.run_id.clone()),
                    ),
                    None => row(
                        key,
                        Stage::Check,
                        "failed",
                        &format!("matrix result missing for {key}"),
                        None,
                        Some(ctx.run_id.clone()),
                    ),
                }));
            }

            let parent = tracing::Span::current();
            let run_target = |key: &String| {
                let target = TargetPipeline::new(key);
                let _span = tracing::info_span!(parent: &parent, "matrix_target", projection = key)
                    .entered();
                let checked = !rows
                    .iter()
                    .any(|row| row.projection == *key && row.stage == "check" && !is_success(row));
                run_target_stages(&ctx, &target, &stages, checked, cancellation)
            };
            // A build can enter Rayon itself. Dedicated lanes keep the bound on
            // live build contexts and JVMs even when a nested Rayon job yields.
            let next = AtomicUsize::new(0);
            let mut indexed = thread::scope(|scope| -> Result<Vec<_>> {
                let mut lanes = Vec::new();
                for _ in 0..build_workers {
                    lanes.push(scope.spawn(|| {
                        let mut completed = Vec::new();
                        loop {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            let Some(key) = selected.get(i) else { break };
                            completed.push((i, run_target(key)));
                        }
                        completed
                    }));
                }
                let mut completed = Vec::with_capacity(selected.len());
                for lane in lanes {
                    completed.extend(lane.join().map_err(|payload| {
                        let message = payload
                            .downcast_ref::<String>()
                            .map(String::as_str)
                            .or_else(|| payload.downcast_ref::<&str>().copied());
                        message.map_or_else(
                            || eyre::eyre!("matrix worker panicked"),
                            |message| eyre::eyre!("matrix worker panicked: {message}"),
                        )
                    })?);
                }
                Ok(completed)
            })?;
            indexed.sort_unstable_by_key(|(index, _)| *index);
            rows.extend(indexed.into_iter().flat_map(|(_, rows)| rows));
        } else {
            let mut stopped = false;
            for key in &selected {
                let target = TargetPipeline::new(key);
                for stage in &stages {
                    if stopped {
                        rows.push(skipped(key, *stage, "stopped after first failed stage"));
                        continue;
                    }
                    let result = run_one(&ctx, &target, *stage, cancellation);
                    stopped = !is_success(&result);
                    rows.push(result);
                }
            }
        }

        let jar_distance = distance
            .map(|(args, inventory)| {
                let packaged = rows
                    .iter()
                    .filter(|row| row.stage == "jar" && is_success(row))
                    .map(|row| row.projection.as_str())
                    .collect();
                args.compare(catalog, &inventory, Some(&packaged), cancellation)
            })
            .transpose()?;
        let distance_failures = jar_distance
            .as_ref()
            .map_or(0, |report| report.failures.len());
        let elapsed = started.elapsed();
        let time_limit_exceeded = self
            .max_seconds
            .is_some_and(|limit| elapsed > Duration::from_secs(limit));
        let mut summary = Summary {
            elapsed_ms: u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
            max_seconds: self.max_seconds,
            time_limit_exceeded,
            jar_distance,
            schema: SCHEMA.to_owned(),
            manifest,
            passed: count(&rows, "passed"),
            reused: count(&rows, "reused"),
            failed: count(&rows, "failed"),
            blocked: count(&rows, "blocked"),
            skipped: count(&rows, "skipped"),
            rows,
            path: String::new(),
        };
        let runs = state_root.join("runs");
        fs::create_dir_all(&runs)?;
        let path = runs.join(format!("summary-{}.json", ctx.run_id));
        summary.path = path.display().to_string();
        write_new_json(&path, &summary)?;
        let exit = u8::from(
            time_limit_exceeded
                || summary.failed + summary.blocked + summary.skipped + distance_failures > 0,
        );
        Ok(CliOutput::facet_with_status(summary, exit))
    }
}

fn select_keys(
    catalog: &BTreeMap<String, ProjectionDefinition>,
    selector: &str,
) -> eyre::Result<Vec<String>> {
    let pattern = glob::Pattern::new(selector)?;
    let keys = catalog
        .iter()
        .filter(|(key, entry)| {
            pattern.matches(key)
                || key
                    .split_once('/')
                    .is_some_and(|(family, _)| family == selector)
                || (!selector.contains('/')
                    && (pattern.matches(&entry.minecraft_version)
                        || key
                            .rsplit_once("/mc-")
                            .is_some_and(|(_, version)| pattern.matches(version))))
        })
        .map(|(key, _)| key.clone())
        .collect::<Vec<_>>();
    ensure!(
        !keys.is_empty(),
        "no catalog projection or Minecraft version matches {selector:?}\n\nAvailable projections:\n{}",
        ProjectionDefinitions::format_available_keys(catalog.keys().map(String::as_str))
    );
    Ok(keys)
}

fn selection_pattern(projection: &str, mode: RunMode) -> eyre::Result<&str> {
    if projection.is_empty() {
        ensure!(
            mode == RunMode::Matrix,
            "sync and build require an explicit --projection selector"
        );
        Ok("*")
    } else {
        Ok(projection)
    }
}

fn selected_stages(values: &[String], mode: RunMode) -> eyre::Result<Vec<Stage>> {
    let requested = if values.is_empty() {
        match mode {
            RunMode::Sync => vec!["sync"],
            RunMode::Build => vec!["check", "compile", "jar"],
            RunMode::Matrix => vec!["check", "compile", "jar", "headless"],
        }
    } else {
        values.iter().map(String::as_str).collect()
    };
    let mut stages = Vec::new();
    for stage in [
        Stage::Sync,
        Stage::Check,
        Stage::Compile,
        Stage::Jar,
        Stage::Junit,
        Stage::Headless,
    ] {
        if requested
            .iter()
            .any(|value| Stage::parse(value).ok() == Some(stage))
        {
            stages.push(stage);
        }
    }
    for value in requested {
        Stage::parse(value)?;
    }
    ensure!(
        mode == RunMode::Sync || !stages.contains(&Stage::Sync),
        "use the top-level sync command for source generation"
    );
    ensure!(
        mode != RunMode::Sync || stages == [Stage::Sync],
        "sync performs only guarded source generation"
    );
    Ok(stages)
}

fn is_plain(key: &str) -> bool {
    key.starts_with("sfm-4.34.0/mc-") || key.starts_with("sfm-4.35.0/mc-")
}
fn is_success(row: &Row) -> bool {
    row.status == "passed" || row.status == "reused"
}
fn count(rows: &[Row], status: &str) -> usize {
    rows.iter().filter(|row| row.status == status).count()
}
fn stamp() -> String {
    chrono::Utc::now().format("%Y%m%dT%H%M%S%.3fZ").to_string()
}
fn skipped(key: &str, stage: Stage, reason: &str) -> Row {
    row(key, stage, "skipped", reason, None, None)
}
fn row(
    key: &str,
    stage: Stage,
    status: &str,
    reason: &str,
    receipt: Option<String>,
    identity: Option<String>,
) -> Row {
    Row {
        projection: key.to_owned(),
        stage: stage.label().to_owned(),
        status: status.to_owned(),
        reason: reason.to_owned(),
        receipt,
        identity,
    }
}

fn run_target_stages(
    ctx: &ContextState<'_>,
    target: &TargetPipeline<'_>,
    stages: &[Stage],
    checked: bool,
    cancellation: &CancellationToken,
) -> Vec<Row> {
    let key = target.key;
    let stages: Vec<_> = stages
        .iter()
        .copied()
        .filter(|stage| *stage != Stage::Check)
        .collect();
    let mut rows = Vec::with_capacity(stages.len());
    let mut prerequisite = (!checked).then_some("source check did not pass");
    let candidate = ctx.output_name.is_some();
    let mut allow_shared = true;
    while rows.len() < stages.len() {
        let remaining = &stages[rows.len()..];
        let stage = remaining[0];
        if let Some(reason) = prerequisite {
            rows.extend(remaining.iter().map(|&stage| skipped(key, stage, reason)));
            break;
        }
        let mut first = Some(StartedStage::open(ctx, key, stage));
        let eligible = remaining.iter().all(|stage| match stage {
            Stage::Compile | Stage::Jar => candidate,
            Stage::Junit | Stage::Headless => true,
            Stage::Sync | Stage::Check => false,
        });
        if allow_shared
            && eligible
            && remaining.len() > 1
            && first
                .as_ref()
                .is_some_and(|started| started.as_ref().is_ok_and(|s| s.preflight.is_ok()))
        {
            let mut pending = Vec::new();
            let shared = target.native(ctx, cancellation).and_then(|native| {
                let output = ctx
                    .output_name
                    .as_deref()
                    .filter(|_| remaining.contains(&Stage::Jar));
                native.with_compiled(output, cancellation, |compiled| {
                    for &stage in remaining {
                        let started = first
                            .take()
                            .unwrap_or_else(|| StartedStage::open(ctx, key, stage));
                        let result = started.and_then(|started| {
                            execute_one(ctx, target, stage, cancellation, started, Some(compiled))
                        });
                        let passed = result
                            .as_ref()
                            .is_ok_and(|(_, receipt)| receipt.status == "passed");
                        pending.push((stage, result));
                        if !passed {
                            break;
                        }
                    }
                })
            });
            // A checked NeoForm consumer can still fail its final image/source recheck.
            // Publish terminal receipts after the owner accepts the entire callback.
            let guard_error = shared.as_ref().err().map(|err| format!("{err:#}"));
            if !pending.is_empty() {
                for (stage, result) in pending {
                    let row = finish_stage(key, stage, result, guard_error.as_deref());
                    if stage == Stage::Compile && !is_success(&row) {
                        prerequisite = Some("compile did not pass");
                    }
                    rows.push(row);
                }
                // Failed package/test output may be partial. Reenter the ordinary
                // path for subsequent independent witnesses after dropping all holds.
                allow_shared = false;
                continue;
            }
            if let Some(reason) = guard_error {
                tracing::debug!(projection = key, %reason, "shared build preparation failed; using individual stage admissions");
                allow_shared = false;
            }
        }
        let result = first
            .take()
            .unwrap_or_else(|| Err(eyre::eyre!("missing first-stage admission for {key}")))
            .and_then(|started| execute_one(ctx, target, stage, cancellation, started, None));
        let row = finish_stage(key, stage, result, None);
        if stage == Stage::Compile && !is_success(&row) {
            prerequisite = Some("compile did not pass");
        }
        rows.push(row);
    }
    rows
}

fn run_one(
    ctx: &ContextState<'_>,
    target: &TargetPipeline<'_>,
    stage: Stage,
    cancellation: &CancellationToken,
) -> Row {
    let key = target.key;
    let result = StartedStage::open(ctx, key, stage)
        .and_then(|started| execute_one(ctx, target, stage, cancellation, started, None));
    finish_stage(key, stage, result, None)
}

fn finish_stage(
    key: &str,
    stage: Stage,
    result: Result<(PathBuf, Receipt)>,
    guard_error: Option<&str>,
) -> Row {
    let result = match result.and_then(|(terminal, mut receipt)| {
        if let Some(reason) = guard_error.filter(|_| receipt.status == "passed") {
            receipt.status = "failed".into();
            receipt.reason = reason.to_owned();
            receipt.exit_code = Some(1);
            receipt.artifact_path = None;
            receipt.ended_utc = stamp();
            writeln!(
                OpenOptions::new().append(true).open(&receipt.log)?,
                "{reason}"
            )?;
        }
        write_new_json(&terminal, &receipt)?;
        Ok(row(
            key,
            stage,
            &receipt.status,
            &receipt.reason,
            Some(terminal.display().to_string()),
            Some(receipt.identity),
        ))
    }) {
        Ok(row) => row,
        Err(error) => row(key, stage, "failed", &format!("{error:#}"), None, None),
    };
    tracing::info!(
        projection = key,
        stage = stage.label(),
        status = result.status,
        reason = result.reason,
        "matrix stage finished"
    );
    result
}

struct StartedStage {
    project: PathBuf,
    terminal: PathBuf,
    started: String,
    log_path: PathBuf,
    log: fs::File,
    preflight: Result<()>,
}

impl StartedStage {
    fn open(ctx: &ContextState<'_>, key: &str, stage: Stage) -> Result<Self> {
        let project = ctx
            .catalog
            .repo_root
            .join(ctx.catalog.catalog.project_dir(key)?);
        let dir = ctx
            .state_root
            .join("receipts")
            .join(key.replace('/', "_"))
            .join(stage.label());
        fs::create_dir_all(&dir)?;
        let path = |suffix: &str| dir.join(format!("{}.{suffix}", ctx.run_id));
        let started = if stage == Stage::Check {
            ctx.checks_started.clone()
        } else {
            stamp()
        };
        let log_path = path("result.log");
        let log = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&log_path)?;
        let preflight = stage_preflight(ctx, key, &project, stage);
        Ok(Self {
            project,
            terminal: path("receipt.json"),
            started,
            log_path,
            log,
            preflight,
        })
    }
}

#[tracing::instrument(level = "info", skip_all, fields(projection = target.key, stage = stage.label()))]
fn execute_one(
    ctx: &ContextState<'_>,
    target: &TargetPipeline<'_>,
    stage: Stage,
    cancellation: &CancellationToken,
    started: StartedStage,
    compiled: Option<&mut CompiledProjection<'_, '_>>,
) -> Result<(PathBuf, Receipt)> {
    let key = target.key;
    let _watchdog = DurationWatchdogGuard::start(
        format!("matrix {} ({key})", stage.label()),
        expected_duration_for_stage(stage.label()),
    );
    let StartedStage {
        project,
        terminal,
        started,
        log_path,
        mut log,
        preflight,
    } = started;
    let (status, detail, code, artifact) = match preflight {
        Err(error) => ("blocked", format!("{error:#}"), None, None),
        Ok(()) => match invoke_stage(ctx, target, &project, stage, cancellation, compiled) {
            Ok((output, artifact)) => {
                let code = output.exit_code();
                output.emit_to(&mut log, Some(OutputFormat::Json), false)?;
                if code == 0 {
                    ("passed", String::new(), Some(0), artifact)
                } else {
                    (
                        "failed",
                        format!("native operation returned {code}"),
                        Some(i32::from(code)),
                        artifact,
                    )
                }
            }
            Err(error) => ("failed", format!("{error:#}"), Some(1), None),
        },
    };
    if !detail.is_empty() {
        writeln!(log, "{detail}")?;
    }
    let mut inputs = BTreeMap::from([("stage".to_owned(), stage.label().to_owned())]);
    if let Some(name) = ctx.output_name.as_ref().filter(|_| stage == Stage::Jar) {
        inputs.insert("output_name".to_owned(), name.clone());
    }
    if let Some(filter) = ctx.junit_filter.as_ref().filter(|_| stage == Stage::Junit) {
        inputs.insert("selector".to_owned(), filter.clone());
    }
    if stage == Stage::Headless {
        inputs.insert("selector".to_owned(), ctx.filter.clone());
    }
    let receipt = Receipt {
        schema: SCHEMA.to_owned(),
        projection: key.to_owned(),
        stage: stage.label().to_owned(),
        identity: ctx.run_id.clone(),
        status: status.to_owned(),
        reason: detail.clone(),
        inputs,
        started_utc: started,
        ended_utc: if stage == Stage::Check {
            ctx.checks_ended.clone()
        } else {
            stamp()
        },
        exit_code: code,
        log: log_path.display().to_string(),
        artifact_path: artifact.map(|p| p.display().to_string()),
    };
    Ok((terminal, receipt))
}

fn stage_preflight(ctx: &ContextState<'_>, key: &str, project: &Path, stage: Stage) -> Result<()> {
    if !matches!(stage, Stage::Check | Stage::Sync) && ctx.min_free_bytes > 0 {
        let free = free_bytes(project)?;
        ensure!(
            free >= ctx.min_free_bytes,
            "free space {free} below {} bytes",
            ctx.min_free_bytes
        );
    }
    ensure!(
        !matches!(stage, Stage::Compile | Stage::Jar)
            || !is_plain(key)
            || ctx.output_name.is_some(),
        "use --output-name for a catalog candidate JAR"
    );
    ensure!(
        stage != Stage::Headless
            || ctx.filter != "*"
            || !(key.contains("extended") || key.contains("visual")),
        "manual visual GameTest may be selected; supply a bounded --headless-filter"
    );
    Ok(())
}

impl ContextState<'_> {
    fn junit_authority(&self, cancel: &CancellationToken) -> Result<Option<Arc<JunitAuthority>>> {
        self.junit
            .get_or_init(|| {
                JunitAuthority::capture(
                    self.catalog.repo_root.as_path(),
                    self.selected.iter().map(String::as_str),
                    self.cache_root.as_deref(),
                    cancel,
                )
                .map_err(|error| format!("{error:#}"))
            })
            .as_ref()
            .cloned()
            .map_err(|error| eyre::eyre!("{error}"))
    }
}

fn build_options(ctx: &ContextState<'_>, key: &str) -> Result<BuildOptions> {
    Ok(BuildOptions {
        app_home: ctx.homes.app_home().clone(),
        host: ctx.homes.host().clone(),
        java_trust: ctx.homes.java_trust().clone(),
        cache_home: ctx.homes.available_cache_home().cloned(),
        selection: BuildSelection::Projection {
            repo_root: ctx.catalog.repo_root.clone(),
            projections: vec![ProjectionName::parse(key)?],
        },
        cache_root: ctx.cache_root.clone(),
        refresh: false,
        skip_source_checks: false,
        explain_rebuild: false,
        plan_json: None,
        output_name: None,
        java_home: ctx.java_home.clone(),
        dry_run: false,
        allow_local_artifact_cache: false,
        artifact_sources: Vec::new(),
        require_portable_artifacts: false,
        error_action: ErrorAction::default(),
        parallelism: Parallelism::default(),
        wait_for_build_lock: false,
        mode: BuildMode::Build,
    })
}

fn invoke_stage(
    ctx: &ContextState<'_>,
    target: &TargetPipeline<'_>,
    project: &Path,
    stage: Stage,
    cancellation: &CancellationToken,
    mut compiled: Option<&mut CompiledProjection<'_, '_>>,
) -> Result<(CliOutput, Option<PathBuf>)> {
    let key = target.key;
    cancellation.bail_if_cancelled()?;
    let mut native = |operation: ProjectionOperation<'_>, output_name: Option<&str>| match compiled
        .as_deref_mut()
    {
        Some(compiled) => compiled.invoke(operation),
        None => target
            .native(ctx, cancellation)?
            .invoke(operation, output_name, cancellation),
    };
    match stage {
        Stage::Check => {
            let counts = ctx
                .checks
                .get(key)
                .ok_or_else(|| eyre::eyre!("matrix result missing for {key}"))?
                .as_ref()
                .map_err(|error| eyre::eyre!("{error:#}"))?;
            Ok((
                CliOutput::facet(BTreeMap::from([
                    ("selected", counts.selected),
                    ("omitted", counts.omitted),
                ])),
                None,
            ))
        }
        Stage::Headless => {
            native(
                ProjectionOperation::Run(
                    RunKind::GameTestServer,
                    &RunOptions {
                        game_test_filter: Some(ctx.filter.clone()),
                        ..Default::default()
                    },
                ),
                None,
            )?;
            Ok((CliOutput::facet("GameTest server passed"), None))
        }
        Stage::Junit => {
            let filter = ctx.junit_filter.clone();
            native(
                ProjectionOperation::Test(&RunTestOptions {
                    authority: ctx.junit_authority(cancellation)?,
                    executable: ctx.homes.executable().clone(),
                    action: RunTestAction::Run,
                    filter,
                    ..Default::default()
                }),
                None,
            )?;
            Ok((CliOutput::facet("JUnit passed"), None))
        }
        Stage::Compile if ctx.output_name.is_some() => {
            native(
                ProjectionOperation::Test(&RunTestOptions {
                    authority: ctx.junit_authority(cancellation)?,
                    executable: ctx.homes.executable().clone(),
                    action: RunTestAction::Compile,
                    ..Default::default()
                }),
                None,
            )?;
            Ok((CliOutput::facet("Compilation passed"), None))
        }
        Stage::Jar if ctx.output_name.is_some() => {
            let name = ctx
                .output_name
                .as_ref()
                .ok_or_else(|| eyre::eyre!("missing candidate JAR name"))?;
            fs::create_dir_all(project.join("build/libs"))?;
            native(ProjectionOperation::Build, Some(name))?;
            let artifact = project.join("build/libs").join(name);
            ensure!(
                artifact.is_file(),
                "candidate JAR missing after packaging: {}",
                artifact.display()
            );
            Ok((CliOutput::facet("Candidate JAR built"), Some(artifact)))
        }
        Stage::Sync | Stage::Compile | Stage::Jar => {
            invoke_source_stage(ctx, project, stage, key, cancellation)
        }
    }
}

fn invoke_source_stage(
    ctx: &ContextState<'_>,
    project: &Path,
    stage: Stage,
    key: &str,
    cancellation: &CancellationToken,
) -> Result<(CliOutput, Option<PathBuf>)> {
    let selection = CoreProjectSelectionArgs {
        repo_root: Some(ctx.catalog.repo_root.as_path().to_owned()),
        projection: key.to_owned(),
    };
    let command = match stage {
        Stage::Sync => CoreProjectCommand::Sync(selection),
        Stage::Compile | Stage::Jar => {
            let args = CoreProjectCompileArgs {
                project: selection,
                dependency_profile: Some("rust-toolchain".to_owned()),
                java_home: ctx.java_home.clone(),
                cache_root: ctx.cache_root.clone(),
                isolated_project_cache: None,
                rebuild_shared_mcp: false,
                output_name: (stage == Stage::Jar)
                    .then(|| ctx.output_name.clone())
                    .flatten(),
                explain_rebuild: false,
                wait_for_build_lock: false,
            };
            if stage == Stage::Compile {
                CoreProjectCommand::Compile(args)
            } else {
                if ctx.output_name.is_none() {
                    preserve_generated_jar(
                        &ctx.state_root,
                        key,
                        &project.join("build/libs"),
                        &ctx.run_id,
                        ctx.fresh,
                    )?;
                }
                CoreProjectCommand::Jar(args)
            }
        }
        Stage::Check | Stage::Junit | Stage::Headless => unreachable!("source stage dispatch"),
    };
    let output = CoreProjectArgs { command }.invoke_in(cancellation, project, ctx.homes)?;
    let artifact = if stage == Stage::Jar && output.exit_code() == 0 {
        let libs = project.join("build/libs");
        let jars = if let Some(name) = &ctx.output_name {
            vec![libs.join(name)]
        } else {
            generated_jars(&libs)?
        };
        let [jar] = jars.as_slice() else {
            eyre::bail!("expected one generated JAR in {}", project.display());
        };
        ensure!(jar.is_file(), "generated JAR is missing: {}", jar.display());
        Some(jar.clone())
    } else {
        None
    };
    Ok((output, artifact))
}

fn preserve_generated_jar(
    state_root: &Path,
    key: &str,
    libs: &Path,
    run_id: &str,
    fresh: bool,
) -> Result<Option<PathBuf>> {
    let jars = generated_jars(libs)?;
    ensure!(
        jars.len() <= 1,
        "multiple canonical generated JARs in {}",
        libs.display()
    );
    let Some(source) = jars.into_iter().next() else {
        return Ok(None);
    };
    ensure!(
        !fresh,
        "fresh JAR validation requires a clean destination: {}",
        source.display()
    );
    let name = source
        .file_name()
        .ok_or_else(|| eyre::eyre!("generated JAR has no filename"))?
        .to_string_lossy();
    let retained = libs.join(format!("{name}.pre-native-{run_id}"));
    ensure!(
        !retained.exists(),
        "retained JAR collision: {}",
        retained.display()
    );
    let manifests = state_root
        .join("preserved-jars")
        .join(key.replace('/', "_"));
    fs::create_dir_all(&manifests)?;
    write_new_json(
        &manifests.join(format!("{run_id}.json")),
        &JarPreservation {
            schema: SCHEMA.to_owned(),
            projection: key.to_owned(),
            source: source.display().to_string(),
            retained: retained.display().to_string(),
            recorded_utc: stamp(),
        },
    )?;
    fs::rename(&source, &retained)
        .wrap_err_with(|| format!("retaining {} at {}", source.display(), retained.display()))?;
    Ok(Some(retained))
}

fn generated_jars(dir: &Path) -> eyre::Result<Vec<PathBuf>> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    Ok(fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().ends_with("rust.jar"))
        })
        .collect())
}

fn write_new_json<T: for<'a> Facet<'a>>(path: &Path, value: &T) -> eyre::Result<()> {
    ensure!(!path.exists(), "receipt collision: {}", path.display());
    let temporary = path.with_extension(format!(
        "writing-{}-{}",
        process_id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    file.write_all(facet_json::to_string_pretty(value)?.as_bytes())?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    fs::rename(&temporary, path)?;
    Ok(())
}

#[cfg(windows)]
fn free_bytes(path: &Path) -> eyre::Result<u64> {
    #[link(name = "Kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            path: *const u16,
            available: *mut u64,
            total: *mut u64,
            free: *mut u64,
        ) -> i32;
    }
    let drive = path
        .ancestors()
        .last()
        .ok_or_else(|| eyre::eyre!("path has no drive"))?;
    let wide = drive
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let mut available = 0_u64;
    // SAFETY: the null-terminated path and output pointer remain live for this call.
    let ok =
        unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &raw mut available, null_mut(), null_mut()) };
    ensure!(ok != 0, "cannot measure free space for {}", path.display());
    Ok(available)
}
#[cfg(target_os = "linux")]
fn free_bytes(path: &Path) -> Result<u64> {
    let available = rustix::fs::statvfs(path)?;
    Ok(available.f_bavail.saturating_mul(available.f_frsize))
}

#[cfg(not(any(windows, target_os = "linux")))]
fn free_bytes(_path: &Path) -> eyre::Result<u64> {
    eyre::bail!("check-everything capacity preflight is not implemented on this OS")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_project_or_version_patterns() {
        let _type_check: Option<ProjectionDefinition> = None;
        let pattern = glob::Pattern::new("sfm-dev/*").unwrap();
        assert!(pattern.matches("sfm-dev/mc-1.21.1"));
        assert!(!pattern.matches("sfm-4.35.0/mc-1.21.1"));
    }

    #[test]
    fn everyday_commands_require_an_explicit_projection() {
        assert!(selection_pattern("", RunMode::Sync).is_err());
        assert!(selection_pattern("", RunMode::Build).is_err());
        assert_eq!(selection_pattern("", RunMode::Matrix).unwrap(), "*");
        assert_eq!(selection_pattern("*", RunMode::Build).unwrap(), "*");
    }

    #[test]
    fn final_guard_failure_is_recorded_before_a_stage_can_pass() -> Result<()> {
        let fixture = tempfile::tempdir()?;
        let path = fixture.path().join("receipt.json");
        let log = fixture.path().join("result.log");
        fs::write(&log, b"operation completed\n")?;
        let jar = fixture.path().join("candidate.jar");
        fs::write(&jar, b"fixture")?;
        let receipt = Receipt {
            schema: SCHEMA.into(),
            projection: "fixture".into(),
            stage: "jar".into(),
            identity: "run".into(),
            status: "passed".into(),
            reason: String::new(),
            inputs: BTreeMap::new(),
            started_utc: "start".into(),
            ended_utc: "end".into(),
            exit_code: Some(0),
            log: log.display().to_string(),
            artifact_path: Some(jar.display().to_string()),
        };
        let passing = fixture.path().join("passing.json");
        let row = finish_stage(
            "fixture",
            Stage::Jar,
            Ok((passing.clone(), receipt.clone())),
            None,
        );
        assert!(is_success(&row));
        let saved: Receipt = facet_json::from_slice(&fs::read(passing)?)?;
        assert_eq!(
            saved.artifact_path.as_deref().map(Path::new),
            Some(jar.as_path())
        );
        assert_eq!(Path::new(&saved.log), log);
        let row = finish_stage(
            "fixture",
            Stage::Jar,
            Ok((path.clone(), receipt)),
            Some("SDK ownership changed"),
        );
        assert!(!is_success(&row));
        let saved: Receipt = facet_json::from_slice(&fs::read(path)?)?;
        assert_eq!(saved.status, "failed");
        assert_eq!(saved.artifact_path, None);
        assert!(jar.is_file());
        assert_eq!(saved.exit_code, Some(1));
        assert_eq!(saved.reason, row.reason);
        assert!(fs::read_to_string(log)?.contains(&saved.reason));
        Ok(())
    }

    #[test]
    fn stage_selection_is_ordered_and_rejects_unknown() {
        assert_eq!(
            selected_stages(
                &["headless".to_owned(), "check".to_owned()],
                RunMode::Matrix,
            )
            .unwrap(),
            vec![Stage::Check, Stage::Headless]
        );
        assert_eq!(
            selected_stages(&["junit".to_owned()], RunMode::Matrix).unwrap(),
            [Stage::Junit]
        );
        assert!(selected_stages(&["graphics".to_owned()], RunMode::Matrix).is_err());
        assert_eq!(
            selected_stages(&[], RunMode::Sync).unwrap(),
            vec![Stage::Sync]
        );
        assert!(selected_stages(&["check".to_owned()], RunMode::Sync).is_err());
        assert!(selected_stages(&["sync".to_owned()], RunMode::Matrix).is_err());
        assert_eq!(
            selected_stages(&[], RunMode::Build).unwrap(),
            vec![Stage::Check, Stage::Compile, Stage::Jar]
        );
    }
}

#[cfg(test)]
mod resume_tests {
    use super::*;
    use crate::source_projection::projection_environment::ProjectionEnvironment;

    #[test]
    fn version_selection_uses_checked_catalog_entries() {
        let entries = BTreeMap::from([
            (
                "sfm-dev/mc-1.21.1".to_owned(),
                ProjectionDefinition {
                    oracle: None,
                    mod_version: crate::mod_version::ModVersion::parse("4.34.0").unwrap(),
                    minecraft_version: "1.21.1".to_owned(),
                    environment: ProjectionEnvironment::Dev,
                    features: Vec::new(),
                },
            ),
            (
                "sfm-dev/mc-1.20.4".to_owned(),
                ProjectionDefinition {
                    oracle: None,
                    mod_version: crate::mod_version::ModVersion::parse("4.34.0").unwrap(),
                    minecraft_version: "1.20.4".to_owned(),
                    environment: ProjectionEnvironment::Dev,
                    features: Vec::new(),
                },
            ),
            (
                "sfm-dev/mc-1.21.0".to_owned(),
                ProjectionDefinition {
                    oracle: None,
                    mod_version: crate::mod_version::ModVersion::parse("4.34.0").unwrap(),
                    minecraft_version: "1.21".to_owned(),
                    environment: ProjectionEnvironment::Dev,
                    features: Vec::new(),
                },
            ),
        ]);
        assert_eq!(
            select_keys(&entries, "1.21.*").unwrap(),
            ["sfm-dev/mc-1.21.0", "sfm-dev/mc-1.21.1"]
        );
        assert_eq!(
            select_keys(&entries, "sfm-dev/mc-1.20.*").unwrap(),
            ["sfm-dev/mc-1.20.4"]
        );
        assert_eq!(
            select_keys(&entries, "1.21.0").unwrap(),
            ["sfm-dev/mc-1.21.0"]
        );
        assert_eq!(select_keys(&entries, "sfm-dev").unwrap().len(), 3);
        let missing = select_keys(&entries, "../*")
            .expect_err("unmatched selector should fail")
            .to_string();
        assert!(missing.contains("Available projections:"), "{missing}");
        assert!(missing.contains("  sfm-dev/mc-1.20.4"), "{missing}");
        assert!(missing.contains("  sfm-dev/mc-1.21.0"), "{missing}");
        assert!(missing.contains("  sfm-dev/mc-1.21.1"), "{missing}");
    }

    #[test]
    fn packaging_preserves_prior_jar_without_reading_it_for_receipt_reuse() {
        let root = tempfile::tempdir().unwrap();
        let libs = root.path().join("build/libs");
        fs::create_dir_all(&libs).unwrap();
        let jar = libs.join("sfm-rust.jar");
        fs::write(&jar, b"previous package").unwrap();
        assert!(preserve_generated_jar(root.path(), "test/target", &libs, "one", true).is_err());
        assert!(jar.is_file());
        let retained = preserve_generated_jar(root.path(), "test/target", &libs, "two", false)
            .unwrap()
            .unwrap();
        assert_eq!(fs::read(retained).unwrap(), b"previous package");
        assert!(!jar.exists());
        assert!(
            root.path()
                .join("preserved-jars/test_target/two.json")
                .is_file()
        );
    }
}
