use super::context_state::ContextState;
use super::execution::execute_stages;
use super::manifest::Manifest;
use super::matrix_inputs::MatrixInputs;
use super::record_output::SCHEMA;
use super::record_output::stamp;
use super::record_output::write_new_json;
use super::row::Row;
use super::run_mode::RunMode;
use super::selection::select_keys;
use super::selection::selected_stages;
use super::selection::selection_pattern;
use super::stage::Stage;
use super::summary::Summary;
use crate::cli::InvocationHomes;
use crate::cli::output::CliOutput;
use crate::cli::source::catalog_release_distance::JarDistanceArgs;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use figue as args;
use sfm_build::jar_build::engine::preflight_named_jar_output_name;
use sfm_build::jar_build::engine::resolve_native_cache_path;
use sfm_core::artifact_lock::ArtifactLock;
use sfm_core::artifact_lock::ArtifactLockWaitPolicy;
use sfm_core::cancellation::CancellationToken;
use sfm_projection::core_catalog::CoreCatalog;
use sfm_projection::provenance::sha256;
use sfm_projection::verify_matrix::verify_selected;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::id as process_id;
use std::sync::Arc;
use std::sync::OnceLock;
use std::time::Duration;
use std::time::Instant;
use tempfile::Builder;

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
    /// Defaults to adaptive parallelism (2-4 lanes for compile/jar/junit, capped at 2 for headless).
    #[facet(default, args::named)]
    pub build_workers: Option<usize>,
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
    /// Allow dirty selected projection outputs during sync, optionally restricted to a repository-relative path.
    #[facet(default, args::named)]
    pub allow_dirty: Option<Option<String>>,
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
    ) -> Result<CliOutput> {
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
    ) -> Result<CliOutput> {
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
    ) -> Result<CliOutput> {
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
    ) -> Result<CliOutput> {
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
        let stages = selected_stages(&self.stage, mode)?;
        ensure!(
            self.allow_dirty.is_none() || stages.contains(&Stage::Sync),
            "--allow-dirty requires the sync stage"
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
        let requested_build_workers = self.build_workers;
        if let Some(workers) = requested_build_workers {
            ensure!(workers > 0, "--build-workers must be positive");
        }
        let default_build_workers = if mode == RunMode::Matrix {
            let cpu = homes.available_parallelism();
            if stages.contains(&Stage::Headless) {
                (cpu / 8).clamp(1, 2)
            } else {
                (cpu / 4).clamp(2, 4)
            }
        } else {
            1
        };
        let build_workers = requested_build_workers
            .unwrap_or(default_build_workers)
            .min(selected.len().max(1));
        let distance = if let Some(published_inventory) = self.published_inventory {
            use sfm_projection::projection_definition::SUPPORTED_TARGETS;
            use sfm_projection::projection_environment::ProjectionEnvironment;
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
            Some(JarDistanceArgs {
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
            mode == RunMode::Matrix || requested_build_workers.is_none(),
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
        let reservation = Builder::new()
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
            read_workers,
            allow_dirty: self.allow_dirty,
            run_id,
            checks,
        };
        let rows = execute_stages(
            &ctx,
            mode,
            &stages,
            &check_keys,
            build_workers,
            cancellation,
        )?;

        let jar_distance = distance
            .map(|(args, inventory)| {
                let packaged = rows
                    .iter()
                    .filter(|row| row.stage == "jar" && row.is_success())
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
            passed: Row::count_status(&rows, "passed"),
            reused: Row::count_status(&rows, "reused"),
            failed: Row::count_status(&rows, "failed"),
            blocked: Row::count_status(&rows, "blocked"),
            skipped: Row::count_status(&rows, "skipped"),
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

#[cfg(test)]
mod allow_dirty_tests {
    use crate::cli::Cli;
    use crate::cli::Command;
    use crate::cli::InvocationHomes;
    use sfm_core::cancellation::CancellationToken;
    use sfm_core::paths::AppHome;
    use sfm_core::paths::CacheHome;

    #[test]
    fn sync_parses_absent_bare_and_scoped_allow_dirty() {
        let absent = figue::from_slice::<Cli>(&["sync", "--projection", "*"])
            .into_result()
            .unwrap()
            .get_silent();
        let Command::Sync(args) = absent.command else {
            panic!("expected sync command");
        };
        assert_eq!(args.allow_dirty, None);

        let bare = figue::from_slice::<Cli>(&["sync", "--projection", "*", "--allow-dirty"])
            .into_result()
            .unwrap()
            .get_silent();
        let Command::Sync(args) = bare.command else {
            panic!("expected sync command");
        };
        assert_eq!(args.allow_dirty, Some(None));

        let scoped = figue::from_slice::<Cli>(&[
            "sync",
            "--projection",
            "*",
            "--allow-dirty",
            "platform/minecraft/projections/sfm-4.35.0",
        ])
        .into_result()
        .unwrap()
        .get_silent();
        let Command::Sync(args) = scoped.command else {
            panic!("expected sync command");
        };
        assert_eq!(
            args.allow_dirty,
            Some(Some("platform/minecraft/projections/sfm-4.35.0".to_owned()))
        );
    }

    #[test]
    fn matrix_rejects_allow_dirty_without_sync_stage() {
        let parsed = figue::from_slice::<Cli>(&[
            "matrix",
            "--projection",
            "sfm-4.35.0/*",
            "--stage",
            "check",
            "--allow-dirty",
        ])
        .into_result()
        .unwrap()
        .get_silent();
        let Command::Matrix(args) = parsed.command else {
            panic!("expected matrix command");
        };
        let temp = tempfile::tempdir().unwrap();
        let homes = InvocationHomes::new(
            AppHome(temp.path().join("app")),
            Ok(CacheHome(temp.path().join("cache"))),
        );
        let error = args
            .invoke_in(&CancellationToken::new(), temp.path(), &homes)
            .unwrap_err();
        assert!(error.to_string().contains("--allow-dirty"));
    }
}
