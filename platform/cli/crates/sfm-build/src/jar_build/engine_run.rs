#[path = "run_launch_policy.rs"]
mod run_launch_policy;
#[path = "run_launch_state.rs"]
mod run_launch_state;
use run_launch_policy::RunLaunchPolicy;
use gix::status::UntrackedFiles;
use run_launch_state::RunLaunchState;

fn ensure_forge_gradle_execution_supported(plan: &BuildPlan) -> eyre::Result<()> {
    if plan.forge_userdev.is_none() || plan.mcp_config.is_none() {
        eyre::bail!(
            "Minecraft {} did not resolve the ForgeGradle userdev plus MCPConfig inputs required by the current executor.",
            plan.minecraft_version
        );
    }

    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuildTarget {
    /// Compile selected source sets; no launch or jar packaging.
    Compile,
    Jar,
    Run,
    SourceOutputs,
}

#[cfg(windows)]
type ForgeDevHold = Option<forge_preparation_cache::HeldForgeDevJar>;
#[cfg(windows)]
type McpHold = Option<forge_preparation_cache::HeldSharedPreparation>;
#[cfg(windows)]
type ForgeInputHold = Option<forge_preparation_cache::ForgePreparationInputs>;
#[cfg(windows)]
type DependencyRemapHold = forge_preparation_cache::HeldDependencyRemapJar;
#[cfg(windows)]
type SelectedDependencyRemap = dependency_remap_cache::SelectedDependencyRemapEntry;
#[cfg(not(windows))]
type ForgeDevHold = ();
#[cfg(not(windows))]
type McpHold = ();
#[cfg(not(windows))]
type ForgeInputHold = ();
#[cfg(not(windows))]
type DependencyRemapHold = ();
#[cfg(not(windows))]
type SelectedDependencyRemap = ();

/// Invocation-local proof. The MCP owner also holds every selected Minecraft
/// library file while this context's path cache is reused by run. Release the
/// producer input owners after launch inputs are captured, before the JVM runs.
#[derive(Default)]
struct ForgeBuildHolds {
    dependency_remaps: Vec<DependencyRemapHold>,
    _dev: ForgeDevHold,
    mcp: McpHold,
    forge_mappings: McpHold,
    mcp_inputs: ForgeInputHold,
    forge_inputs: ForgeInputHold,
}

impl ForgeBuildHolds {
    fn recheck_shared_preparation(&self, context: &ExecutionContext<'_>) -> eyre::Result<bool> {
        #[cfg(windows)]
        if let (Some(_), Some(_), Some(mcp), Some(forge)) = (
            &self.mcp,
            &self.forge_mappings,
            &self.mcp_inputs,
            &self.forge_inputs,
        ) {
            context.bail_if_cancelled()?;
            mcp.recheck(context)?;
            forge.recheck(context)?;
            return Ok(true);
        }
        #[cfg(not(windows))]
        let _ = context;
        Ok(false)
    }

    fn release_prelaunch_input_owners(
        &mut self,
        context: &ExecutionContext<'_>,
    ) -> eyre::Result<()> {
        self.dependency_remaps.clear();
        #[cfg(target_os = "linux")]
        context.recheck_compiler_image()?;
        #[cfg(windows)]
        self.release_windows_prelaunch_input_owners(context)?;
        #[cfg(not(windows))]
        let _ = context;
        Ok(())
    }

    #[cfg(windows)]
    fn release_windows_prelaunch_input_owners(
        &mut self,
        context: &ExecutionContext<'_>,
    ) -> eyre::Result<()> {
        if let Some(owner) = &self.mcp_inputs {
            owner.recheck(context)?;
        }
        if let Some(owner) = &self.forge_inputs {
            owner.recheck(context)?;
        }
        // After output selection, no later stage may use a path-only
        // library cache without recapturing its authenticated bytes.
        *context
            .minecraft_libraries_cache
            .lock()
            .map_err(|error| eyre::eyre!("Minecraft library cache lock poisoned: {error}"))? = None;
        self.mcp_inputs = None;
        self.forge_inputs = None;
        Ok(())
    }
}

fn execute_build(
    plan: &BuildPlan,
    explain_rebuild: bool,
    target: BuildTarget,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    let context = ExecutionContext::new(plan, cancellation_token.clone())?;
    let mut held =
        execute_build_with_context(plan, &context, explain_rebuild, target, cancellation_token)?;
    held.dependency_remaps.clear();
    Ok(())
}

#[tracing::instrument(
    level = "info",
    skip_all,
    fields(
        branch = %plan.target_label(),
        mc = %plan.minecraft_version,
        loader = ?plan.loader_toolchain.kind,
        graph_nodes = plan.graph.len(),
        explain_rebuild,
        target = ?target,
    )
)]
fn execute_build_with_context(
    plan: &BuildPlan,
    context: &ExecutionContext<'_>,
    explain_rebuild: bool,
    target: BuildTarget,
    cancellation_token: &CancellationToken,
) -> eyre::Result<ForgeBuildHolds> {
    cancellation_token.bail_if_cancelled()?;
    plan.recheck_named_inputs()?;
    validate_named_native_build_target(plan, target)?;
    let total_started = Instant::now();

    if explain_rebuild {
        for node in &plan.graph {
            tracing::info!("{}: {}", node.id, node.rebuild_reason);
        }
    }

    record_build_input_resolution(context)?;

    if plan.identity.is_catalog_owned()
        && plan.loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev
    {
        execute_named_neoform_compile(context, target, total_started)?;
        return Ok(ForgeBuildHolds::default());
    }
    let held_forge_dev_jar: ForgeDevHold;
    let held_mcp: McpHold;
    let held_forge_mappings: McpHold;
    let mcp_inputs: ForgeInputHold;
    let forge_inputs: ForgeInputHold;
    if plan.loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
        held_forge_dev_jar = ForgeDevHold::default();
        held_mcp = McpHold::default();
        held_forge_mappings = McpHold::default();
        mcp_inputs = ForgeInputHold::default();
        forge_inputs = ForgeInputHold::default();
        let started = Instant::now();
        tracing::info!("Build node execute-neoform-userdev: start");
        context.bail_if_cancelled()?;
        execute_neoform_userdev(context)?;
        context.bail_if_cancelled()?;
        tracing::info!(
            "Build node execute-neoform-userdev: done in {} ms",
            started.elapsed().as_millis()
        );
    } else {
        ensure_forge_gradle_execution_supported(plan)?;
        let started = Instant::now();
        tracing::info!("Build node execute-mcp-config-joined: start");
        context.bail_if_cancelled()?;
        (held_mcp, mcp_inputs) = execute_mcp_config_joined(context)?;
        context.bail_if_cancelled()?;
        tracing::info!(
            "Build node execute-mcp-config-joined: done in {} ms",
            started.elapsed().as_millis()
        );

        let started = Instant::now();
        tracing::info!("Build node execute-forge-userdev: start");
        context.bail_if_cancelled()?;
        (held_forge_dev_jar, held_forge_mappings, forge_inputs) =
            execute_forge_userdev(context, target)?;
        context.bail_if_cancelled()?;
        tracing::info!(
            "Build node execute-forge-userdev: done in {} ms",
            started.elapsed().as_millis()
        );
    }
    if target == BuildTarget::SourceOutputs {
        tracing::info!(
            "Rust transformed source outputs prepared in {} ms",
            total_started.elapsed().as_millis()
        );
        return Ok(ForgeBuildHolds {
            dependency_remaps: Vec::new(),
            _dev: held_forge_dev_jar,
            mcp: held_mcp,
            forge_mappings: held_forge_mappings,
            mcp_inputs,
            forge_inputs,
        });
    }
    let remaps = prepare_project_compile(context)?;
    finish_project_build(context, target, total_started)?;
    Ok(ForgeBuildHolds {
        dependency_remaps: remaps,
        _dev: held_forge_dev_jar,
        mcp: held_mcp,
        forge_mappings: held_forge_mappings,
        mcp_inputs,
        forge_inputs,
    })
}

fn record_build_input_resolution(context: &ExecutionContext<'_>) -> eyre::Result<()> {
    let plan = context.plan;
    tracing::info!("Build node resolve-project-config: recording plan state");
    context.bail_if_cancelled()?;
    context.write_node_state(
        "resolve-project-config",
        &["gradle.properties", "versioned Gradle fragments"],
        &[plan.state_dir.join("last-plan.json")],
        "complete",
    )?;
    tracing::info!("Build node resolve-maven-and-minecraft-inputs: recording resolved artifacts");
    context.bail_if_cancelled()?;
    context.write_node_state(
        "resolve-maven-and-minecraft-inputs",
        &[
            "Maven repositories",
            VERSION_MANIFEST_URL,
            "sfm-toolchain.lock.json",
        ],
        &[
            plan.maven_cache_dir.clone(),
            plan.minecraft_version_cache_dir.clone(),
            plan.minecraft_libraries_dir.clone(),
            plan.minecraft_assets_dir.clone(),
        ],
        "complete",
    )?;
    Ok(())
}

fn execute_project_build(
    context: &ExecutionContext<'_>,
    target: BuildTarget,
    total_started: Instant,
) -> eyre::Result<()> {
    let _remaps = prepare_project_compile(context)?;
    finish_project_build(context, target, total_started)
}

fn prepare_project_compile(
    context: &ExecutionContext<'_>,
) -> eyre::Result<Vec<DependencyRemapHold>> {
    let started = Instant::now();
    tracing::info!("Build node deobfuscate-mod-dependencies: start");
    context.bail_if_cancelled()?;
    let held_dependency_remaps = execute_dependency_deobf(context)?;
    context.bail_if_cancelled()?;
    tracing::info!(
        "Build node deobfuscate-mod-dependencies: done in {} ms",
        started.elapsed().as_millis()
    );
    let started = Instant::now();
    tracing::info!("Build node compile-project: start");
    context.bail_if_cancelled()?;
    execute_project_compile(context)?;
    context.bail_if_cancelled()?;
    tracing::info!(
        "Build node compile-project: done in {} ms",
        started.elapsed().as_millis()
    );
    Ok(held_dependency_remaps)
}

fn finish_project_build(
    context: &ExecutionContext<'_>,
    target: BuildTarget,
    total_started: Instant,
) -> eyre::Result<()> {
    let plan = context.plan;
    if target == BuildTarget::Jar {
        let started = Instant::now();
        tracing::info!("Build node package-and-reobfuscate-jar: start");
        context.bail_if_cancelled()?;
        execute_package_and_reobfuscate(context)?;
        context.bail_if_cancelled()?;
        tracing::info!(
            "Build node package-and-reobfuscate-jar: done in {} ms",
            started.elapsed().as_millis()
        );

        if !plan.rust_output_jar.is_file() {
            eyre::bail!(
                "Build finished without producing Rust output jar: {}",
                plan.rust_output_jar.display()
            );
        }

        tracing::info!(
            "Rust jar build completed in {} ms",
            total_started.elapsed().as_millis()
        );
    } else {
        tracing::info!(
            "Rust run build outputs prepared in {} ms",
            total_started.elapsed().as_millis()
        );
    }

    Ok(())
}

impl RunKind {
    const fn userdev_name(self) -> &'static str {
        match self {
            Self::Client | Self::ClientSmoke | Self::ClientPuppet | Self::GameTestPreview => {
                "client"
            }
            Self::Server => "server",
            Self::Data => "data",
            Self::GameTestServer => "gameTestServer",
            Self::Test => "test",
        }
    }

    const fn userdev_names(self) -> &'static [&'static str] {
        match self {
            Self::Data => &["data", "clientData"],
            Self::Client | Self::ClientSmoke | Self::ClientPuppet | Self::GameTestPreview => {
                &["client"]
            }
            Self::Server => &["server"],
            Self::GameTestServer => &["gameTestServer"],
            Self::Test => &["test"],
        }
    }

    const fn command_name(self) -> &'static str {
        match self {
            Self::Client => "runClient",
            Self::ClientSmoke => "runClientSmoke",
            Self::ClientPuppet => "runClientPuppet",
            Self::GameTestPreview => "runGameTestPreview",
            Self::Server => "runServer",
            Self::Data => "runData",
            Self::GameTestServer => "runGameTestServer",
            Self::Test => "runTest",
        }
    }

    const fn working_dir_name(self) -> &'static str {
        match self {
            Self::Client => "run",
            Self::ClientSmoke => "runClientSmoke",
            Self::ClientPuppet => "runClientPuppet",
            Self::GameTestPreview => "runGameTestPreview",
            Self::Server => "runServer",
            Self::Data => "runData",
            Self::GameTestServer => "runGameTest",
            Self::Test => "runTest",
        }
    }

    const fn optional_source_set(self) -> &'static str {
        match self {
            Self::Client
            | Self::ClientSmoke
            | Self::ClientPuppet
            | Self::GameTestPreview
            | Self::Server
            | Self::GameTestServer => "gametest",
            Self::Data => "datagen",
            Self::Test => "test",
        }
    }

    const fn enables_game_tests(self) -> bool {
        matches!(
            self,
            Self::Client
                | Self::ClientSmoke
                | Self::ClientPuppet
                | Self::GameTestPreview
                | Self::Server
                | Self::GameTestServer
        )
    }

    const fn game_test_max_program_run_millis(self) -> &'static str {
        match self {
            Self::Client | Self::ClientSmoke | Self::ClientPuppet | Self::GameTestPreview => "1000",
            Self::Server | Self::GameTestServer | Self::Data | Self::Test => "150",
        }
    }

    const fn automation_mode(self) -> Option<&'static str> {
        match self {
            Self::ClientSmoke => Some("smoke"),
            Self::ClientPuppet => Some("puppet"),
            Self::GameTestPreview => Some("game-puppet"),
            _ => None,
        }
    }

    fn launch_timeout(self, run_options: &RunOptions) -> Option<Duration> {
        match self {
            Self::ClientSmoke => Some(Duration::from_mins(2)),
            Self::ClientPuppet => client_puppet_launch_timeout(run_options),
            Self::GameTestPreview => game_puppet_launch_timeout(run_options),
            _ => None,
        }
    }
}

fn game_puppet_launch_timeout(run_options: &RunOptions) -> Option<Duration> {
    if matches!(
        run_options.game_puppet_keep_open,
        jar_build::GamePuppetKeepOpen::Forever
    ) {
        return None;
    }
    let keep_open_seconds = run_options
        .game_puppet_keep_open
        .countdown_seconds()
        .unwrap_or_default();
    Some(
        Duration::from_mins(15)
            .checked_add(Duration::from_secs(keep_open_seconds))
            .unwrap_or(Duration::MAX),
    )
}

fn client_puppet_launch_timeout(run_options: &RunOptions) -> Option<Duration> {
    let keep_open_seconds = run_options.client_puppet_keep_open.countdown_seconds()?;
    Some(
        Duration::from_mins(15)
            .checked_add(Duration::from_secs(keep_open_seconds))
            .unwrap_or(Duration::MAX),
    )
}

const fn run_max_launch_attempts(kind: RunKind) -> usize {
    match kind {
        RunKind::GameTestServer => 3,
        _ => 1,
    }
}

#[derive(Debug, Clone, Default, Facet)]
#[facet(rename_all = "camelCase")]
struct ForgeRunConfig {
    #[facet(default)]
    main: String,
    #[facet(default)]
    args: Vec<String>,
    #[facet(default)]
    jvm_args: Vec<String>,
    #[facet(default)]
    env: BTreeMap<String, String>,
    #[facet(default)]
    props: BTreeMap<String, String>,
}

#[derive(Debug)]
struct MinecraftAssets {
    root: PathBuf,
    index_id: String,
}

#[derive(Debug)]
struct RunClasspath {
    legacy: Vec<PathBuf>,
    userdev_mods: Vec<PathBuf>,
    // A run is a new command after the build. Keep remap readers through
    // session capture; the JVM then reads only private launch-input copies.
    held_dependency_remaps: Vec<DependencyRemapHold>,
}

#[derive(Debug)]
struct LaunchOutput {
    status: ExitStatus,
    combined: String,
    timed_out: bool,
    cancelled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LaunchOutputMode {
    Terminal,
    LogFile,
}

#[derive(Debug)]
struct CancellableOutput {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    cancelled: bool,
}

#[derive(Debug)]
struct GameTestBisectAttempt {
    run_number: usize,
    selected_tests: Vec<String>,
    failed_tests: Vec<String>,
    target_failed: bool,
    saved_log: PathBuf,
}

#[expect(
    clippy::too_many_lines,
    reason = "The bisection loop is easier to audit when the target/subset/complement flow stays together."
)]
fn execute_game_test_bisect(
    context: &ExecutionContext<'_>,
    snapshot: &BuildSnapshotReceipt,
    kind: RunKind,
    run_options: &RunOptions,
    dry_run: bool,
    build_cache_lock: &mut Option<ArtifactLock>,
) -> eyre::Result<()> {
    let plan = context.plan;
    let cancellation_token = &context.cancellation_token;
    if !matches!(kind, RunKind::GameTestServer) {
        eyre::bail!("Game-test bisection is only supported for runGameTestServer.");
    }
    if dry_run {
        eyre::bail!("Game-test bisection launches Minecraft and does not support --dry-run.");
    }
    let bisect_options = run_options
        .game_test_bisect
        .as_ref()
        .ok_or_else(|| eyre::eyre!("Missing game-test bisection options"))?;
    if matches!(bisect_options.max_runs, Some(0 | 1)) {
        eyre::bail!("Game-test bisection needs at least 2 runs.");
    }

    let target = normalize_sfm_game_test_name(&bisect_options.target);
    if target.is_empty() {
        eyre::bail!("Game-test bisection target must not be empty.");
    }

    tracing::info!(
        "Starting game-test bisection for {} on {}.",
        qualify_sfm_game_test_name(&target),
        plan.target_label()
    );

    let mut run_count = 0usize;
    let baseline_selection =
        initial_game_test_bisect_selection(&target, run_options.game_test_filter.as_deref());
    let baseline = run_game_test_bisect_attempt(
        context,
        snapshot,
        kind,
        run_options,
        baseline_selection.as_deref(),
        &target,
        "baseline",
        &mut run_count,
        cancellation_token,
        build_cache_lock,
    )?;
    if !baseline
        .selected_tests
        .iter()
        .any(|test| game_test_name_matches(test, &target))
    {
        eyre::bail!(
            "Baseline game-test run did not discover target {}. See {}",
            qualify_sfm_game_test_name(&target),
            baseline.saved_log.display()
        );
    }
    if !baseline.target_failed {
        eyre::bail!(
            "Baseline game-test run did not fail target {} (failed tests: {}). See {}",
            qualify_sfm_game_test_name(&target),
            format_game_test_list(&baseline.failed_tests),
            baseline.saved_log.display()
        );
    }

    let target_only_selection = exact_game_test_selection(&target, &[]);
    let target_only = run_game_test_bisect_attempt(
        context,
        snapshot,
        kind,
        run_options,
        Some(&target_only_selection),
        &target,
        "target-only",
        &mut run_count,
        cancellation_token,
        build_cache_lock,
    )?;
    if target_only.target_failed {
        eyre::bail!(
            "Target {} also fails when run alone. See {}",
            qualify_sfm_game_test_name(&target),
            target_only.saved_log.display()
        );
    }

    let mut current = baseline
        .selected_tests
        .iter()
        .map(|name| normalize_sfm_game_test_name(name))
        .filter(|name| !name.is_empty() && !game_test_name_matches(name, &target))
        .collect::<Vec<_>>();
    current = dedup_strings_preserve_order(current);
    if current.is_empty() {
        eyre::bail!(
            "Baseline failed {}, but no other SFM game tests were discovered to bisect.",
            qualify_sfm_game_test_name(&target)
        );
    }

    tracing::info!(
        "Baseline reproduced target failure with {} other SFM game test(s); target-only passed.",
        current.len()
    );

    let mut granularity = 2usize;
    let mut stopped_by_budget = false;
    while current.len() > 1 {
        if game_test_bisect_budget_exhausted(run_count, bisect_options.max_runs) {
            stopped_by_budget = true;
            break;
        }

        let partitions = partition_game_test_candidates(&current, granularity);
        let mut reduced = false;

        for subset in &partitions {
            if game_test_bisect_budget_exhausted(run_count, bisect_options.max_runs) {
                stopped_by_budget = true;
                break;
            }
            let selection = exact_game_test_selection(&target, subset);
            let attempt = run_game_test_bisect_attempt(
                context,
                snapshot,
                kind,
                run_options,
                Some(&selection),
                &target,
                &format!("subset-{}-of-{}", subset.len(), current.len()),
                &mut run_count,
                cancellation_token,
                build_cache_lock,
            )?;
            if attempt.target_failed {
                tracing::info!(
                    "Reduced inducing set from {} to {} test(s) using subset run #{}.",
                    current.len(),
                    subset.len(),
                    attempt.run_number
                );
                current.clone_from(subset);
                granularity = granularity.saturating_sub(1).max(2);
                reduced = true;
                break;
            }
        }
        if stopped_by_budget || reduced {
            continue;
        }

        for subset in &partitions {
            if game_test_bisect_budget_exhausted(run_count, bisect_options.max_runs) {
                stopped_by_budget = true;
                break;
            }
            let complement = game_test_candidate_complement(&current, subset);
            if complement.is_empty() {
                continue;
            }
            let selection = exact_game_test_selection(&target, &complement);
            let attempt = run_game_test_bisect_attempt(
                context,
                snapshot,
                kind,
                run_options,
                Some(&selection),
                &target,
                &format!("complement-{}-of-{}", complement.len(), current.len()),
                &mut run_count,
                cancellation_token,
                build_cache_lock,
            )?;
            if attempt.target_failed {
                tracing::info!(
                    "Reduced inducing set from {} to {} test(s) using complement run #{}.",
                    current.len(),
                    complement.len(),
                    attempt.run_number
                );
                current = complement;
                granularity = granularity.saturating_sub(1).max(2);
                reduced = true;
                break;
            }
        }
        if stopped_by_budget || reduced {
            continue;
        }

        if granularity >= current.len() {
            break;
        }
        granularity = (granularity * 2).min(current.len());
        tracing::info!(
            "No reduction at previous granularity; increasing to {} partition(s).",
            granularity
        );
    }

    write_game_test_bisect_result(
        baseline
            .saved_log
            .parent()
            .ok_or_else(|| eyre::eyre!("owned bisection log has no parent"))?,
        &target,
        &current,
        run_count,
        stopped_by_budget,
    )?;
    if stopped_by_budget {
        tracing::warn!(
            "Stopped game-test bisection after {run_count} run(s) due to --max-runs. Current inducing set has {} test(s).",
            current.len()
        );
    } else {
        tracing::info!(
            "Game-test bisection finished after {run_count} run(s). Inducing set has {} test(s).",
            current.len()
        );
    }
    tracing::info!(
        "Reproduce with --filter {}",
        exact_game_test_selection(&target, &current)
    );
    for test in &current {
        tracing::info!(
            "Inducing companion test: {}",
            qualify_sfm_game_test_name(test)
        );
    }
    Ok(())
}

#[tracing::instrument(
    level = "info",
    skip_all,
    fields(
        branch = %plan.target_label(),
        mc = %plan.minecraft_version,
        kind = kind.command_name(),
        loader = ?plan.loader_toolchain.kind,
        dry_run,
    )
)]
fn execute_run(
    plan: &BuildPlan,
    snapshot: &BuildSnapshotReceipt,
    kind: RunKind,
    run_options: &RunOptions,
    dry_run: bool,
    cancellation_token: &CancellationToken,
    build_cache_lock: &mut Option<ArtifactLock>,
) -> eyre::Result<Option<PathBuf>> {
    if plan.identity.is_catalog_owned() {
        ensure_projection_client_plan(plan)?;
    }
    cancellation_token.bail_if_cancelled()?;
    if matches!(kind, RunKind::Test) {
        execute_junit_tests(
            plan,
            dry_run,
            &RunTestOptions::default(),
            cancellation_token,
        )?;
        return Ok((!dry_run).then(|| {
            plan.cache_dir
                .join("run")
                .join(kind.command_name())
                .join("console.log")
        }));
    }

    let context = ExecutionContext::new(plan, cancellation_token.clone())?;
    let mut owned_log = None;
    execute_run_with_context(
        &context,
        snapshot,
        kind,
        run_options,
        dry_run,
        RunLaunchState {
            build_cache_lock,
            owned_console_log: &mut owned_log,
            build_holds: None,
        },
    )?;
    Ok(owned_log)
}

#[expect(
    clippy::too_many_lines,
    reason = "Run launch orchestration intentionally mirrors Forge userdev config shape."
)]
fn execute_run_with_context(
    context: &ExecutionContext<'_>,
    snapshot: &BuildSnapshotReceipt,
    kind: RunKind,
    run_options: &RunOptions,
    dry_run: bool,
    state: RunLaunchState<'_>,
) -> eyre::Result<()> {
    let RunLaunchState {
        build_cache_lock,
        owned_console_log,
        build_holds,
    } = state;
    *owned_console_log = None;
    eyre::ensure!(
        run_options.diagnostic_launch_gate.is_none()
            || (matches!(kind, RunKind::ClientSmoke) && !dry_run),
        "diagnostic launch gate requires a live client smoke run"
    );
    let run_started = Instant::now();
    let plan = context.plan;
    if matches!(kind, RunKind::GameTestPreview) && run_options.inspection_workspace.is_some() {
        let supported = matches!(&plan.identity, BuildProjectIdentity::Catalog { project, .. }
            if project.receipt().environment == source_projection::projection_environment::ProjectionEnvironment::Dev
            && (project.has_feature("dev_119") || project.has_feature("inspection_workspace"))
            && project.has_feature("dev_core")
            && project.has_feature("dev_explorer_editor")
            && project.artifacts().contains_key("src/main/java/ca/teamdman/sfm/client/inspection/SFMInspectionRuntime.java")
            && project.artifacts().contains_key("src/main/java/ca/teamdman/sfm/client/screen/explorer/SFMExplorerPanel.java"));
        eyre::ensure!(
            supported,
            "--inspection-workspace with --puppet requires a development projection with the reviewed Explorer runtime, panel and workspace controls"
        );
    }
    if plan.identity.is_catalog_owned() {
        ensure_projection_client_plan(plan)?;
    }
    let run_config_started = Instant::now();
    let run_config = read_forge_run_config(context, kind)?;
    tracing::info!(
        phase = "warm_run_config_read",
        elapsed_ms = run_config_started.elapsed().as_millis(),
        "warm_run_stage"
    );
    context.bail_if_cancelled()?;
    if run_config.main.is_empty() {
        eyre::bail!(
            "Forge userdev run config {} did not declare a main class",
            kind.userdev_name()
        );
    }
    let launch_main = run_config.main.clone();
    if dry_run {
        snapshot.recheck()?;
        tracing::info!(kind = kind.command_name(), snapshot = %snapshot.receipt_path().display(),
            "Dry run verified the successful compile snapshot; no runtime slot or persistent game data was allocated");
        return Ok(());
    }

    #[cfg(target_os = "linux")]
    linux_forge_cache::reopen_for_consumer(context)?;

    #[cfg(windows)]
    let held_preparation_started = Instant::now();
    #[cfg(windows)]
    #[cfg(windows)]
    let reuse_build_preparation = build_holds
        .as_deref()
        .map(|holds| holds.recheck_shared_preparation(context))
        .transpose()?
        .unwrap_or(false);
    #[cfg(windows)]
    let _held_preparation = if reuse_build_preparation {
        (None, None)
    } else {
        forge_preparation_cache::hold_preparation_for_run(context)?
    };
    #[cfg(windows)]
    tracing::info!(
        phase = "warm_run_preparation_hold",
        reused_build_authority = reuse_build_preparation,
        elapsed_ms = held_preparation_started.elapsed().as_millis(),
        "warm_run_stage"
    );

    retain_launch_preparation_lock(context, build_cache_lock)?;
    let roots = runtime_snapshot_roots(snapshot, kind, run_options);
    #[cfg(windows)]
    let shared_session = if uses_shared_runtime_roots(
        &plan.loader_toolchain.kind,
        kind,
        run_options.client_hotswap_port,
    ) {
        RuntimeSession::prepare_shared(
            snapshot,
            kind.command_name(),
            &roots,
            run_options.client_hotswap_port,
            run_options.runtime_slot,
            run_options.share_runtime,
            &context.cancellation_token,
        )?
    } else {
        None
    };
    #[cfg(windows)]
    let mut session = if let Some(shared) = shared_session {
        tracing::info!(
            kind = kind.command_name(),
            "Using held runtime snapshot roots"
        );
        shared
    } else {
        RuntimeSession::prepare(
            snapshot,
            kind.command_name(),
            &roots,
            run_options.client_hotswap_port,
            run_options.runtime_slot,
            run_options.share_runtime,
        )?
    };
    #[cfg(not(windows))]
    let mut session = RuntimeSession::prepare(
        snapshot,
        kind.command_name(),
        &roots,
        run_options.client_hotswap_port,
        run_options.runtime_slot,
        run_options.share_runtime,
    )?;
    let run_state_dir = session.receipt.state_dir();
    // A headless GameTest must not inherit a slot's mutable server world or
    // server.properties. Its private session has a fresh, flat test world.
    let private_game_test = !run_options.share_runtime && matches!(kind, RunKind::GameTestServer);
    let working_dir = if private_game_test {
        session.receipt.session_dir.join(kind.working_dir_name())
    } else {
        session.slot.data_dir.join(kind.working_dir_name())
    };
    let working_dir_owner = if private_game_test {
        &session.receipt.session_dir
    } else {
        &session.slot.data_dir
    };
    super::build_snapshot_receipt::ensure_owned_directory(working_dir_owner, &working_dir)?;
    if private_game_test {
        clean_gametest_server_world(&session.receipt.session_dir, &working_dir)?;
        prepare_gametest_loader_config(
            &session.receipt.session_dir,
            &working_dir,
            plan.minecraft_version.as_str(),
        )?;
    }
    if !run_options.share_runtime
        && matches!(kind, RunKind::ClientPuppet | RunKind::GameTestPreview)
    {
        clean_client_automation_world(&plan.minecraft_dir, &working_dir, kind)?;
    }
    let (is_development, selected_runtime_restoration) = match &plan.identity {
        BuildProjectIdentity::Catalog { project, .. }
            if project.receipt().environment
                == source_projection::projection_environment::ProjectionEnvironment::Dev =>
        {
            (
                true,
                project.artifacts().contains_key(
                    "src/main/java/ca/teamdman/sfm/gametest/puppet/SFMGamePuppetInputOwnership.java",
                ) || project.artifacts().contains_key(
                    "src/gametest/java/ca/teamdman/sfm/gametest/puppet/definition/Issue610ManualReadyGamePuppet.java",
                ),
            )
        }
        _ => (false, false),
    };
    let runtime_owns_capture_options = preview_runtime_owns_capture_options(
        kind,
        plan.minecraft_version.as_str(),
        is_development,
        selected_runtime_restoration,
    );
    let automation_options_path = prepare_client_automation_options(
        &plan.minecraft_dir,
        &working_dir,
        kind,
        run_options,
        runtime_owns_capture_options,
    )?;
    let mut game_puppet_control_cli = prepare_game_puppet_control_cli(
        &plan.host,
        plan.repository_root(),
        kind,
        run_options.control_cli_source_root.as_deref(),
        dry_run,
        &context.cancellation_token,
    )?;

    let run_lockfile = if plan.refresh {
        None
    } else {
        plan.lockfile.clone()
    };
    let run_resolution_started = Instant::now();
    let resolver = Resolver::new(
        plan.maven_cache_dir.clone(),
        plan.repositories.clone(),
        false,
        plan.allow_local_artifact_cache,
        plan.artifact_sources.clone(),
        run_lockfile.clone(),
        plan.lockfile.clone(),
        context.cancellation_token.clone(),
    )?
    .with_cache_owner(plan.cache_owner.clone())
    .with_build_environment(&plan.host, &plan.java_trust);
    let mut modules = resolve_forge_userdev_modules(context, &resolver)?;
    context.bail_if_cancelled()?;
    let mut launch_classpath = resolve_run_classpath(context, &resolver, kind, run_options)?;
    context.bail_if_cancelled()?;
    tracing::info!(
        phase = "warm_run_classpath_resolution",
        elapsed_ms = run_resolution_started.elapsed().as_millis(),
        "warm_run_stage"
    );
    let run_cache_artifact_paths = run_lockfile_cache_artifact_paths(&launch_classpath, &modules);
    write_artifact_lockfile_with_extra_cache_paths(plan, &run_cache_artifact_paths)?;
    let mut captured_inputs = BTreeMap::new();
    let mut copy_budget = (0, 0);
    #[cfg(windows)]
    let held_remap_paths = launch_classpath
        .held_dependency_remaps
        .iter()
        .map(|held| held.path().to_path_buf())
        .collect::<BTreeSet<_>>();
    #[cfg(target_os = "linux")]
    let held_remap_paths = context
        .linux_forge
        .lock()
        .map_err(|_poisoned| eyre::eyre!("Linux Forge state poisoned"))?
        .remap_paths()?;
    #[cfg(not(any(windows, target_os = "linux")))]
    let held_remap_paths = std::collections::BTreeSet::<PathBuf>::new();
    context.recheck_compiler_image()?;
    let classpath_capture_started = Instant::now();
    for path in launch_classpath
        .legacy
        .iter_mut()
        .chain(&mut launch_classpath.userdev_mods)
        .chain(&mut modules)
    {
        let held_remap = held_remap_paths.contains(path);
        *path = capture_mutable_launch_input(
            context,
            &session.receipt.session_dir,
            path,
            &mut captured_inputs,
            held_remap,
            &mut copy_budget,
        )?;
    }
    tracing::info!(
        phase = "warm_run_classpath_capture",
        elapsed_ms = classpath_capture_started.elapsed().as_millis(),
        "warm_run_stage"
    );
    // The JVM consumes private session copies; no store reader is needed
    // after every selected remap has been captured successfully.
    launch_classpath.held_dependency_remaps.clear();
    if let Some(control) = &mut game_puppet_control_cli {
        control.executable = capture_mutable_launch_input(
            context,
            &session.receipt.session_dir,
            &control.executable,
            &mut captured_inputs,
            true,
            &mut copy_budget,
        )?;
    }
    let minecraft_classpath_file = run_state_dir.join("minecraftClasspath.txt");
    write_classpath_file(&minecraft_classpath_file, &launch_classpath.legacy)?;

    let assets_started = Instant::now();
    let assets = if run_config_requires_assets(&run_config) {
        Some(prepare_minecraft_assets(context)?)
    } else {
        None
    };
    tracing::info!(
        phase = "warm_run_asset_prepare",
        elapsed_ms = assets_started.elapsed().as_millis(),
        "warm_run_stage"
    );
    context.bail_if_cancelled()?;

    let source_roots = run_source_roots(context, &session)?;
    let mcp_mappings = run_mcp_mappings(plan);
    let module_path = join_classpath(&modules);
    let minecraft_classpath_file_text = minecraft_classpath_file.display().to_string();
    let assets_root = assets
        .as_ref()
        .map_or_else(String::new, |assets| assets.root.display().to_string());
    let asset_index = assets
        .as_ref()
        .map_or_else(String::new, |assets| assets.index_id.clone());
    let replacements = [
        ("{modules}", module_path.as_str()),
        ("{source_roots}", source_roots.as_str()),
        ("{mcp_mappings}", mcp_mappings.as_str()),
        (
            "{minecraft_classpath_file}",
            minecraft_classpath_file_text.as_str(),
        ),
        ("{asset_index}", asset_index.as_str()),
        ("{assets_root}", assets_root.as_str()),
    ];

    let mut properties = run_config.props.clone();
    properties.insert(
        "sfm.runtimeSession".to_owned(),
        session.receipt.session_id.clone(),
    );
    properties.insert(
        "forge.logging.markers".to_string(),
        "REGISTRIES".to_string(),
    );
    properties.insert(
        "forge.logging.console.level".to_string(),
        "info".to_string(),
    );
    context.recheck_compiler_image()?;
    properties.insert("mixin.env.remapRefMap".to_string(), "true".to_string());
    if plan.loader_toolchain.kind != LoaderToolchainKind::NeoGradleUserdev {
        let refmap = ensure_run_refmap_remapping_file(context)?;
        let refmap_remapping_file = capture_mutable_launch_input(
            context,
            &session.receipt.session_dir,
            &refmap,
            &mut captured_inputs,
            false,
            &mut copy_budget,
        )?;
        properties.insert(
            "mixin.env.refMapRemappingFile".to_string(),
            refmap_remapping_file.display().to_string(),
        );
        properties.insert(
            "net.minecraftforge.gradle.GradleStart.srg.srg-mcp".to_string(),
            refmap_remapping_file.display().to_string(),
        );
    }
    if kind.enables_game_tests() {
        let game_test_property = game_test_namespace_property(context)?;
        properties.insert(
            game_test_property,
            required_property(&plan.properties, "mod_id")?.to_string(),
        );
        properties.insert(
            "sfm.gametest.maxProgramRunMillis".to_string(),
            kind.game_test_max_program_run_millis().to_string(),
        );
    }
    apply_game_test_filter_property(&mut properties, kind, run_options);
    apply_game_puppet_filter_property(&mut properties, kind, run_options);
    apply_game_puppet_game_test_property(&mut properties, kind, run_options);
    apply_game_puppet_viewport_selection_property(&mut properties, kind, run_options);
    apply_game_puppet_control_cli_property(&mut properties, kind, game_puppet_control_cli.as_ref());
    if let Some(seconds) = plan.host.value("SFM_CONTAINER_SESSION_SECONDS") {
        eyre::ensure!(
            plan.host.container_control_cli()?.is_some(),
            "container session lifetime requires a pinned container control artifact"
        );
        let seconds: u32 = seconds
            .to_str()
            .ok_or_else(|| eyre::eyre!("non-Unicode session lifetime"))?
            .parse()?;
        eyre::ensure!(
            (1..=28800).contains(&seconds),
            "container session lifetime exceeds bounds"
        );
        properties.insert("sfm.managedSession.seconds".into(), seconds.to_string());
    }

    if let Some(automation_mode) = kind.automation_mode() {
        properties.insert(
            "sfm.clientRun.mode".to_string(),
            automation_mode.to_string(),
        );
    }
    let projection_key = plan
        .identity
        .is_catalog_owned()
        .then(|| plan.target_label());
    apply_client_projection_key_property(&mut properties, kind, projection_key.as_deref());
    apply_client_title_screen_property(&mut properties, kind, run_options);
    if matches!(kind, RunKind::Client) || run_options.inspection_workspace.is_some() {
        let executable = plan
            .host
            .sfm_executable
            .path()?
            .to_string_lossy()
            .into_owned();
        properties.insert("sfm.inspection.executable".into(), executable.clone());
        if let Some(path) = &run_options.inspection_javap {
            properties.insert(
                "sfm.inspection.javap".into(),
                path.to_string_lossy().into_owned(),
            );
        }
        if let Some(path) = &run_options.inspection_workspace {
            let property = if matches!(kind, RunKind::GameTestPreview) {
                "sfm.inspection.puppetYieldWorkspace"
            } else {
                "sfm.inspection.workspace"
            };
            properties.insert(property.into(), path.to_string_lossy().into_owned());
            properties.insert("sfm.syntax.workerExecutable".into(), executable);
        }
    }
    apply_client_automation_timing_properties(&mut properties, kind, run_options);
    let launch_timeout = kind.launch_timeout(run_options);

    let mut jvm_args = properties
        .into_iter()
        .map(|(key, value)| format!("-D{key}={}", replace_placeholders(&value, &replacements)))
        .collect::<Vec<_>>();
    jvm_args.extend(
        run_config
            .jvm_args
            .iter()
            .map(|arg| replace_placeholders(arg, &replacements)),
    );
    if !jvm_args
        .iter()
        .any(|arg| arg == java_mitigation::IGNORE_UNRECOGNIZED_VM_OPTIONS)
    {
        jvm_args.push(java_mitigation::IGNORE_UNRECOGNIZED_VM_OPTIONS.to_owned());
    }
    java_mitigation::append_java4shell_mitigation_args(&mut jvm_args, Some(&plan.host));
    jvm_args.extend([
        "-XX:+AllowEnhancedClassRedefinition".to_string(),
        "-XX:+AllowRedefinitionToAddDeleteMethods".to_string(),
    ]);
    if let Some(heap) = run_options.java_max_heap_mib {
        jvm_args.push(heap.argument());
        tracing::info!(
            heap_mib = heap.mib(),
            "selected explicit Minecraft JVM maximum heap"
        );
    }
    if matches!(kind, RunKind::Client | RunKind::GameTestPreview)
        && let Some(port) = run_options.client_hotswap_port
    {
        jvm_args.push(format!(
            "-agentlib:jdwp=transport=dt_socket,server=y,suspend=n,address=127.0.0.1:{port}"
        ));
        tracing::info!(port, "client hotswap JDWP enabled");
    }

    let mut program_args = run_config
        .args
        .iter()
        .map(|arg| replace_placeholders(arg, &replacements))
        .collect::<Vec<_>>();
    program_args.extend(kind_extra_program_args(plan, kind)?);
    program_args.extend(preview_program_args(kind, run_options));
    if !matches!(kind, RunKind::Data) {
        program_args.extend(["--mixin.config".to_string(), "sfm.mixins.json".to_string()]);
    }

    let mut env = BTreeMap::new();
    for (key, value) in &run_config.env {
        env.insert(key.clone(), replace_placeholders(value, &replacements));
    }
    env.insert("MOD_CLASSES".to_string(), source_roots);
    env.insert("MCP_MAPPINGS".to_string(), mcp_mappings);

    let mut java_classpath_inputs = launch_classpath
        .legacy
        .iter()
        .cloned()
        .chain(launch_classpath.userdev_mods.iter().cloned())
        .chain(modules.iter().cloned())
        .collect::<Vec<_>>();
    if launch_main.starts_with("net.neoforged.fml.startup.") {
        #[cfg(windows)]
        if let Some(roots) = session.shared_roots() {
            java_classpath_inputs.extend_from_slice(roots);
        } else {
            java_classpath_inputs.push(session.receipt.mod_root());
        }
        #[cfg(not(windows))]
        java_classpath_inputs.push(session.receipt.mod_root());
    }
    let java_classpath = dedup_paths_preserve_order(java_classpath_inputs);
    let mut java_args = Vec::new();
    java_args.extend(jvm_args);
    java_args.extend(["-cp".to_string(), join_classpath(&java_classpath)]);
    java_args.push(launch_main);
    java_args.extend(program_args);

    let rewrite_started = Instant::now();
    #[cfg(windows)]
    let held_shared_roots = session.shared_roots().unwrap_or(&[]);
    #[cfg(not(windows))]
    let held_shared_roots: &[PathBuf] = &[];
    rewrite_owned_launch_values_with_shared_roots(
        context,
        &session.receipt.session_dir,
        &mut java_args,
        &mut env,
        &mut captured_inputs,
        &mut copy_budget,
        held_shared_roots,
    )?;
    tracing::info!(
        phase = "warm_run_value_rewrite",
        elapsed_ms = rewrite_started.elapsed().as_millis(),
        "warm_run_stage"
    );
    fs::write(
        run_state_dir.join("owned-launch-inputs.json"),
        facet_json::to_string_pretty(
            &captured_inputs
                .iter()
                .map(|(source, target)| {
                    (source.display().to_string(), target.display().to_string())
                })
                .collect::<BTreeMap<_, _>>(),
        )?,
    )?;
    let argfile = run_state_dir.join("launch.java.args");
    fs::write(
        &argfile,
        java_args
            .into_iter()
            .map(escape_argfile_arg)
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .wrap_err_with(|| format!("Failed to write {}", argfile.display()))?;

    tracing::info!(
        "Launching {} from {}",
        kind.command_name(),
        working_dir.display()
    );
    tracing::info!("Launch args: {}", argfile.display());
    tracing::info!(
        "MOD_CLASSES={}",
        env.get("MOD_CLASSES").map_or("", String::as_str)
    );
    tracing::info!(
        "Userdev mod jars on launch classpath: {}",
        launch_classpath.userdev_mods.len()
    );
    tracing::info!(
        kind = kind.command_name(),
        argfile = %argfile.display(),
        legacy_classpath_entries = launch_classpath.legacy.len(),
        userdev_mods = launch_classpath.userdev_mods.len(),
        "run_setup_complete"
    );

    // The prebuilt container launcher consumes these canonical public run inputs.
    fs::write(
        run_state_dir.join("launch.environment.json"),
        facet_json::to_string_pretty(&env)?,
    )?;
    // Snapshot only this new session's immutable inputs. The normal client
    // keeps its mutable run directory in the slot, outside these roots. A
    // failed capture disables optional retirement, never the launch itself.
    #[cfg(windows)]
    let owned_capture_started = Instant::now();
    #[cfg(windows)]
    let owned_inputs = if retires_successful_session_inputs(kind) {
        match OwnedSessionInputs::capture(&session.receipt.session_dir) {
            Ok(inputs) => Some(inputs),
            Err(error) => {
                tracing::warn!(%error, "Cannot track owned bounded-run inputs; retaining this session");
                None
            }
        }
    } else {
        None
    };
    #[cfg(windows)]
    tracing::info!(
        phase = "warm_run_owned_capture",
        elapsed_ms = owned_capture_started.elapsed().as_millis(),
        "warm_run_stage"
    );
    let launch_log = run_state_dir.join("console.log");
    *owned_console_log = Some(launch_log.clone());
    if let Some(holds) = build_holds {
        let release_started = Instant::now();
        holds.release_prelaunch_input_owners(context)?;
        tracing::info!(
            phase = "warm_run_build_input_release",
            elapsed_ms = release_started.elapsed().as_millis(),
            "warm_run_stage"
        );
    }
    if dry_run {
        let mut run_outputs = vec![argfile.clone(), minecraft_classpath_file.clone()];
        if let Some(path) = automation_options_path {
            run_outputs.push(path);
        }
        context.write_node_state(
            &format!("run-{}", kind.userdev_name()),
            &["Forge userdev run config", "Rust-owned build outputs"],
            &run_outputs,
            "dry-run",
        )?;
        tracing::info!(
            "Dry run prepared {} launch setup and skipped Minecraft JVM launch.",
            kind.command_name()
        );
        tracing::info!(
            kind = kind.command_name(),
            argfile = %argfile.display(),
            "run_dry_run_skip_launch"
        );
        return Ok(());
    }
    tracing::info!(
        phase = "warm_run_prelaunch",
        elapsed_ms = run_started.elapsed().as_millis(),
        "warm_run_stage"
    );
    release_launch_preparation_lock(kind, run_options, build_cache_lock);
    let launch_started = Instant::now();
    let max_launch_attempts = run_max_launch_attempts(kind);
    let mut launch_output = None;
    for attempt in 1..=max_launch_attempts {
        context.bail_if_cancelled()?;
        if !run_options.share_runtime && matches!(kind, RunKind::GameTestServer) {
            clean_gametest_server_world(&session.receipt.session_dir, &working_dir)?;
            tracing::info!("Game-test server attempt {attempt}/{max_launch_attempts}");
        }
        if !run_options.share_runtime
            && matches!(kind, RunKind::ClientPuppet | RunKind::GameTestPreview)
        {
            clean_client_automation_world(&plan.minecraft_dir, &working_dir, kind)?;
        }
        let attempt_output = run_launch_command(
            context,
            &session,
            &argfile,
            &working_dir,
            &env,
            &launch_log,
            RunLaunchPolicy {
                timeout: launch_timeout,
                diagnostic_launch_gate: run_options.diagnostic_launch_gate.as_deref(),
            },
        )
        .wrap_err_with(|| {
            format!(
                "Failed to launch {} using {}",
                kind.command_name(),
                plan.java.executable.display()
            )
        })?;
        if attempt_output.status.success() || attempt == max_launch_attempts {
            launch_output = Some(attempt_output);
            break;
        }
        tracing::info!(
            "{} attempt {attempt}/{max_launch_attempts} exited with {}; retrying. See {}",
            kind.command_name(),
            attempt_output.status,
            launch_log.display()
        );
    }
    tracing::info!(
        phase = "warm_run_jvm_wait",
        elapsed_ms = launch_started.elapsed().as_millis(),
        "warm_run_stage"
    );
    let post_launch_started = Instant::now();
    let launch_output = launch_output.ok_or_else(|| {
        eyre::eyre!(
            "Failed to launch {} using {}",
            kind.command_name(),
            plan.java.executable.display()
        )
    })?;

    let mut run_outputs = vec![
        argfile.clone(),
        minecraft_classpath_file.clone(),
        launch_log.clone(),
    ];
    if let Some(path) = automation_options_path {
        run_outputs.push(path);
    }
    context.write_node_state(
        &format!("run-{}", kind.userdev_name()),
        &["Forge userdev run config", "Rust-owned build outputs"],
        &run_outputs,
        if launch_output.status.success() {
            "complete"
        } else {
            "failed"
        },
    )?;

    if launch_output.timed_out {
        eyre::bail!(
            "{} timed out after {} seconds. See {}",
            kind.command_name(),
            launch_timeout.map_or(0, |timeout| timeout.as_secs()),
            launch_log.display()
        );
    }
    if launch_output.cancelled {
        eyre::bail!(
            "{} was cancelled by Ctrl+C. See {}",
            kind.command_name(),
            launch_log.display()
        );
    }
    if !launch_output.status.success() {
        eyre::bail!(
            "{} exited with {}. See {}",
            kind.command_name(),
            launch_output.status,
            launch_log.display()
        );
    }
    if matches!(kind, RunKind::GameTestServer) {
        let Some(pass_count) = extract_required_gametest_pass_count(&launch_output.combined) else {
            let running_count = extract_running_gametest_count(&launch_output.combined)
                .map_or_else(|| "unknown".to_string(), |count| count.to_string());
            eyre::bail!(
                "{} exited successfully but did not report a required game-test pass count (running count: {}). See {}",
                kind.command_name(),
                running_count,
                launch_log.display()
            );
        };
        if pass_count == 0 {
            eyre::bail!(
                "{} reported 0 required game tests passed. See {}",
                kind.command_name(),
                launch_log.display()
            );
        }
        tracing::info!("Validated {pass_count} required game tests passed.");
        if private_game_test {
            // The owned JVM has exited. Keep failed worlds for diagnosis; a
            // successful world's terrain has no value after its test receipt.
            clean_gametest_server_world(&session.receipt.session_dir, &working_dir)?;
        }
    }
    if matches!(kind, RunKind::ClientSmoke) {
        if !launch_output.combined.contains("SFM_CLIENT_SMOKE_READY") {
            eyre::bail!(
                "{} exited successfully but did not report title-screen readiness. See {}",
                kind.command_name(),
                launch_log.display()
            );
        }
        tracing::info!("Validated client reached the title screen.");
    }
    if matches!(kind, RunKind::ClientPuppet) {
        if let Some(failure) = extract_client_puppet_failure(&launch_output.combined) {
            eyre::bail!(
                "{} reported {} required and {} optional game-test failures (required count: {}, total: {}). See {}",
                kind.command_name(),
                failure.required_failed,
                failure.optional_failed,
                failure.required_count,
                failure.total_count,
                launch_log.display()
            );
        }
        let Some(pass_count) = extract_client_puppet_pass_count(&launch_output.combined) else {
            eyre::bail!(
                "{} exited successfully but did not report a client puppet pass count. See {}",
                kind.command_name(),
                launch_log.display()
            );
        };
        if pass_count == 0 {
            eyre::bail!(
                "{} reported 0 required game tests passed. See {}",
                kind.command_name(),
                launch_log.display()
            );
        }
        tracing::info!("Validated client puppet completed {pass_count} required game tests.");
    }
    if matches!(kind, RunKind::GameTestPreview) {
        validate_game_puppet_completion(
            &launch_output.combined,
            &launch_log,
            run_options.game_puppet_keep_open,
        )?;
        let manifest = publish_game_puppet_preview_artifacts(
            plan,
            &working_dir,
            run_options,
            &launch_output.combined,
        )?;
        tracing::info!(
            artifact_manifest = %manifest.display(),
            "Published game puppet preview artifacts"
        );
    }
    #[cfg(windows)]
    session.recheck_shared_snapshot(snapshot, &context.cancellation_token)?;
    #[cfg(windows)]
    if let Some(inputs) = owned_inputs {
        match session.close_for_retirement() {
            Ok(()) => match inputs.retire() {
                Ok((files, bytes)) => tracing::info!(
                    files,
                    bytes,
                    "Retired private immutable inputs from completed bounded session"
                ),
                Err(error) => tracing::warn!(%error,
                    "Bounded run completed; private input retirement was incomplete or skipped"),
            },
            Err(error) => tracing::warn!(%error,
                "Bounded run completed; session receipt could not close before retirement; retaining inputs"),
        }
    }
    tracing::info!(
        phase = "warm_run_postlaunch",
        elapsed_ms = post_launch_started.elapsed().as_millis(),
        "warm_run_stage"
    );
    Ok(())
}

#[cfg(windows)]
fn uses_shared_runtime_roots(
    loader: &LoaderToolchainKind,
    kind: RunKind,
    hotswap_port: Option<u16>,
) -> bool {
    hotswap_port.is_none()
        && (matches!(kind, RunKind::GameTestServer)
            || (*loader == LoaderToolchainKind::ForgeGradleForge
                && matches!(kind, RunKind::Client | RunKind::ClientSmoke)))
}

#[cfg(all(test, windows))]
#[test]
fn headless_tests_use_shared_roots_for_every_loader_and_jdwp_uses_private_output() {
    let forge = LoaderToolchainKind::ForgeGradleForge;
    let neo = LoaderToolchainKind::NeoGradleUserdev;
    assert!(uses_shared_runtime_roots(&forge, RunKind::Client, None));
    assert!(uses_shared_runtime_roots(
        &forge,
        RunKind::ClientSmoke,
        None
    ));
    assert!(!uses_shared_runtime_roots(
        &forge,
        RunKind::Client,
        Some(5005)
    ));
    for loader in [&forge, &neo, &LoaderToolchainKind::ForgeGradleNeoForgeGroup] {
        assert!(uses_shared_runtime_roots(
            loader,
            RunKind::GameTestServer,
            None
        ));
        assert!(!uses_shared_runtime_roots(
            loader,
            RunKind::GameTestServer,
            Some(5005)
        ));
    }
    assert!(!uses_shared_runtime_roots(&neo, RunKind::Client, None));
}

#[cfg(windows)]
const fn retires_successful_session_inputs(kind: RunKind) -> bool {
    matches!(
        kind,
        RunKind::Client | RunKind::GameTestServer | RunKind::ClientSmoke
    )
}

#[cfg(all(test, windows))]
mod successful_session_retirement_tests {
    use super::RunKind;
    use super::retires_successful_session_inputs;

    #[test]
    fn ordinary_client_joins_existing_successful_run_retirement() {
        assert!(retires_successful_session_inputs(RunKind::Client));
        assert!(retires_successful_session_inputs(RunKind::ClientSmoke));
        assert!(retires_successful_session_inputs(RunKind::GameTestServer));
        for kind in [
            RunKind::ClientPuppet,
            RunKind::GameTestPreview,
            RunKind::Server,
            RunKind::Data,
            RunKind::Test,
        ] {
            assert!(!retires_successful_session_inputs(kind));
        }
    }
}

const JUNIT_EVENT_PREFIX: &str = "SFM_JUNIT\t";
const JUNIT_EVENT_RUNNER_MAIN_CLASS: &str = "dev.teamdman.sfm.toolchain.SfmJUnitRunner";
const JUNIT_EVENT_RUNNER_SOURCE: &str = include_str!("junit_event_runner.java");

#[tracing::instrument(
    level = "info",
    skip_all,
    fields(
        branch = %plan.target_label(),
        mc = %plan.minecraft_version,
        dry_run,
        action = ?test_options.action,
        filter = test_options.filter.as_deref().unwrap_or(""),
        no_capture = test_options.no_capture,
    )
)]
fn execute_junit_tests(
    plan: &BuildPlan,
    dry_run: bool,
    test_options: &RunTestOptions,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    cancellation_token.bail_if_cancelled()?;
    let context = ExecutionContext::new(plan, cancellation_token.clone())?;
    execute_junit_tests_with_context(&context, dry_run, test_options)
}

#[expect(
    clippy::too_many_lines,
    reason = "JUnit execution mirrors the run setup flow while avoiding Gradle."
)]
fn execute_junit_tests_with_context(
    context: &ExecutionContext<'_>,
    dry_run: bool,
    test_options: &RunTestOptions,
) -> eyre::Result<()> {
    let plan = context.plan;
    #[cfg(target_os = "linux")]
    if linux_forge_cache::eligible(plan) {
        linux_forge_cache::reopen_for_consumer(context)?;
        if context
            .selected_dependency_remaps
            .lock()
            .map_err(|_poisoned| eyre::eyre!("selected remaps poisoned"))?
            .is_none()
        {
            linux_forge_cache::dependencies(context, true)?;
        }
    }
    plan.recheck_named_inputs()?;
    let prepared_junit = if matches!(test_options.action, RunTestAction::Compile) {
        junit_inputs::prepare_for_compile_plan(plan, test_options, &context.cancellation_token)?
    } else {
        junit_inputs::prepare_for_plan(plan, test_options, &context.cancellation_token)?
    };
    let project_root = plan.cache_dir.join("project");
    let classes_dir = project_root.join("classes");
    let staged_resources_dir = project_root.join("staged-resources");
    let test_classes_dir = project_root.join("test").join("classes");
    let test_resources_dir = project_root.join("test").join("resources");
    let run_state_dir = plan
        .cache_dir
        .join("run")
        .join(RunKind::Test.command_name());
    fs::create_dir_all(&run_state_dir)?;

    let locked_resolver = Resolver::new(
        plan.maven_cache_dir.clone(),
        plan.repositories.clone(),
        plan.refresh,
        plan.allow_local_artifact_cache,
        plan.artifact_sources.clone(),
        plan.lockfile.clone(),
        plan.lockfile.clone(),
        context.cancellation_token.clone(),
    )?
    .with_cache_owner(plan.cache_owner.clone())
    .with_build_environment(&plan.host, &plan.java_trust);
    let test_resolver = Resolver::new(
        plan.maven_cache_dir.clone(),
        plan.repositories.clone(),
        plan.refresh,
        plan.allow_local_artifact_cache,
        plan.artifact_sources.clone(),
        plan.lockfile.clone(),
        plan.lockfile.clone(),
        context.cancellation_token.clone(),
    )?
    .with_cache_owner(plan.cache_owner.clone())
    .with_build_environment(&plan.host, &plan.java_trust);
    context.bail_if_cancelled()?;

    let antlr_classpath = resolve_antlr_classpath(context, &locked_resolver)?;
    let base_classpath =
        resolve_project_compile_classpath(context, &locked_resolver, &antlr_classpath)?;

    let test_compile_dependencies = if let Some(prepared) = &prepared_junit {
        fs::write(
            run_state_dir.join("prepared-junit-inputs.json"),
            facet_json::to_string_pretty(prepared)?,
        )?;
        prepared.classpath(true)
    } else {
        resolve_test_dependency_classpath(context, &test_resolver, TestClasspathKind::Compile)?
    };
    context.bail_if_cancelled()?;

    let mut test_compile_classpath = base_classpath.clone();
    test_compile_classpath.extend(test_compile_dependencies.iter().cloned());
    test_compile_classpath = dedup_paths_preserve_order(test_compile_classpath);

    let mut upstream_fingerprint_paths = vec![classes_dir.clone(), staged_resources_dir.clone()];
    upstream_fingerprint_paths.extend(test_compile_classpath.iter().cloned());
    let upstream_fingerprint = input_fingerprint(
        context,
        "javac-test-upstream",
        &upstream_fingerprint_paths,
        &[
            plan.java.cache_identity(),
            plan.java_release.to_string(),
            format!("{:?}", plan.loader_toolchain.kind),
        ],
    )?;

    let started = Instant::now();
    tracing::info!("Build node compile-test: start");
    if prepared_junit.is_some() {
        junit_inputs::PreparedJunitInputs::recheck(plan, &context.cancellation_token)?;
    }
    compile_optional_java_source_set(
        context,
        "test",
        &test_compile_classpath,
        &classes_dir,
        &test_classes_dir,
        &upstream_fingerprint,
        prepared_junit.as_ref(),
    )
    .wrap_err("Failed to compile test source set")?;
    stage_optional_resource_source_set(context, "test", &test_resources_dir, &[])
        .wrap_err("Failed to stage test resources")?;
    tracing::info!(
        "Build node compile-test: done in {} ms",
        started.elapsed().as_millis()
    );
    context.bail_if_cancelled()?;

    if matches!(test_options.action, RunTestAction::Compile) {
        write_artifact_lockfile_with_extra_cache_paths(plan, &test_compile_dependencies)?;
        context.write_node_state(
            "run-compile",
            &["Rust-owned main/gametest/datagen/test outputs"],
            &[test_classes_dir, test_resources_dir],
            if dry_run { "dry-run" } else { "complete" },
        )?;
        tracing::info!(
            "Compiled all Java source sets (main, gametest, datagen, test) without launch."
        );
        return Ok(());
    }

    let (test_runtime_dependencies, console_launcher) = if let Some(prepared) = &prepared_junit {
        junit_inputs::PreparedJunitInputs::recheck(plan, &context.cancellation_token)?;
        (prepared.classpath(false), prepared.console())
    } else {
        (
            resolve_test_dependency_classpath(context, &test_resolver, TestClasspathKind::Runtime)?,
            resolve_junit_console_standalone(context, &test_resolver)?.cache_path,
        )
    };
    context.bail_if_cancelled()?;

    // The transformed compile jar intentionally omits vanilla resources. Plain
    // JUnit still needs those resources: Language initializes when Brigadier
    // formats its first translated error, even without a Minecraft client.
    // Reuse the locked resource-only runtime jar, never the obfuscated client
    // jar (which would introduce a competing set of Minecraft classes).
    let minecraft_resources = ensure_client_extra_jar(context)?;
    let test_runtime_classpath = build_junit_runtime_classpath(
        &project_root,
        minecraft_resources,
        base_classpath
            .into_iter()
            .chain(test_compile_dependencies.iter().cloned())
            .chain(test_runtime_dependencies.iter().cloned()),
    );

    let runtime_classpath_file = run_state_dir.join("testRuntimeClasspath.txt");
    write_classpath_file(&runtime_classpath_file, &test_runtime_classpath)?;
    let runner_classes_dir =
        compile_junit_event_runner(context, &console_launcher, prepared_junit.as_ref())?;
    let argfile = run_state_dir.join("junit.java.args");
    let test_source_root = plan.minecraft_dir.join("src").join("test").join("java");
    let mut command_classpath = vec![runner_classes_dir.clone(), console_launcher.clone()];
    command_classpath.extend(test_runtime_classpath.iter().cloned());
    write_junit_runner_argfile(
        &argfile,
        &command_classpath,
        &test_classes_dir,
        &test_source_root,
        test_options,
        java_tool_option_host(plan),
    )?;

    let fixture = junit_fixture::JunitFixture::prepare(plan, &context.cancellation_token)?;
    let logging = fixture
        .as_ref()
        .map(|_| junit_logging::JunitLogging::prepare(&plan.cache_dir, &run_state_dir))
        .transpose()?;
    let working_directory = fixture.as_ref().map_or(
        plan.minecraft_dir.as_path(),
        junit_fixture::JunitFixture::root,
    );
    let working_directory_record = run_state_dir.join("junit-working-directory.json");
    let working_directory_identity = junit_fixture::write_working_directory_record(
        &plan.cache_dir,
        &working_directory_record,
        working_directory,
        fixture.as_ref(),
        logging.as_ref(),
    )?;

    let junit_launch_inputs = prepared_junit
        .as_ref()
        .map(|_| {
            junit_inputs::LaunchInputs::capture_for_directory(
                &run_state_dir,
                &working_directory_identity,
            )
        })
        .transpose()?;
    let mut extra_cache_paths = Vec::new();
    extra_cache_paths.extend(test_compile_dependencies);
    extra_cache_paths.extend(test_runtime_dependencies);
    extra_cache_paths.push(console_launcher.clone());
    write_artifact_lockfile_with_extra_cache_paths(plan, &extra_cache_paths)?;

    tracing::info!("Launching JUnit tests from {}", working_directory.display());
    tracing::info!("JUnit args: {}", argfile.display());
    if let Some(logging) = &logging {
        tracing::info!(log_file = %logging.log_file().display(), "JUnit JVM logging output");
    }
    tracing::info!(
        runtime_classpath_entries = test_runtime_classpath.len(),
        argfile = %argfile.display(),
        "junit_test_setup_complete"
    );

    let console_log = run_state_dir.join("console.log");
    if dry_run {
        context.write_node_state(
            "run-test",
            &["SFM JUnit event runner", "Rust-owned test outputs"],
            &[
                argfile.clone(),
                runtime_classpath_file,
                runner_classes_dir,
                test_classes_dir,
                test_resources_dir,
                working_directory_record,
            ],
            "dry-run",
        )?;
        tracing::info!("Dry run prepared runTest launch setup and skipped JUnit execution.");
        tracing::info!(argfile = %argfile.display(), "run_test_dry_run_skip_launch");
        return Ok(());
    }

    if prepared_junit.is_some() {
        junit_inputs::PreparedJunitInputs::recheck(plan, &context.cancellation_token)?;
    }
    if let Some(launch_inputs) = &junit_launch_inputs {
        launch_inputs.recheck(&run_state_dir)?;
    }
    if let Some(fixture) = &fixture {
        fixture.recheck(plan, &context.cancellation_token)?;
    }
    if let Some(logging) = &logging {
        logging.recheck()?;
    }
    let mut command = Command::new(&plan.java.executable);
    plan.host.configure_java_process(&mut command);
    let java_trust =
        plan.java_trust
            .configure_java(&mut command, false, plan.java.major_version)?;
    command
        .arg(format!("@{}", argfile.display()))
        .current_dir(working_directory);
    if let Some((repo, label)) = &test_options.icon_coverage {
        command
            .env("SFM_ICON_COVERAGE_ROOT", repo)
            .env("SFM_ICON_COVERAGE_RUN", label);
    }
    context.recheck_compiler_image()?;
    let started = Instant::now();
    let output =
        run_command_capture_output(&context.cancellation_token, &mut command, "junit-test")
            .wrap_err_with(|| {
                format!(
                    "Failed to launch JUnit tests using {}",
                    plan.java.executable.display()
                )
            })?;
    super::java_trust::JavaTrust::recheck_optional(java_trust.as_deref())?;
    context.recheck_compiler_image()?;
    if let Some(logging) = &logging {
        logging.recheck()?;
    }
    if let Some(fixture) = &fixture {
        fixture.recheck(plan, &context.cancellation_token)?;
    }
    let report = process_junit_event_output(
        plan,
        test_options,
        &console_log,
        &output,
        started.elapsed().as_millis(),
    )?;
    if let Some(prepared) = &prepared_junit {
        junit_inputs::PreparedJunitInputs::recheck(plan, &context.cancellation_token)?;
        let launch_inputs = junit_launch_inputs
            .as_ref()
            .ok_or_else(|| eyre::eyre!("Prepared JUnit execution has no captured launch inputs"))?;
        launch_inputs.recheck(&run_state_dir)?;
        junit_inputs::write_execution_receipt(
            prepared,
            plan,
            test_options,
            &output,
            report.summary_message(),
            launch_inputs,
            &run_state_dir.join("junit-dependency-execution.json"),
        )?;
    }

    context.write_node_state(
        "run-test",
        &["SFM JUnit event runner", "Rust-owned test outputs"],
        &[
            argfile,
            runtime_classpath_file,
            console_log.clone(),
            runner_classes_dir,
            test_classes_dir,
            test_resources_dir,
            working_directory_record,
        ],
        if output.status.success() && !report.has_failed_tests_or_containers() {
            "complete"
        } else {
            "failed"
        },
    )?;

    if output.cancelled {
        eyre::bail!(
            "runTest was cancelled by Ctrl+C. See {}",
            console_log.display()
        );
    }
    if !output.status.success() || report.has_failed_tests_or_containers() {
        eyre::bail!(
            "runTest exited with {} ({}). See {}",
            output.status,
            report.summary_message(),
            console_log.display()
        );
    }
    if !report.protocol_errors.is_empty() {
        eyre::bail!(
            "runTest produced {} malformed protocol event(s). See {}",
            report.protocol_errors.len(),
            console_log.display()
        );
    }
    tracing::info!("JUnit tests completed successfully.");
    Ok(())
}

fn prepare_junit_runner_compilation(
    context: &ExecutionContext<'_>,
    console: &Path,
    source: &Path,
    classes: &Path,
    prepared_junit: Option<&junit_inputs::PreparedJunitInputs>,
) -> eyre::Result<junit_runner_compile::JunitRunnerCompile> {
    if let Some(prepared) = prepared_junit {
        junit_inputs::PreparedJunitInputs::recheck(context.plan, &context.cancellation_token)?;
        eyre::ensure!(
            prepared.console() == console,
            "JUnit runner console differs from its checked selection"
        );
    }
    junit_runner_compile::JunitRunnerCompile::prepare(
        console,
        source,
        classes,
        context.plan.java_release,
        context.plan.java.major_version,
    )
}

fn compile_junit_event_runner(
    context: &ExecutionContext<'_>,
    console_launcher: &Path,
    prepared_junit: Option<&junit_inputs::PreparedJunitInputs>,
) -> eyre::Result<PathBuf> {
    context.bail_if_cancelled()?;
    let runner_root = context.plan.cache_dir.join("junit-runner");
    let source_dir = runner_root
        .join("src")
        .join("dev")
        .join("teamdman")
        .join("sfm")
        .join("toolchain");
    let source_file = source_dir.join("SfmJUnitRunner.java");
    let classes_dir = runner_root.join("classes");
    fs::create_dir_all(&source_dir)?;
    write_file_if_changed(&source_file, JUNIT_EVENT_RUNNER_SOURCE.as_bytes())?;

    let argfile = runner_root.join("javac-junit-runner.args");
    let compilation = prepare_junit_runner_compilation(
        context,
        console_launcher,
        &source_file,
        &classes_dir,
        prepared_junit,
    )?;
    compilation.write_argfile(context, &argfile)?;
    let fingerprint = input_fingerprint(
        context,
        "javac-junit-runner",
        &[
            source_file.clone(),
            argfile.clone(),
            console_launcher.to_path_buf(),
        ],
        &[
            context.plan.java.cache_identity(),
            context.plan.java_release.to_string(),
        ],
    )?;
    let state_path = runner_root.join("javac-junit-runner.inputs.sha1");
    if cache_state_matches(context, &state_path, &fingerprint, &[&classes_dir])? {
        tracing::info!(
            "javac junit-runner: reused cached outputs at {}",
            classes_dir.display()
        );
        return Ok(classes_dir);
    }

    reset_cache_directory(&context.plan.cache_dir, &classes_dir)?;
    if prepared_junit.is_some() {
        junit_inputs::PreparedJunitInputs::recheck(context.plan, &context.cancellation_token)?;
    }
    compilation.recheck()?;
    let mut command = Command::new(javac_executable(&context.plan.java));
    context.plan.host.configure_java_process(&mut command);
    let java_trust = context.plan.java_trust.configure_java(
        &mut command,
        true,
        context.plan.java.major_version,
    )?;
    command.arg(format!("@{}", argfile.display()));
    let output = run_command_capture_output(
        &context.cancellation_token,
        &mut command,
        "javac-junit-runner",
    )
    .wrap_err("Failed to run javac for SFM JUnit event runner")?;
    super::java_trust::JavaTrust::recheck_optional(java_trust.as_deref())?;
    compilation.recheck()?;
    trace_subprocess_bytes(
        context.plan,
        "java-tool",
        "javac-junit-runner",
        "stdout",
        &output.stdout,
    );
    trace_subprocess_bytes(
        context.plan,
        "java-tool",
        "javac-junit-runner",
        "stderr",
        &output.stderr,
    );
    let log_path = runner_root.join("javac-junit-runner.log");
    let mut log = Vec::new();
    log.extend_from_slice(b"--- stdout ---\n");
    log.extend_from_slice(&output.stdout);
    log.extend_from_slice(b"\n--- stderr ---\n");
    log.extend_from_slice(&output.stderr);
    fs::write(&log_path, log)
        .wrap_err_with(|| format!("Failed to write {}", log_path.display()))?;
    if output.cancelled {
        eyre::bail!(
            "javac junit-runner was cancelled by Ctrl+C. See {}",
            log_path.display()
        );
    }
    if !output.status.success() {
        eyre::bail!(
            "javac junit-runner failed with {}. See {}",
            output.status,
            log_path.display()
        );
    }
    write_cache_state(&state_path, &fingerprint)?;
    Ok(classes_dir)
}

fn write_file_if_changed(path: &Path, bytes: &[u8]) -> eyre::Result<()> {
    if path.is_file() && fs::read(path).is_ok_and(|existing| existing == bytes) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, bytes).wrap_err_with(|| format!("Failed to write {}", path.display()))
}

fn build_junit_runtime_classpath(
    project_root: &Path,
    minecraft_resources: PathBuf,
    dependencies: impl IntoIterator<Item = PathBuf>,
) -> Vec<PathBuf> {
    let mut classpath = vec![
        project_root.join("test").join("classes"),
        project_root.join("test").join("resources"),
        project_root.join("staged-resources"),
        project_root.join("classes"),
        minecraft_resources,
    ];
    classpath.extend(dependencies);
    dedup_paths_preserve_order(classpath)
}

fn write_junit_runner_argfile(
    argfile: &Path,
    command_classpath: &[PathBuf],
    test_classes_dir: &Path,
    test_source_root: &Path,
    test_options: &RunTestOptions,
    host: Option<&MinecraftToolchainEnvironment>,
) -> eyre::Result<()> {
    if let Some(parent) = argfile.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut args = Vec::new();
    java_mitigation::prepend_java4shell_mitigation_args(&mut args, host);
    args.extend([
        "-cp".to_string(),
        join_classpath(command_classpath),
        JUNIT_EVENT_RUNNER_MAIN_CLASS.to_string(),
        "--mode".to_string(),
        match test_options.action {
            RunTestAction::Run => "run".to_string(),
            RunTestAction::List => "list".to_string(),
            RunTestAction::Compile => "compile".to_string(),
        },
        "--classpath-root".to_string(),
        test_classes_dir.display().to_string(),
        "--source-root".to_string(),
        test_source_root.display().to_string(),
    ]);
    if let Some(filter) = test_options
        .filter
        .as_ref()
        .filter(|filter| !filter.trim().is_empty())
    {
        args.extend(["--filter".to_string(), filter.clone()]);
    }
    fs::write(
        argfile,
        args.into_iter()
            .map(escape_argfile_arg)
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .wrap_err_with(|| format!("Failed to write {}", argfile.display()))
}

#[derive(Clone, Debug, Default)]
struct JunitTestInfo {
    unique_id: String,
    display_name: String,
    legacy_name: String,
    source_path: String,
}

impl JunitTestInfo {
    fn label(&self) -> &str {
        if !self.legacy_name.is_empty() {
            &self.legacy_name
        } else if !self.display_name.is_empty() {
            &self.display_name
        } else {
            "unknown-test"
        }
    }

    fn key(&self) -> String {
        if self.unique_id.is_empty() {
            self.label().to_string()
        } else {
            self.unique_id.clone()
        }
    }

    fn uri(&self) -> String {
        vscode_file_uri_for_path(&self.source_path)
    }
}

#[derive(Clone, Debug)]
struct JunitCapturedOutput {
    stream: String,
    line: String,
}

#[derive(Clone, Debug)]
struct JunitFinishedTest {
    info: JunitTestInfo,
    status: String,
    throwable_type: String,
    throwable_message: String,
    stack_trace: String,
}

use super::junit_summary::JunitSummary;

#[derive(Clone, Debug)]
enum JunitProtocolEvent {
    Test(JunitTestInfo),
    Started(JunitTestInfo),
    Skipped {
        info: JunitTestInfo,
        reason: String,
    },
    Output {
        stream: String,
        info: JunitTestInfo,
        line: String,
    },
    Finished(JunitFinishedTest),
    Summary(JunitSummary),
    ListSummary {
        count: u64,
    },
    RunnerError {
        message: String,
        stack_trace: String,
    },
}

#[derive(Debug, Default)]
struct JunitExecutionReport {
    summary: Option<JunitSummary>,
    list_count: Option<u64>,
    listed_tests: Vec<JunitTestInfo>,
    failures: Vec<JunitFinishedTest>,
    runner_errors: Vec<String>,
    protocol_errors: Vec<String>,
    non_protocol_stdout: Vec<String>,
    child_stderr: Vec<String>,
}

impl JunitExecutionReport {
    fn has_failed_tests_or_containers(&self) -> bool {
        self.summary
            .as_ref()
            .is_some_and(|s| s.tests_failed > 0 || s.containers_failed > 0)
    }
    fn summary_message(&self) -> String {
        if let Some(summary) = self.summary.as_ref() {
            return format!(
                "{} found, {} started, {} passed, {} failed, {} skipped, {} aborted; {} containers found, {} containers failed",
                summary.tests_found,
                summary.tests_started,
                summary.tests_succeeded,
                summary.tests_failed,
                summary.tests_skipped,
                summary.tests_aborted,
                summary.containers_found,
                summary.containers_failed
            );
        }
        if let Some(count) = self.list_count {
            return format!("{count} discovered");
        }
        "no JUnit summary received".to_string()
    }
}

fn process_junit_event_output(
    plan: &BuildPlan,
    test_options: &RunTestOptions,
    console_log: &Path,
    output: &CancellableOutput,
    duration_ms: u128,
) -> eyre::Result<JunitExecutionReport> {
    let mut report = JunitExecutionReport::default();
    let mut events = Vec::new();
    let mut captured_outputs: BTreeMap<String, Vec<JunitCapturedOutput>> = BTreeMap::new();
    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        match parse_junit_protocol_line(line) {
            Some(Ok(event)) => {
                process_junit_event(
                    plan,
                    test_options,
                    &mut report,
                    &mut captured_outputs,
                    &event,
                );
                events.push(event);
            }
            Some(Err(error)) => report.protocol_errors.push(error.to_string()),
            None => report.non_protocol_stdout.push(line.to_string()),
        }
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    report
        .child_stderr
        .extend(stderr.lines().map(ToString::to_string));

    if test_options.no_capture || !output.status.success() {
        for line in &report.non_protocol_stdout {
            trace_subprocess_line("java-tool", "junit-test", "stdout", line);
        }
        for line in &report.child_stderr {
            trace_subprocess_line("java-tool", "junit-test", "stderr", line);
        }
    }

    emit_junit_terminal_summary(plan, test_options, &report);
    write_junit_event_console_log(console_log, output, duration_ms, &events, &report)?;
    Ok(report)
}

fn process_junit_event(
    plan: &BuildPlan,
    test_options: &RunTestOptions,
    report: &mut JunitExecutionReport,
    captured_outputs: &mut BTreeMap<String, Vec<JunitCapturedOutput>>,
    event: &JunitProtocolEvent,
) {
    match event {
        JunitProtocolEvent::Test(info) => {
            report.listed_tests.push(info.clone());
            trace_junit_test_list_entry(plan, info);
        }
        JunitProtocolEvent::Started(_) => {}
        JunitProtocolEvent::Skipped { info, reason } => {
            if test_options.no_capture {
                trace_junit_test_line(plan, info, "stdout", &format!("skipped: {reason}"));
            }
        }
        JunitProtocolEvent::Output { stream, info, line } => {
            captured_outputs
                .entry(info.key())
                .or_default()
                .push(JunitCapturedOutput {
                    stream: stream.clone(),
                    line: line.clone(),
                });
            if test_options.no_capture {
                trace_junit_test_line(plan, info, stream, line);
            }
        }
        JunitProtocolEvent::Finished(finished) => {
            if finished.status != "SUCCESSFUL" {
                if !test_options.no_capture {
                    for captured in captured_outputs
                        .get(&finished.info.key())
                        .into_iter()
                        .flat_map(|outputs| outputs.iter())
                    {
                        trace_junit_test_line(
                            plan,
                            &finished.info,
                            &captured.stream,
                            &captured.line,
                        );
                    }
                }
                trace_junit_test_failure(plan, finished);
                report.failures.push(finished.clone());
            }
        }
        JunitProtocolEvent::Summary(summary) => {
            report.summary = Some(summary.clone());
        }
        JunitProtocolEvent::ListSummary { count } => {
            report.list_count = Some(*count);
        }
        JunitProtocolEvent::RunnerError {
            message,
            stack_trace,
        } => {
            report.runner_errors.push(message.clone());
            let info = JunitTestInfo::default();
            trace_junit_test_line(plan, &info, "stderr", message);
            for line in stack_trace.lines() {
                trace_junit_test_line(plan, &info, "stderr", line);
            }
        }
    }
}

fn emit_junit_terminal_summary(
    plan: &BuildPlan,
    test_options: &RunTestOptions,
    report: &JunitExecutionReport,
) {
    let _span =
        tracing::info_span!("junit_terminal_summary", branch = %plan.target_label()).entered();
    let source = "java-tool";
    let process = "junit-test";
    match test_options.action {
        RunTestAction::Compile => {
            tracing::info!(
                source,
                process,
                "Compiled test source set; no JUnit launch requested."
            );
        }
        RunTestAction::List => {
            let count = report
                .list_count
                .unwrap_or(report.listed_tests.len() as u64);
            tracing::info!(source, process, "Discovered {count} JUnit tests.");
        }
        RunTestAction::Run => {
            if let Some(summary) = report.summary.as_ref() {
                tracing::info!(
                    source,
                    process,
                    "JUnit tests: {} found, {} started, {} passed, {} failed, {} skipped, {} aborted; {} containers found, {} containers failed.",
                    summary.tests_found,
                    summary.tests_started,
                    summary.tests_succeeded,
                    summary.tests_failed,
                    summary.tests_skipped,
                    summary.tests_aborted,
                    summary.containers_found,
                    summary.containers_failed
                );
            }
        }
    }
}

fn trace_junit_test_list_entry(plan: &BuildPlan, info: &JunitTestInfo) {
    let _span =
        tracing::info_span!("junit_test_list_entry", branch = %plan.target_label()).entered();
    let source = "java-tool";
    let process = "junit-test";
    let test = info.label();
    let test_uri = info.uri();
    tracing::info!(
        source,
        process,
        test = %test,
        test_uri = %test_uri,
        "{test}"
    );
}

fn trace_junit_test_line(plan: &BuildPlan, info: &JunitTestInfo, stream: &str, line: &str) {
    let _span = tracing::info_span!("junit_test_output", branch = %plan.target_label()).entered();
    let source = "java-tool";
    let process = "junit-test";
    let test = info.label();
    let test_uri = info.uri();
    tracing::info!(
        source,
        process,
        stream = %stream,
        test = %test,
        test_uri = %test_uri,
        "{line}"
    );
}

fn trace_junit_test_failure(plan: &BuildPlan, failure: &JunitFinishedTest) {
    let _span = tracing::info_span!("junit_test_failure", branch = %plan.target_label()).entered();
    let source = "java-tool";
    let process = "junit-test";
    let stream = "stderr";
    let test = failure.info.label();
    let test_uri = failure.info.uri();
    let message = if failure.throwable_message.is_empty() {
        failure.throwable_type.as_str()
    } else {
        failure.throwable_message.as_str()
    };
    tracing::error!(
        source,
        process,
        stream,
        test = %test,
        test_uri = %test_uri,
        "JUnit test failed ({}) {message}",
        failure.status
    );
    for line in failure.stack_trace.lines() {
        tracing::error!(
            source,
            process,
            stream,
            test = %test,
            test_uri = %test_uri,
            "{line}"
        );
    }
}

fn parse_junit_protocol_line(line: &str) -> Option<eyre::Result<JunitProtocolEvent>> {
    let rest = line.strip_prefix(JUNIT_EVENT_PREFIX)?;
    Some(parse_junit_protocol_event(rest))
}

fn parse_junit_protocol_event(rest: &str) -> eyre::Result<JunitProtocolEvent> {
    let mut parts = rest.split('\t');
    let event = parts
        .next()
        .ok_or_else(|| eyre::eyre!("JUnit protocol line did not include an event name"))?;
    let fields = parts
        .map(decode_junit_protocol_field)
        .collect::<eyre::Result<Vec<_>>>()?;
    match event {
        "test" => {
            expect_junit_field_count(event, &fields, 4)?;
            Ok(JunitProtocolEvent::Test(junit_info_from_fields(&fields, 0)))
        }
        "started" => {
            expect_junit_field_count(event, &fields, 4)?;
            Ok(JunitProtocolEvent::Started(junit_info_from_fields(
                &fields, 0,
            )))
        }
        "skipped" => {
            expect_junit_field_count(event, &fields, 5)?;
            Ok(JunitProtocolEvent::Skipped {
                info: junit_info_from_fields(&fields, 0),
                reason: fields[4].clone(),
            })
        }
        "output" => {
            expect_junit_field_count(event, &fields, 6)?;
            Ok(JunitProtocolEvent::Output {
                stream: fields[0].clone(),
                info: junit_info_from_fields(&fields, 1),
                line: fields[5].clone(),
            })
        }
        "finished" => {
            expect_junit_field_count(event, &fields, 8)?;
            Ok(JunitProtocolEvent::Finished(JunitFinishedTest {
                info: junit_info_from_fields(&fields, 0),
                status: fields[4].clone(),
                throwable_type: fields[5].clone(),
                throwable_message: fields[6].clone(),
                stack_trace: fields[7].clone(),
            }))
        }
        "summary" => {
            expect_junit_field_count(event, &fields, 8)?;
            Ok(JunitProtocolEvent::Summary(JunitSummary {
                tests_found: parse_junit_u64(event, "tests_found", &fields[0])?,
                tests_started: parse_junit_u64(event, "tests_started", &fields[1])?,
                tests_succeeded: parse_junit_u64(event, "tests_succeeded", &fields[2])?,
                tests_failed: parse_junit_u64(event, "tests_failed", &fields[3])?,
                tests_skipped: parse_junit_u64(event, "tests_skipped", &fields[4])?,
                tests_aborted: parse_junit_u64(event, "tests_aborted", &fields[5])?,
                containers_found: parse_junit_u64(event, "containers_found", &fields[6])?,
                containers_failed: parse_junit_u64(event, "containers_failed", &fields[7])?,
            }))
        }
        "list_summary" => {
            expect_junit_field_count(event, &fields, 1)?;
            Ok(JunitProtocolEvent::ListSummary {
                count: parse_junit_u64(event, "count", &fields[0])?,
            })
        }
        "runner_error" => {
            expect_junit_field_count(event, &fields, 2)?;
            Ok(JunitProtocolEvent::RunnerError {
                message: fields[0].clone(),
                stack_trace: fields[1].clone(),
            })
        }
        _ => { eyre::bail!("Unknown JUnit protocol event: {event}"); },
    }
}

fn decode_junit_protocol_field(field: &str) -> eyre::Result<String> {
    let bytes = BASE64_STANDARD
        .decode(field)
        .wrap_err("Failed to decode JUnit protocol field as base64")?;
    String::from_utf8(bytes).wrap_err("JUnit protocol field was not UTF-8")
}

fn expect_junit_field_count(event: &str, fields: &[String], expected: usize) -> eyre::Result<()> {
    if fields.len() != expected {
        eyre::bail!(
            "JUnit protocol event {event} expected {expected} field(s), got {}",
            fields.len()
        );
    }
    Ok(())
}

fn junit_info_from_fields(fields: &[String], offset: usize) -> JunitTestInfo {
    JunitTestInfo {
        unique_id: fields[offset].clone(),
        display_name: fields[offset + 1].clone(),
        legacy_name: fields[offset + 2].clone(),
        source_path: fields[offset + 3].clone(),
    }
}

fn parse_junit_u64(event: &str, field: &str, value: &str) -> eyre::Result<u64> {
    value
        .parse::<u64>()
        .wrap_err_with(|| format!("JUnit protocol event {event} field {field} was not a number"))
}

fn write_junit_event_console_log(
    log_path: &Path,
    output: &CancellableOutput,
    duration_ms: u128,
    events: &[JunitProtocolEvent],
    report: &JunitExecutionReport,
) -> eyre::Result<()> {
    let mut log = String::new();
    writeln!(log, "tool=junit-test")?;
    writeln!(log, "main={JUNIT_EVENT_RUNNER_MAIN_CLASS}")?;
    writeln!(log, "status={}", output.status)?;
    writeln!(log, "cancelled={}", output.cancelled)?;
    writeln!(log, "duration_ms={duration_ms}")?;
    writeln!(log, "summary={}", report.summary_message())?;
    writeln!(log)?;
    writeln!(log, "--- events ---")?;
    for event in events {
        write_junit_event_log_line(&mut log, event)?;
    }
    if !report.non_protocol_stdout.is_empty() {
        writeln!(log)?;
        writeln!(log, "--- non-protocol stdout ---")?;
        for line in &report.non_protocol_stdout {
            writeln!(log, "{line}")?;
        }
    }
    if !report.child_stderr.is_empty() {
        writeln!(log)?;
        writeln!(log, "--- child stderr ---")?;
        for line in &report.child_stderr {
            writeln!(log, "{line}")?;
        }
    }
    fs::write(log_path, log).wrap_err_with(|| format!("Failed to write {}", log_path.display()))
}

fn write_junit_event_log_line(log: &mut String, event: &JunitProtocolEvent) -> eyre::Result<()> {
    match event {
        JunitProtocolEvent::Test(info) => {
            writeln!(log, "test {}", info.label())?;
        }
        JunitProtocolEvent::Started(info) => {
            writeln!(log, "started {}", info.label())?;
        }
        JunitProtocolEvent::Skipped { info, reason } => {
            writeln!(log, "skipped {}: {reason}", info.label())?;
        }
        JunitProtocolEvent::Output { stream, info, line } => {
            writeln!(log, "{stream} {}: {line}", info.label())?;
        }
        JunitProtocolEvent::Finished(finished) => {
            writeln!(
                log,
                "finished {}: {}",
                finished.info.label(),
                finished.status
            )?;
            if !finished.throwable_type.is_empty() {
                writeln!(
                    log,
                    "  failure_type={}\n  failure_message={}",
                    finished.throwable_type, finished.throwable_message
                )?;
                writeln!(log, "{}", finished.stack_trace)?;
            }
        }
        JunitProtocolEvent::Summary(summary) => {
            // Retain the canonical machine summary as well as its human rendering.
            // Consumers must preserve started and failed-container counts exactly.
            let fields = [
                summary.tests_found,
                summary.tests_started,
                summary.tests_succeeded,
                summary.tests_failed,
                summary.tests_skipped,
                summary.tests_aborted,
                summary.containers_found,
                summary.containers_failed,
            ];
            write!(log, "{JUNIT_EVENT_PREFIX}summary")?;
            for count in fields {
                write!(log, "\t{}", BASE64_STANDARD.encode(count.to_string()))?;
            }
            writeln!(log)?;
            writeln!(
                log,
                "summary: {} found, {} passed, {} failed, {} skipped, {} aborted",
                summary.tests_found,
                summary.tests_succeeded,
                summary.tests_failed,
                summary.tests_skipped,
                summary.tests_aborted
            )?;
            writeln!(
                log,
                "containers: {} found, {} failed",
                summary.containers_found, summary.containers_failed
            )?;
        }
        JunitProtocolEvent::ListSummary { count } => {
            writeln!(log, "list_summary: {count} discovered")?;
        }
        JunitProtocolEvent::RunnerError {
            message,
            stack_trace,
        } => {
            writeln!(log, "runner_error: {message}")?;
            writeln!(log, "{stack_trace}")?;
        }
    }
    Ok(())
}

fn vscode_file_uri_for_path(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let path = percent_encode_uri_path_for_junit(&path.replace('\\', "/"));
    format!("vscode://file/{path}:1:1")
}

fn percent_encode_uri_path_for_junit(path: &str) -> String {
    let mut output = String::with_capacity(path.len());
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b':' | b'-' | b'_' | b'.' | b'~' => {
                output.push(char::from(byte));
            }
            byte => {
                const HEX: &[u8; 16] = b"0123456789ABCDEF";
                output.push('%');
                output.push(char::from(HEX[usize::from(byte >> 4)]));
                output.push(char::from(HEX[usize::from(byte & 0x0F)]));
            }
        }
    }
    output
}

#[derive(Clone, Copy, Debug)]
enum TestClasspathKind {
    Compile,
    Runtime,
}

fn resolve_test_dependency_classpath(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
    kind: TestClasspathKind,
) -> eyre::Result<Vec<PathBuf>> {
    context.bail_if_cancelled()?;
    let dependencies = context.plan.parsed_dependencies()?;
    let configurations: &[&str] = match kind {
        TestClasspathKind::Compile => &["testImplementation", "testCompileOnly"],
        TestClasspathKind::Runtime => &["testImplementation", "testRuntimeOnly"],
    };
    let roots = dependencies
        .iter()
        .filter(|dependency| {
            !dependency.loader_managed()
                && configurations.contains(&dependency.configuration.as_str())
        })
        .map(|dependency| {
            (
                dependency.configuration.as_str(),
                dependency.coordinate.clone(),
            )
        })
        .collect::<Vec<_>>();
    resolve_dependency_artifact_closure(context, resolver, "test-dependency", roots)
}

fn resolve_dependency_artifact_closure(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
    artifact_prefix: &str,
    roots: Vec<(&str, MavenCoordinate)>,
) -> eyre::Result<Vec<PathBuf>> {
    let mut seen = BTreeSet::new();
    let mut queue = VecDeque::new();
    let mut paths = Vec::new();

    for (configuration, coordinate) in roots {
        context.bail_if_cancelled()?;
        let dependency = resolver.resolve_dependency(configuration, &coordinate)?;
        let resolved_coordinate = MavenCoordinate::parse(&dependency.resolved_notation)?;
        if seen.insert(resolved_coordinate.to_string()) {
            paths.push(dependency.cache_path);
            queue.push_back(resolved_coordinate);
        }
    }

    while let Some(parent) = queue.pop_front() {
        context.bail_if_cancelled()?;
        for coordinate in resolver.resolve_pom_runtime_dependencies(&parent)? {
            context.bail_if_cancelled()?;
            if !seen.insert(coordinate.to_string()) {
                continue;
            }
            let artifact = resolver.resolve_artifact(
                ArtifactId::from(format!("{artifact_prefix}-{}", paths.len())),
                &coordinate,
                ArtifactPurpose::from("JUnit test classpath"),
            )?;
            paths.push(artifact.cache_path);
            queue.push_back(coordinate);
        }
    }

    Ok(paths)
}

fn resolve_junit_console_standalone(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
) -> eyre::Result<ArtifactPlan> {
    let dependencies = context.plan.parsed_dependencies()?;
    let platform_version = junit_platform_version(&dependencies)?;
    let coordinate = MavenCoordinate::parse(&format!(
        "org.junit.platform:junit-platform-console-standalone:{platform_version}"
    ))?;
    resolver.resolve_artifact(
        ArtifactId::from("junit-platform-console-standalone"),
        &coordinate,
        ArtifactPurpose::from("JUnit Platform ConsoleLauncher"),
    )
}

fn junit_platform_version(dependencies: &[ParsedDependency]) -> eyre::Result<String> {
    for artifact in [
        "junit-platform-console-standalone",
        "junit-platform-launcher",
        "junit-platform-engine",
        "junit-platform-commons",
    ] {
        if let Some(dependency) = dependencies.iter().find(|dependency| {
            dependency.coordinate.group == "org.junit.platform"
                && dependency.coordinate.artifact == artifact
        }) {
            return Ok(dependency.coordinate.version.clone());
        }
    }
    if let Some(dependency) = dependencies.iter().find(|dependency| {
        dependency.coordinate.group == "org.junit.jupiter"
            && dependency.coordinate.artifact.starts_with("junit-jupiter")
    }) {
        return platform_version_from_jupiter_version(&dependency.coordinate.version);
    }
    eyre::bail!("Could not infer a JUnit Platform version from test dependencies");
}

fn platform_version_from_jupiter_version(version: &str) -> eyre::Result<String> {
    let Some(rest) = version.strip_prefix("5.") else {
        eyre::bail!("Unsupported JUnit Jupiter version for platform inference: {version}");
    };
    Ok(format!("1.{rest}"))
}

fn run_mcp_mappings(plan: &BuildPlan) -> String {
    if let (Some(channel), Some(version)) = (
        plan.properties.get("mapping_channel"),
        plan.properties.get("mapping_version"),
    ) {
        return format!("{channel}_{version}");
    }
    format!("official_{}", plan.minecraft_version)
}

fn run_lockfile_cache_artifact_paths(
    launch_classpath: &RunClasspath,
    modules: &[PathBuf],
) -> Vec<PathBuf> {
    dedup_paths_preserve_order(
        launch_classpath
            .legacy
            .iter()
            .cloned()
            .chain(launch_classpath.userdev_mods.iter().cloned())
            .chain(modules.iter().cloned())
            .collect(),
    )
}

fn game_test_namespace_property(context: &ExecutionContext<'_>) -> eyre::Result<String> {
    let run_config = context
        .plan
        .minecraft_dir
        .join("gradle")
        .join("run-configurations")
        .join(context.plan.minecraft_version.as_str())
        .join("run-configurations.gradle");
    if run_config.is_file() {
        let text = fs::read_to_string(&run_config)
            .wrap_err_with(|| format!("Failed to read {}", run_config.display()))?;
        if text.contains("neoforge.enabledGameTestNamespaces") {
            return Ok("neoforge.enabledGameTestNamespaces".to_string());
        }
    }
    Ok("forge.enabledGameTestNamespaces".to_string())
}

fn apply_game_test_filter_property(
    properties: &mut BTreeMap<String, String>,
    kind: RunKind,
    run_options: &RunOptions,
) {
    if !matches!(
        kind,
        RunKind::ClientPuppet | RunKind::GameTestPreview | RunKind::GameTestServer
    ) {
        return;
    }
    let Some(selection) = run_options
        .game_test_filter
        .as_deref()
        .map(str::trim)
        .filter(|selection| !selection.is_empty())
    else {
        return;
    };
    properties.insert("sfm.gametestSelection".to_string(), selection.to_string());
}

fn apply_client_automation_timing_properties(
    properties: &mut BTreeMap<String, String>,
    kind: RunKind,
    run_options: &RunOptions,
) {
    match kind {
        RunKind::ClientPuppet => {
            properties.insert(
                "sfm.clientRun.keepOpenSeconds".to_string(),
                run_options.client_puppet_keep_open.property_seconds(),
            );
        }
        RunKind::GameTestPreview => {
            properties.insert(
                "sfm.clientRun.keepOpenSeconds".to_string(),
                run_options
                    .game_puppet_keep_open
                    .property_seconds()
                    .to_string(),
            );
            properties.insert(
                "sfm.clientRun.titleExitSeconds".to_string(),
                "1".to_string(),
            );
        }
        _ => {}
    }
}

fn apply_game_puppet_filter_property(
    properties: &mut BTreeMap<String, String>,
    kind: RunKind,
    run_options: &RunOptions,
) {
    if !matches!(kind, RunKind::GameTestPreview) {
        return;
    }
    let Some(selection) = run_options
        .game_puppet_filter
        .as_deref()
        .map(str::trim)
        .filter(|selection| !selection.is_empty())
    else {
        return;
    };
    properties.insert("sfm.gamePuppetSelection".to_string(), selection.to_string());
}

fn apply_game_puppet_game_test_property(
    properties: &mut BTreeMap<String, String>,
    kind: RunKind,
    run_options: &RunOptions,
) {
    if !matches!(kind, RunKind::GameTestPreview) {
        return;
    }
    let Some(game_test) = run_options
        .game_puppet_game_test
        .as_deref()
        .map(str::trim)
        .filter(|game_test| !game_test.is_empty())
    else {
        return;
    };
    properties.insert("sfm.gamePuppet.gameTest".to_string(), game_test.to_string());
}

fn apply_game_puppet_viewport_selection_property(
    properties: &mut BTreeMap<String, String>,
    kind: RunKind,
    run_options: &RunOptions,
) {
    if matches!(kind, RunKind::GameTestPreview) {
        properties.insert(
            "sfm.gamePuppet.viewportSelection".to_string(),
            run_options.game_puppet_viewport_selection.clone(),
        );
    }
}

fn game_puppet_control_cli_paths(worktree_path: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let cli_root = worktree_path.join("platform/cli");
    let crate_dir = if !cli_root.join("sfm/Cargo.toml").is_file() || cli_root.join("Cargo.toml").is_file() {
        cli_root
    } else {
        cli_root.join("sfm")
    };
    let manifest = crate_dir.join("Cargo.toml");
    let target_dir = crate_dir.join("target");
    let executable = target_dir
        .join("debug")
        .join(format!("sfm{}", env::consts::EXE_SUFFIX));
    (manifest, target_dir, executable)
}

fn client_automation_requires_control_cli(kind: RunKind) -> bool {
    // Ambient client GameTests also use the checkout-local structured terminal
    // worker. Provision it for run-all as well as filtered runs; keep ordinary
    // interactive clients and dedicated servers independent of the CLI build.
    matches!(kind, RunKind::ClientPuppet | RunKind::GameTestPreview)
}

#[derive(Debug)]
struct GamePuppetControlCli {
    executable: PathBuf,
    /// Only an explicit override changes the source-navigation puppet's default source selection.
    source_root: Option<PathBuf>,
}

fn prepare_game_puppet_control_cli(
    host: &MinecraftToolchainEnvironment,
    worktree_path: &Path,
    kind: RunKind,
    source_root_override: Option<&Path>,
    dry_run: bool,
    cancellation_token: &CancellationToken,
) -> eyre::Result<Option<GamePuppetControlCli>> {
    if !(client_automation_requires_control_cli(kind)
        || matches!(kind, RunKind::Client) && source_root_override.is_some())
    {
        return Ok(None);
    }
    if let Some(executable) = host.container_control_cli()? {
        let source_root = source_root_override.map(Path::canonicalize).transpose()?;
        return Ok(Some(GamePuppetControlCli {
            executable: executable.to_owned(),
            source_root,
        }));
    }
    let requested_root = source_root_override.unwrap_or(worktree_path);
    eyre::ensure!(
        !requested_root.as_os_str().is_empty(),
        "SFM control CLI source root must not be empty"
    );
    let source_root = requested_root.canonicalize().wrap_err_with(|| {
        format!(
            "Cannot resolve SFM control CLI source root {}",
            requested_root.display()
        )
    })?;
    let (manifest, target_dir, executable) = game_puppet_control_cli_paths(&source_root);
    if !manifest.is_file() {
        eyre::bail!(
            "SFM control CLI source root requires the manifest at {}",
            manifest.display()
        );
    }
    let lockfile = manifest.with_file_name("Cargo.lock");
    if !lockfile.is_file() {
        eyre::bail!(
            "SFM control CLI requires its existing lockfile at {}",
            lockfile.display()
        );
    }
    let mut prepared = GamePuppetControlCli {
        executable,
        source_root: source_root_override.map(|_| source_root.clone()),
    };
    if dry_run {
        return Ok(Some(prepared));
    }

    tracing::info!(
        source_root = %source_root.display(),
        manifest = %manifest.display(),
        executable = %prepared.executable.display(),
        "Building source-selected SFM control CLI"
    );
    let mut command = Command::new("cargo");
    command
        .arg("build")
        .arg("--locked")
        .arg("--offline")
        .arg("--manifest-path")
        .arg(&manifest)
        .arg("--bin")
        .arg("sfm")
        .arg("--target-dir")
        .arg(&target_dir)
        .current_dir(&source_root);
    let output = run_command_capture_output(cancellation_token, &mut command, "sfm-control-cli")?;
    cancellation_token.bail_if_cancelled()?;
    if !output.status.success() {
        eyre::bail!(
            "Failed to build SFM control CLI at {}: {}{}\n\
             This build uses --locked --offline. To restore missing pinned dependencies, run with network access:\n  {}\n\
             Then retry the original command using the same CARGO_HOME.",
            manifest.display(),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
            control_cli_locked_fetch_command(&manifest),
        );
    }
    prepared.executable = prepared.executable.canonicalize().wrap_err_with(|| {
        format!(
            "SFM control CLI build did not produce {}",
            prepared.executable.display()
        )
    })?;
    Ok(Some(prepared))
}

fn control_cli_locked_fetch_command(manifest: &Path) -> String {
    let manifest = manifest.display().to_string();
    #[cfg(windows)]
    let quoted = manifest.replace('\'', "''");
    #[cfg(not(windows))]
    let quoted = manifest.replace('\'', "'\"'\"'");
    format!("cargo fetch --locked --manifest-path '{quoted}'")
}

fn apply_game_puppet_control_cli_property(
    properties: &mut BTreeMap<String, String>,
    kind: RunKind,
    control_cli: Option<&GamePuppetControlCli>,
) {
    let Some(control_cli) = control_cli else {
        return;
    };
    if !(client_automation_requires_control_cli(kind)
        || matches!(kind, RunKind::Client) && control_cli.source_root.is_some())
    {
        return;
    }
    properties.insert(
        "sfm.controlCliExecutable".to_string(),
        control_cli.executable.display().to_string(),
    );
    if let Some(source_root) = &control_cli.source_root {
        properties.insert(
            "sfm.controlCliSourceRoot".to_string(),
            source_root.display().to_string(),
        );
    }
}

fn apply_client_title_screen_property(
    properties: &mut BTreeMap<String, String>,
    kind: RunKind,
    run_options: &RunOptions,
) {
    if !matches!(kind, RunKind::Client) {
        return;
    }
    let Some(title_screen) = run_options.client_title_screen else {
        return;
    };
    properties.insert(
        "sfm.clientRun.titleScreen".to_string(),
        title_screen.property_value().to_string(),
    );
}

fn apply_client_projection_key_property(
    properties: &mut BTreeMap<String, String>,
    kind: RunKind,
    projection_key: Option<&str>,
) {
    if !matches!(
        kind,
        RunKind::Client | RunKind::ClientPuppet | RunKind::GameTestPreview
    ) {
        return;
    }
    if let Some(key) = projection_key.filter(|key| !key.is_empty()) {
        properties.insert("sfm.clientRun.projectionKey".to_string(), key.to_string());
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "The attempt runner carries explicit bisect context for clear trace/log labels."
)]
fn run_game_test_bisect_attempt(
    context: &ExecutionContext<'_>,
    snapshot: &BuildSnapshotReceipt,
    kind: RunKind,
    base_run_options: &RunOptions,
    selection: Option<&str>,
    target: &str,
    label: &str,
    run_count: &mut usize,
    cancellation_token: &CancellationToken,
    build_cache_lock: &mut Option<ArtifactLock>,
) -> eyre::Result<GameTestBisectAttempt> {
    cancellation_token.bail_if_cancelled()?;
    *run_count += 1;
    let run_number = *run_count;
    let attempt_options = RunOptions {
        game_test_filter: selection.map(str::to_string),
        game_test_bisect: base_run_options.game_test_bisect.clone(),
        ..base_run_options.clone()
    };
    tracing::info!(
        "Game-test bisect run #{run_number}: {label}; selected {}.",
        selection.unwrap_or("(all SFM game tests)")
    );

    let mut owned_log = None;
    let launch_result = execute_run_with_context(
        context,
        snapshot,
        kind,
        &attempt_options,
        false,
        RunLaunchState {
            build_cache_lock,
            owned_console_log: &mut owned_log,
            build_holds: None,
        },
    );
    let launch_error = launch_result.as_ref().err().map(ToString::to_string);
    if let Some(error) = launch_error.as_deref() {
        tracing::debug!("Game-test bisect run #{run_number} launch returned error: {error}");
    }
    let console_log = owned_log.ok_or_else(|| {
        eyre::eyre!(
            "Game-test bisect attempt has no owned console log: {}",
            launch_error
                .as_deref()
                .unwrap_or("launch returned without a session log")
        )
    })?;
    let (log_text, saved_log) = read_owned_game_test_bisect_log(&console_log, run_number, label)?;

    let selected_tests = extract_sfm_game_test_names(&log_text);
    let failed_tests = extract_failed_gametest_names(&log_text);
    let target_failed = failed_tests
        .iter()
        .any(|test| game_test_name_matches(test, target))
        || log_text.contains(&format!("Test failed: {target}"));

    tracing::info!(
        "Game-test bisect run #{run_number}: target_failed={}, failed_tests={}, log={}",
        target_failed,
        format_game_test_list(&failed_tests),
        saved_log.display()
    );

    Ok(GameTestBisectAttempt {
        run_number,
        selected_tests,
        failed_tests,
        target_failed,
        saved_log,
    })
}

fn read_owned_game_test_bisect_log(
    console_log: &Path,
    run_number: usize,
    label: &str,
) -> eyre::Result<(String, PathBuf)> {
    let text = fs::read_to_string(console_log).wrap_err_with(|| {
        format!(
            "Cannot read owned game-test console {}",
            console_log.display()
        )
    })?;
    let dir = console_log
        .parent()
        .ok_or_else(|| eyre::eyre!("owned console has no parent"))?
        .join("bisect");
    fs::create_dir_all(&dir)?;
    let path = dir.join(format!(
        "{run_number:03}-{}.log",
        sanitize_filename_component(label)
    ));
    fs::write(&path, &text)?;
    Ok((text, path))
}

fn publish_owned_preview_console(console_log: &Path, minecraft_dir: &Path) -> eyre::Result<()> {
    if console_log.is_file() {
        let artifacts = super::projection_preview_artifact_root(minecraft_dir);
        fs::create_dir_all(&artifacts)?;
        fs::copy(console_log, artifacts.join("console.log"))?;
    }
    Ok(())
}

fn write_game_test_bisect_result(
    dir: &Path,
    target: &str,
    inducing_tests: &[String],
    run_count: usize,
    stopped_by_budget: bool,
) -> eyre::Result<()> {
    fs::create_dir_all(dir)?;
    let path = dir.join("result.txt");
    let selection = exact_game_test_selection(target, inducing_tests);
    let mut result = String::new();
    writeln!(result, "target={}", qualify_sfm_game_test_name(target))?;
    writeln!(result, "runs={run_count}")?;
    writeln!(result, "stopped_by_budget={stopped_by_budget}")?;
    writeln!(result, "companion_count={}", inducing_tests.len())?;
    writeln!(result, "filter={selection}")?;
    writeln!(result)?;
    for test in inducing_tests {
        writeln!(result, "{}", qualify_sfm_game_test_name(test))?;
    }
    fs::write(&path, result).wrap_err_with(|| format!("Failed to write {}", path.display()))?;
    tracing::info!("Game-test bisect result: {}", path.display());
    Ok(())
}

fn game_test_bisect_budget_exhausted(run_count: usize, max_runs: Option<usize>) -> bool {
    max_runs.is_some_and(|max_runs| run_count >= max_runs)
}

fn initial_game_test_bisect_selection(target: &str, filter: Option<&str>) -> Option<String> {
    filter
        .map(str::trim)
        .filter(|filter| !filter.is_empty())
        .map(|filter| format!("{},{}", qualify_sfm_game_test_name(target), filter))
}

fn exact_game_test_selection(target: &str, companion_tests: &[String]) -> String {
    once(qualify_sfm_game_test_name(target))
        .chain(
            companion_tests
                .iter()
                .map(|test| qualify_sfm_game_test_name(test)),
        )
        .collect::<Vec<_>>()
        .join(",")
}

fn qualify_sfm_game_test_name(name: &str) -> String {
    let normalized = normalize_sfm_game_test_name(name);
    format!("sfm:{normalized}")
}

fn normalize_sfm_game_test_name(name: &str) -> String {
    let mut normalized = name.trim();
    if let Some(stripped) = normalized.strip_prefix("- ") {
        normalized = stripped.trim();
    }
    if let Some(stripped) = normalized.strip_prefix("sfm:") {
        normalized = stripped.trim();
    }
    normalized.to_string()
}

fn game_test_name_matches(candidate: &str, target: &str) -> bool {
    let candidate = normalize_sfm_game_test_name(candidate);
    candidate == target
        || candidate.ends_with(&format!(".{target}"))
        || candidate.ends_with(&format!(":{target}"))
}

fn partition_game_test_candidates(candidates: &[String], granularity: usize) -> Vec<Vec<String>> {
    if candidates.is_empty() {
        return Vec::new();
    }
    let partitions = granularity.clamp(1, candidates.len());
    let base_size = candidates.len() / partitions;
    let oversized_count = candidates.len() % partitions;
    let mut start = 0usize;
    let mut output = Vec::with_capacity(partitions);
    for index in 0..partitions {
        let size = base_size + usize::from(index < oversized_count);
        let end = start + size;
        output.push(candidates[start..end].to_vec());
        start = end;
    }
    output
}

fn game_test_candidate_complement(candidates: &[String], subset: &[String]) -> Vec<String> {
    let subset = subset.iter().map(String::as_str).collect::<BTreeSet<_>>();
    candidates
        .iter()
        .filter(|candidate| !subset.contains(candidate.as_str()))
        .cloned()
        .collect()
}

fn extract_sfm_game_test_names(output: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut selected_names = Vec::new();
    for line in output.lines() {
        let content = strip_minecraft_log_prefix(line);
        for marker in ["Discovered SFM game test: ", "Generated SFM game test: "] {
            if let Some(name) = content.split_once(marker).map(|(_, name)| name.trim()) {
                push_unique_string(&mut names, normalize_sfm_game_test_name(name));
            }
        }
        if let Some(name) = content
            .split_once("Selected SFM game test: ")
            .map(|(_, name)| name.trim())
        {
            push_unique_string(&mut selected_names, normalize_sfm_game_test_name(name));
        }
    }
    if selected_names.is_empty() {
        names
    } else {
        selected_names
    }
}

fn extract_failed_gametest_names(output: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut in_failed_section = false;

    for line in output.lines() {
        let content = strip_minecraft_log_prefix(line);
        if content.contains("required tests failed :(") {
            in_failed_section = true;
            continue;
        }

        if in_failed_section {
            if content.contains("====") {
                break;
            }
            let stripped = content.trim();
            if let Some(name) = stripped.strip_prefix("- ") {
                push_unique_string(&mut names, normalize_sfm_game_test_name(name));
            }
        }
    }

    names
}

fn strip_minecraft_log_prefix(line: &str) -> &str {
    line.rfind("]: ")
        .map_or(line, |index| &line[index + "]: ".len()..])
}

fn dedup_strings_preserve_order(input: Vec<String>) -> Vec<String> {
    let mut output = Vec::new();
    for item in input {
        push_unique_string(&mut output, item);
    }
    output
}

fn push_unique_string(items: &mut Vec<String>, item: String) {
    if !item.is_empty() && !items.iter().any(|existing| existing == &item) {
        items.push(item);
    }
}

fn format_game_test_list(tests: &[String]) -> String {
    if tests.is_empty() {
        "(none)".to_string()
    } else {
        tests
            .iter()
            .map(|test| qualify_sfm_game_test_name(test))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn sanitize_filename_component(input: &str) -> String {
    let sanitized = input
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
                character
            } else {
                '_'
            }
        })
        .collect::<String>();
    if sanitized.is_empty() {
        "attempt".to_string()
    } else {
        sanitized
    }
}

fn prepare_gametest_loader_config(
    session_dir: &Path,
    working_dir: &Path,
    minecraft_version: &str,
) -> eyre::Result<()> {
    if minecraft_version == "1.20.1" {
        // FTB Teams and other mods register Architectury listeners during parallel construction.
        // The 1.20.1 EventFactory mutates the same ArrayList from different loader workers.
        let config = working_dir.join("config");
        super::build_snapshot_receipt::ensure_owned_directory(session_dir, &config)?;
        fs::File::create_new(config.join("fml.toml"))?.write_all(b"maxThreads = 1\n")?;
    }
    Ok(())
}

fn clean_gametest_server_world(session_dir: &Path, working_dir: &Path) -> eyre::Result<()> {
    if working_dir != session_dir.join("runGameTest")
        || session_dir
            .file_name()
            .and_then(|name| name.to_str())
            .is_none_or(|name| !name.starts_with("session-"))
        || session_dir
            .parent()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            != Some("launches")
    {
        eyre::bail!(
            "Refusing to clean unexpected game-test working directory: {}",
            working_dir.display()
        );
    }
    super::build_snapshot_receipt::ensure_owned_directory(session_dir, working_dir)?;
    let world_dir = working_dir.join("gametestserver");
    if world_dir.exists() {
        let metadata = fs::symlink_metadata(&world_dir)?;
        eyre::ensure!(
            metadata.is_dir() && !source_projection::checked_path::is_reparse(&metadata),
            "Refusing to clean linked or non-directory game-test world: {}",
            world_dir.display()
        );
        fs::remove_dir_all(&world_dir)
            .wrap_err_with(|| format!("Failed to remove {}", world_dir.display()))?;
    }
    fs::write(
        working_dir.join("server.properties"),
        b"level-name=gametestserver\nlevel-type=minecraft\\:flat\n",
    )?;
    Ok(())
}

fn clean_client_automation_world(
    minecraft_dir: &Path,
    working_dir: &Path,
    kind: RunKind,
) -> eyre::Result<()> {
    let expected_working_dir = match kind {
        RunKind::ClientPuppet => "runClientPuppet",
        RunKind::GameTestPreview => "runGameTestPreview",
        _ => { eyre::bail!("Refusing to clean world for non-client-automation run kind"); },
    };
    if working_dir.file_name().and_then(|name| name.to_str()) != Some(expected_working_dir)
        || !working_dir.starts_with(minecraft_dir)
    {
        eyre::bail!(
            "Refusing to clean unexpected client automation working directory: {}",
            working_dir.display()
        );
    }

    let saves_dir = working_dir.join("saves");
    match kind {
        RunKind::ClientPuppet => {
            let world_dir = saves_dir.join("sfm_client_puppet");
            if world_dir.exists() {
                fs::remove_dir_all(&world_dir)
                    .wrap_err_with(|| format!("Failed to remove {}", world_dir.display()))?;
            }
        }
        RunKind::GameTestPreview if saves_dir.is_dir() => {
            for entry in fs::read_dir(&saves_dir)
                .wrap_err_with(|| format!("Failed to read {}", saves_dir.display()))?
            {
                let entry = entry?;
                let file_name = entry.file_name();
                let name = file_name.to_string_lossy();
                if name.starts_with("sfm_game_puppet_") && entry.file_type()?.is_dir() {
                    let world_dir = entry.path();
                    fs::remove_dir_all(&world_dir)
                        .wrap_err_with(|| format!("Failed to remove {}", world_dir.display()))?;
                }
            }
        }
        RunKind::GameTestPreview => {}
        _ => unreachable!("run kind validated above"),
    }
    let screenshots_dir = working_dir.join("screenshots");
    if matches!(kind, RunKind::GameTestPreview) && screenshots_dir.exists() {
        fs::remove_dir_all(&screenshots_dir)
            .wrap_err_with(|| format!("Failed to remove {}", screenshots_dir.display()))?;
    }
    let puppet_artifacts_dir = working_dir.join("puppet-artifacts");
    if matches!(kind, RunKind::GameTestPreview) && puppet_artifacts_dir.exists() {
        fs::remove_dir_all(&puppet_artifacts_dir)
            .wrap_err_with(|| format!("Failed to remove {}", puppet_artifacts_dir.display()))?;
    }
    Ok(())
}

fn preview_runtime_owns_capture_options(
    kind: RunKind,
    minecraft_version: &str,
    is_development: bool,
    selected_runtime_restoration: bool,
) -> bool {
    // Only selected source classes that restore runtime options may own them.
    // A projection directory name alone cannot grant this behavior.
    matches!(kind, RunKind::GameTestPreview)
        && matches!(minecraft_version, "1.19.2" | "1.21.1")
        && is_development
        && selected_runtime_restoration
}

fn prepare_client_automation_options(
    minecraft_dir: &Path,
    working_dir: &Path,
    kind: RunKind,
    run_options: &RunOptions,
    runtime_owns_capture_options: bool,
) -> eyre::Result<Option<PathBuf>> {
    if !matches!(
        kind,
        RunKind::ClientSmoke | RunKind::ClientPuppet | RunKind::GameTestPreview
    ) {
        return Ok(None);
    }
    if !working_dir.starts_with(minecraft_dir) {
        eyre::bail!(
            "Refusing to prepare client automation options outside minecraft dir: {}",
            working_dir.display()
        );
    }

    let options_path = working_dir.join("options.txt");
    let existing = match fs::read_to_string(&options_path) {
        Ok(content) => content,
        Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
        Err(err) => {
            return Err(err).wrap_err_with(|| format!("Failed to read {}", options_path.display()));
        }
    };
    let mut updated = set_minecraft_option(&existing, "onboardAccessibility", "false");
    updated = set_minecraft_option(&updated, "narrator", "0");
    if !(matches!(kind, RunKind::GameTestPreview) && runtime_owns_capture_options) {
        // Older automation runtimes still need their dedicated options prepared.
        // The scoped preview lease instead captures these values before changing
        // them in memory, so its completion/handoff restores the actual baseline.
        updated = set_minecraft_option(&updated, "pauseOnLostFocus", "false");
        updated = set_minecraft_option(&updated, "enableVsync", "false");
        updated = set_minecraft_option(&updated, "maxFps", "260");
    }
    updated = set_minecraft_option(&updated, "tutorialStep", "none");
    if matches!(kind, RunKind::GameTestPreview) {
        let master_volume = if run_options.game_puppet_mute {
            "0.0"
        } else {
            "1.0"
        };
        updated = set_minecraft_option(&updated, "soundCategory_master", master_volume);
    }
    fs::write(&options_path, updated)
        .wrap_err_with(|| format!("Failed to write {}", options_path.display()))?;
    Ok(Some(options_path))
}

fn set_minecraft_option(content: &str, key: &str, value: &str) -> String {
    let prefix = format!("{key}:");
    let mut found = false;
    let mut lines = content
        .lines()
        .map(|line| {
            if line.starts_with(&prefix) {
                found = true;
                format!("{prefix}{value}")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>();
    if !found {
        lines.push(format!("{prefix}{value}"));
    }
    let mut output = lines.join("\n");
    output.push('\n');
    output
}

#[tracing::instrument(
    level = "info",
    skip_all,
    fields(
        branch = %context.plan.target_label(),
        mc = %context.plan.minecraft_version,
        java = %context.plan.java.executable.display(),
        argfile = %argfile.display(),
        working_dir = %working_dir.display(),
        env_vars = env.len(),
        timeout_seconds = policy.timeout.map_or(0, |timeout| timeout.as_secs()),
    )
)]
#[expect(
    clippy::too_many_lines,
    reason = "Keep owned launch, cancellation and final shared-input admission in one lifecycle."
)]
fn run_launch_command(
    context: &ExecutionContext<'_>,
    session: &RuntimeSession,
    argfile: &Path,
    working_dir: &Path,
    env: &BTreeMap<String, String>,
    log_path: &Path,
    policy: RunLaunchPolicy<'_>,
) -> eyre::Result<LaunchOutput> {
    let RunLaunchPolicy {
        timeout,
        diagnostic_launch_gate,
    } = policy;
    let plan = context.plan;
    let cancellation_token = &context.cancellation_token;
    plan.recheck_named_inputs()?;
    plan.recheck_named_sdk()?;
    cancellation_token.bail_if_cancelled()?;
    if let Some(parent) = log_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let output_mode = launch_output_mode();
    let launch_log = prepare_launch_log_file(output_mode, argfile, working_dir, log_path)?;
    let gate = diagnostic_launch_gate
        .map(|root| {
            super::diagnostic_launch_gate::DiagnosticLaunchGate::ready(
                root,
                &session.receipt,
                &plan.java.executable,
                argfile,
            )
        })
        .transpose()?;
    if let Some(gate) = &gate {
        gate.wait_for_release(cancellation_token)?;
    }
    if let Err(error) = cancellation_token.bail_if_cancelled() {
        if let Some(gate) = &gate {
            let _ = gate.record_abort(&error.to_string());
        }
        return Err(error);
    }
    context.recheck_compiler_image()?;
    let spawn_attempt_utc = chrono::Utc::now();
    // Preserve the source argfile; keep any short Windows copy until JVM exit.
    let (mut child, _launch_argfile_copy) = match spawn_owned_session_child(
        session,
        &plan.java.executable,
        argfile,
        working_dir,
        env,
    ) {
        Ok(spawned) => spawned,
        Err(error) => {
            if let Some(gate) = &gate {
                let _ = gate.record_abort(&format!("JVM spawn failed: {error:#}"));
            }
            return Err(error);
        }
    };
    if let Some(gate) = &gate
        && let Err(error) = gate.record_spawn(spawn_attempt_utc, child.id())
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error.wrap_err("Cannot record diagnostic JVM spawn"));
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| eyre::eyre!("Failed to capture launch stdout"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| eyre::eyre!("Failed to capture launch stderr"))?;
    let stdout_branch = plan.target_label();
    let stderr_branch = plan.target_label();
    let stdout_launch_log = launch_log.clone();
    let stderr_launch_log = launch_log.clone();
    let stdout_thread = thread::spawn(move || {
        read_launch_stream(
            stdout,
            &stdout_branch,
            "minecraft",
            "minecraft",
            "stdout",
            output_mode,
            stdout_launch_log,
        )
    });
    let stderr_thread = thread::spawn(move || {
        read_launch_stream(
            stderr,
            &stderr_branch,
            "minecraft",
            "minecraft",
            "stderr",
            output_mode,
            stderr_launch_log,
        )
    });
    let started = Instant::now();
    let mut timed_out = false;
    let mut cancelled = false;
    let status = loop {
        if let Some(status) = child.try_wait().wrap_err("Failed to poll launched JVM")? {
            break status;
        }
        if cancellation_token.is_cancelled() {
            cancelled = true;
            tracing::warn!("Cancellation requested; killing launched Minecraft JVM");
            kill_child_for_cancellation(&mut child, "launched Minecraft JVM")?;
            break child
                .wait()
                .wrap_err("Failed to wait for cancelled launched JVM")?;
        }
        if let Some(timeout) = timeout
            && started.elapsed() >= timeout
        {
            timed_out = true;
            child
                .kill()
                .wrap_err("Failed to kill timed-out launched JVM")?;
            break child
                .wait()
                .wrap_err("Failed to wait for timed-out launched JVM")?;
        }
        thread::sleep(Duration::from_millis(250));
    };
    if let Err(error) = session.slot.record_child_exited() {
        tracing::warn!(
            owner_id = %session.slot.owner_id,
            error = %error,
            "Cannot clear exited child from runtime slot owner metadata"
        );
    }
    let stdout_text = join_launch_stream(stdout_thread, "stdout")?;
    let stderr_text = join_launch_stream(stderr_thread, "stderr")?;
    let combined = format!("{stdout_text}{stderr_text}");
    finish_launch_log(
        output_mode,
        launch_log,
        log_path,
        argfile,
        working_dir,
        status,
        timed_out,
        cancelled,
        &combined,
    )?;
    Ok(LaunchOutput {
        status,
        combined,
        timed_out,
        cancelled,
    })
}

fn spawn_owned_session_child(
    session: &RuntimeSession,
    java: &Path,
    argfile: &Path,
    working_dir: &Path,
    env: &BTreeMap<String, String>,
) -> eyre::Result<(Child, Option<tempfile::NamedTempFile>)> {
    session.slot.record_spawn_pending()?;
    let (mut child, launch_argfile_copy) =
        match super::launch_argument_file::spawn(java, argfile, working_dir, env) {
            Ok(owned) => owned,
            Err(error) => {
                if let Err(clear_error) = session.slot.clear_spawn_pending() {
                    return Err(error
                        .wrap_err(format!("Cannot clear failed-spawn intent: {clear_error:#}")));
                }
                return Err(error);
            }
        };
    if let Err(error) = session.slot.record_child(child.id()) {
        let _ = child.kill();
        if child.wait().is_ok()
            && let Err(clear_error) = session.slot.clear_spawn_pending()
        {
            return Err(error.wrap_err(format!(
                "Child exited but spawn intent could not be cleared: {clear_error:#}"
            )));
        }
        return Err(error.wrap_err("Cannot bind launched JVM to its persistent runtime slot"));
    }
    Ok((child, launch_argfile_copy))
}

fn launch_output_mode() -> LaunchOutputMode {
    if io::stdout().is_terminal() {
        LaunchOutputMode::Terminal
    } else {
        LaunchOutputMode::LogFile
    }
}

fn prepare_launch_log_file(
    output_mode: LaunchOutputMode,
    argfile: &Path,
    working_dir: &Path,
    log_path: &Path,
) -> eyre::Result<Option<Arc<Mutex<File>>>> {
    if output_mode == LaunchOutputMode::Terminal {
        return Ok(None);
    }

    let mut log = File::create(log_path)
        .wrap_err_with(|| format!("Failed to create {}", log_path.display()))?;
    writeln!(log, "argfile={}", argfile.display())?;
    writeln!(log, "working_dir={}", working_dir.display())?;
    writeln!(log)?;
    tracing::info!(
        "Minecraft JVM output will be written to {}",
        log_path.display()
    );
    Ok(Some(Arc::new(Mutex::new(log))))
}

#[expect(
    clippy::too_many_arguments,
    reason = "The launch footer records the child process outcome and its launch context."
)]
fn finish_launch_log(
    output_mode: LaunchOutputMode,
    launch_log: Option<Arc<Mutex<File>>>,
    log_path: &Path,
    argfile: &Path,
    working_dir: &Path,
    status: ExitStatus,
    timed_out: bool,
    cancelled: bool,
    combined: &str,
) -> eyre::Result<()> {
    match output_mode {
        LaunchOutputMode::Terminal => {
            let mut log = String::new();
            writeln!(log, "status={status}")?;
            writeln!(log, "timed_out={timed_out}")?;
            writeln!(log, "cancelled={cancelled}")?;
            writeln!(log, "argfile={}", argfile.display())?;
            writeln!(log, "working_dir={}", working_dir.display())?;
            writeln!(log)?;
            log.push_str(combined);
            fs::write(log_path, log)
                .wrap_err_with(|| format!("Failed to write {}", log_path.display()))?;
        }
        LaunchOutputMode::LogFile => {
            let launch_log =
                launch_log.ok_or_else(|| eyre::eyre!("Missing launch log file handle"))?;
            let mut log = launch_log
                .lock()
                .map_err(|_poisoned| eyre::eyre!("Launch log file lock was poisoned"))?;
            writeln!(log)?;
            writeln!(log, "status={status}")?;
            writeln!(log, "timed_out={timed_out}")?;
            writeln!(log, "cancelled={cancelled}")?;
            log.flush()?;
            tracing::info!("Minecraft JVM output written to {}", log_path.display());
        }
    }
    Ok(())
}

#[tracing::instrument(
    level = "info",
    skip_all,
    fields(branch = %branch)
)]
fn read_launch_stream<R>(
    stream: R,
    branch: &str,
    source: &'static str,
    process: &str,
    stream_name: &'static str,
    output_mode: LaunchOutputMode,
    launch_log: Option<Arc<Mutex<File>>>,
) -> io::Result<String>
where
    R: Read,
{
    let mut captured = String::new();
    match launch_log {
        Some(launch_log) => {
            for line in BufReader::new(stream).lines() {
                let line = line?;
                if output_mode == LaunchOutputMode::Terminal {
                    trace_subprocess_line(source, process, stream_name, &line);
                }
                write_launch_log_line(&launch_log, &line)?;
                captured.push_str(&line);
                captured.push('\n');
            }
        }
        None => {
            for line in BufReader::new(stream).lines() {
                let line = line?;
                if output_mode == LaunchOutputMode::Terminal {
                    trace_subprocess_line(source, process, stream_name, &line);
                }
                captured.push_str(&line);
                captured.push('\n');
            }
        }
    }
    Ok(captured)
}

fn write_launch_log_line(launch_log: &Arc<Mutex<File>>, line: &str) -> io::Result<()> {
    let mut log = launch_log
        .lock()
        .map_err(|_poisoned| io::Error::other("launch log file lock was poisoned"))?;
    writeln!(log, "{line}")?;
    Ok(())
}

fn join_launch_stream(
    handle: thread::JoinHandle<io::Result<String>>,
    name: &str,
) -> eyre::Result<String> {
    handle
        .join()
        .map_err(|_panic| eyre::eyre!("Launch {name} reader thread panicked"))?
        .wrap_err_with(|| format!("Failed to read launch {name}"))
}

#[derive(Clone, Debug)]
struct ProcessSpawnReport {
    child_pid: Option<u32>,
    io_error_kind: Option<String>,
    raw_os_error: Option<i32>,
}

fn observe_process_spawn_result<T>(
    result: io::Result<T>,
    child_pid: impl FnOnce(&T) -> u32,
    observer: impl FnOnce(&ProcessSpawnReport),
) -> io::Result<T> {
    let report = match &result {
        Ok(child) => ProcessSpawnReport {
            child_pid: Some(child_pid(child)),
            io_error_kind: None,
            raw_os_error: None,
        },
        Err(error) => ProcessSpawnReport {
            child_pid: None,
            io_error_kind: Some(format!("{:?}", error.kind())),
            raw_os_error: error.raw_os_error(),
        },
    };
    observer(&report);
    result
}

fn run_command_capture_output(
    cancellation_token: &CancellationToken,
    command: &mut Command,
    process_name: &str,
) -> eyre::Result<CancellableOutput> {
    run_command_capture_output_observing_spawn(cancellation_token, command, process_name, |_| {})
}

fn run_command_capture_output_observing_spawn(
    cancellation_token: &CancellationToken,
    command: &mut Command,
    process_name: &str,
    observer: impl FnOnce(&ProcessSpawnReport),
) -> eyre::Result<CancellableOutput> {
    cancellation_token.bail_if_cancelled()?;
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = observe_process_spawn_result(command.spawn(), Child::id, observer)
        .wrap_err_with(|| format!("Failed to spawn {process_name}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| eyre::eyre!("Failed to capture {process_name} stdout"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| eyre::eyre!("Failed to capture {process_name} stderr"))?;
    let stdout_thread = thread::spawn(move || read_stream_bytes(stdout));
    let stderr_thread = thread::spawn(move || read_stream_bytes(stderr));
    let mut cancelled = false;
    let status = loop {
        if let Some(status) = child
            .try_wait()
            .wrap_err_with(|| format!("Failed to poll {process_name}"))?
        {
            break status;
        }
        if cancellation_token.is_cancelled() {
            cancelled = true;
            tracing::warn!(
                process = process_name,
                "Cancellation requested; killing JVM child"
            );
            kill_child_for_cancellation(&mut child, process_name)?;
            break child
                .wait()
                .wrap_err_with(|| format!("Failed to wait for cancelled {process_name}"))?;
        }
        thread::sleep(Duration::from_millis(250));
    };
    Ok(CancellableOutput {
        status,
        stdout: join_output_stream(stdout_thread, process_name, "stdout")?,
        stderr: join_output_stream(stderr_thread, process_name, "stderr")?,
        cancelled,
    })
}

fn kill_child_for_cancellation(child: &mut Child, process_name: &str) -> eyre::Result<()> {
    match child.kill() {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::InvalidInput => Ok(()),
        Err(error) => {
            Err(error).wrap_err_with(|| format!("Failed to kill cancelled {process_name}"))
        }
    }
}

fn read_stream_bytes<R>(mut stream: R) -> io::Result<Vec<u8>>
where
    R: Read,
{
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn join_output_stream(
    handle: thread::JoinHandle<io::Result<Vec<u8>>>,
    process_name: &str,
    stream_name: &str,
) -> eyre::Result<Vec<u8>> {
    handle
        .join()
        .map_err(|_panic| eyre::eyre!("{process_name} {stream_name} reader thread panicked"))?
        .wrap_err_with(|| format!("Failed to read {process_name} {stream_name}"))
}

fn trace_subprocess_bytes(
    plan: &BuildPlan,
    source: &'static str,
    process: &str,
    stream: &'static str,
    bytes: &[u8],
) {
    let _span =
        tracing::info_span!("forward_subprocess_bytes", branch = %plan.target_label()).entered();
    let content = String::from_utf8_lossy(bytes);
    for line in content.lines() {
        trace_subprocess_line(source, process, stream, line);
    }
}

fn write_java_tool_console_log(
    log_path: &Path,
    tool_id: &str,
    main_class: &str,
    duration_ms: u128,
    classpath_arg: &str,
    args: &[String],
    output: &CancellableOutput,
) -> eyre::Result<()> {
    let mut log = Vec::new();
    writeln!(
        log,
        "tool={tool_id}\nmain={main_class}\nstatus={}\ncancelled={}\nduration_ms={}\nclasspath={}\nargs={:?}\n",
        output.status, output.cancelled, duration_ms, classpath_arg, args
    )?;
    log.extend_from_slice(b"\n--- stdout ---\n");
    log.extend_from_slice(&output.stdout);
    log.extend_from_slice(b"\n--- stderr ---\n");
    log.extend_from_slice(&output.stderr);
    fs::write(log_path, log).wrap_err_with(|| format!("Failed to write {}", log_path.display()))
}

fn trace_subprocess_line(source: &'static str, process: &str, stream: &'static str, line: &str) {
    if source == "java-tool" {
        // Tool stdout/stderr is preserved byte-for-byte in its console.log.
        // Decompilers emit enormous TRACE streams; routine INFO progress must
        // not duplicate every line into both the host console and JSON log.
        tracing::debug!(source, process = %process, stream, "{line}");
        return;
    }
    tracing::info!(
        source,
        process = %process,
        stream,
        "{line}"
    );
}

fn extract_required_gametest_pass_count(output: &str) -> Option<usize> {
    extract_number_between(output, "All ", " required tests passed :)")
}

fn extract_running_gametest_count(output: &str) -> Option<usize> {
    extract_number_between(output, "Running all ", " tests")
}

fn extract_client_puppet_pass_count(output: &str) -> Option<usize> {
    extract_number_between(
        output,
        "SFM_CLIENT_PUPPET_TESTS_PASSED required=",
        " total=",
    )
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ClientPuppetFailure {
    required_failed: usize,
    optional_failed: usize,
    required_count: usize,
    total_count: usize,
}

fn extract_client_puppet_failure(output: &str) -> Option<ClientPuppetFailure> {
    let prefix = "SFM_CLIENT_PUPPET_TESTS_FAILED required_failed=";
    for (start, _) in output.match_indices(prefix) {
        let after_prefix = &output[start + prefix.len()..];
        let Some((required_failed, after_required_failed)) =
            take_usize_before(after_prefix, " optional_failed=")
        else {
            continue;
        };
        let Some((optional_failed, after_optional_failed)) =
            take_usize_before(after_required_failed, " required=")
        else {
            continue;
        };
        let Some((required_count, after_required_count)) =
            take_usize_before(after_optional_failed, " total=")
        else {
            continue;
        };
        let total_count = take_leading_usize(after_required_count)?;
        return Some(ClientPuppetFailure {
            required_failed,
            optional_failed,
            required_count,
            total_count,
        });
    }
    None
}

fn extract_number_between(output: &str, prefix: &str, suffix: &str) -> Option<usize> {
    for (start, _) in output.match_indices(prefix) {
        let after_prefix = &output[start + prefix.len()..];
        let Some(end) = after_prefix.find(suffix) else {
            continue;
        };
        let number = after_prefix[..end].trim();
        if !number.is_empty() && number.chars().all(|character| character.is_ascii_digit()) {
            return number.parse().ok();
        }
    }
    None
}

fn take_usize_before<'a>(text: &'a str, delimiter: &str) -> Option<(usize, &'a str)> {
    let end = text.find(delimiter)?;
    let number = text[..end].trim();
    if number.is_empty() || !number.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    Some((number.parse().ok()?, &text[end + delimiter.len()..]))
}

fn take_leading_usize(text: &str) -> Option<usize> {
    let end = text
        .char_indices()
        .find_map(|(index, character)| (!character.is_ascii_digit()).then_some(index))
        .unwrap_or(text.len());
    if end == 0 {
        return None;
    }
    text[..end].parse().ok()
}

fn read_forge_run_config(
    context: &ExecutionContext<'_>,
    kind: RunKind,
) -> eyre::Result<ForgeRunConfig> {
    let config: ForgeUserdevConfig = read_zip_json_entry(
        &context
            .artifact(ArtifactId::from("forge-userdev"))?
            .cache_path,
        "config.json",
    )?;
    kind.userdev_names()
        .iter()
        .find_map(|name| config.runs.get(*name))
        .cloned()
        .ok_or_else(|| {
            eyre::eyre!(
                "Forge userdev config does not define any run config for {} (tried: {})",
                kind.command_name(),
                kind.userdev_names().join(", ")
            )
        })
}

fn run_config_requires_assets(config: &ForgeRunConfig) -> bool {
    config
        .args
        .iter()
        .chain(config.jvm_args.iter())
        .chain(config.env.values())
        .chain(config.props.values())
        .any(|value| value.contains("{asset_index}") || value.contains("{assets_root}"))
}

fn replace_placeholders(input: &str, replacements: &[(&str, &str)]) -> String {
    replacements
        .iter()
        .fold(input.to_string(), |output, (needle, replacement)| {
            output.replace(needle, replacement)
        })
}

fn resolve_forge_userdev_modules(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
) -> eyre::Result<Vec<PathBuf>> {
    let _span = tracing::debug_span!("resolve_forge_userdev_modules").entered();
    let config: ForgeUserdevConfig = {
        let _span = tracing::debug_span!("resolve_forge_userdev_modules_read_config").entered();
        read_zip_json_entry(
            &context
                .artifact(ArtifactId::from("forge-userdev"))?
                .cache_path,
            "config.json",
        )?
    };
    let mut artifacts = Vec::new();
    for (index, coordinate) in config.modules.into_iter().enumerate() {
        context.bail_if_cancelled()?;
        artifacts.push((
            ArtifactId::from(format!("forge-userdev-module-{index}")),
            MavenCoordinate::parse(&coordinate)?,
            ArtifactPurpose::from("Forge userdev module path"),
        ));
    }
    let _span = tracing::debug_span!(
        "resolve_forge_userdev_modules_resolve_artifacts",
        modules = artifacts.len()
    )
    .entered();
    Ok(resolver
        .resolve_artifacts(artifacts)?
        .into_iter()
        .map(|artifact| artifact.cache_path)
        .collect())
}

#[tracing::instrument(
    level = "info",
    skip_all,
    fields(
        mc = %context.plan.minecraft_version,
        kind = kind.command_name(),
    )
)]
fn resolve_run_classpath(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
    kind: RunKind,
    run_options: &RunOptions,
) -> eyre::Result<RunClasspath> {
    if context.plan.loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
        let _span = tracing::debug_span!("resolve_run_classpath_neogradle").entered();
        return resolve_neogradle_run_classpath(context, resolver, kind, run_options);
    }

    let mut legacy = Vec::new();
    {
        let _span = tracing::debug_span!("resolve_run_classpath_ensure_forge_dev_jar").entered();
        legacy.push(ensure_run_forge_dev_jar(context)?);
    };
    {
        let _span = tracing::debug_span!("resolve_run_classpath_ensure_client_extra_jar").entered();
        legacy.push(ensure_client_extra_jar(context)?);
    };
    {
        let _span = tracing::debug_span!("resolve_run_classpath_ensure_mcp_csv_mappings").entered();
        legacy.push(ensure_runtime_mcp_csv_mappings(context)?);
    };
    {
        let _span = tracing::debug_span!("resolve_run_classpath_minecraft_libraries").entered();
        legacy.extend(resolve_current_minecraft_libraries(
            context,
            &resolver.client,
        )?);
    };
    {
        let _span = tracing::debug_span!("resolve_run_classpath_forge_userdev_libraries").entered();
        legacy.extend(resolve_forge_userdev_libraries(context, resolver)?);
    };
    if should_include_plain_run_dependencies(kind, run_options) {
        let _span = tracing::debug_span!("resolve_run_classpath_plain_dependencies").entered();
        legacy.extend(resolve_run_plain_dependencies(context, resolver, kind)?);
    } else {
        tracing::info!(
            kind = kind.command_name(),
            "run kind does not include plain project runtime libraries"
        );
    }

    let (userdev_mods, held_dependency_remaps) =
        if should_include_project_run_dependencies(kind, run_options) {
            let _span = tracing::debug_span!("resolve_run_classpath_deobf_dependencies").entered();
            resolve_run_deobf_dependencies(context, resolver, kind)?
        } else {
            tracing::info!(
                kind = kind.command_name(),
                "solo client launch: skipping deobfuscated dependency mod jars"
            );
            (Vec::new(), Vec::new())
        };
    let legacy = {
        let _span =
            tracing::debug_span!("resolve_run_classpath_dedup_legacy", entries = legacy.len())
                .entered();
        dedup_paths_preserve_order(legacy)
    };
    let userdev_mods = {
        let _span = tracing::debug_span!(
            "resolve_run_classpath_dedup_userdev_mods",
            entries = userdev_mods.len()
        )
        .entered();
        dedup_paths_preserve_order(userdev_mods)
    };
    tracing::info!(
        legacy_entries = legacy.len(),
        userdev_mods = userdev_mods.len(),
        "run_classpath resolved"
    );
    Ok(RunClasspath {
        legacy,
        userdev_mods,
        held_dependency_remaps,
    })
}

fn resolve_neogradle_run_classpath(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
    kind: RunKind,
    run_options: &RunOptions,
) -> eyre::Result<RunClasspath> {
    let mut legacy = Vec::new();
    {
        let _span =
            tracing::debug_span!("resolve_neogradle_run_classpath_minecraft_libraries").entered();
        legacy.extend(resolve_current_minecraft_libraries(
            context,
            &resolver.client,
        )?);
    };
    {
        let _span =
            tracing::debug_span!("resolve_neogradle_run_classpath_userdev_libraries").entered();
        legacy.extend(resolve_forge_userdev_libraries(context, resolver)?);
    };
    {
        let _span =
            tracing::debug_span!("resolve_neogradle_run_classpath_client_extra_jar").entered();
        legacy.push(ensure_client_extra_jar(context)?);
    };
    {
        let _span =
            tracing::debug_span!("resolve_neogradle_run_classpath_dev_jars", kind = %kind.command_name())
                .entered();
        legacy.extend(ensure_run_neoforge_dev_jars(context, kind)?);
    };

    let (libraries, project_mods) = resolve_neogradle_run_dependencies(context, kind, run_options)?;
    legacy.extend(libraries);

    let mut userdev_mods = Vec::new();
    if matches!(kind, RunKind::GameTestServer) {
        let _span =
            tracing::debug_span!("resolve_neogradle_run_classpath_test_libraries").entered();
        userdev_mods.extend(resolve_forge_userdev_test_libraries(context, resolver)?);
    }
    userdev_mods.extend(project_mods);

    let legacy = {
        let _span = tracing::debug_span!(
            "resolve_neogradle_run_classpath_dedup_legacy",
            entries = legacy.len()
        )
        .entered();
        dedup_paths_preserve_order(legacy)
    };
    let userdev_mods = {
        let _span = tracing::debug_span!(
            "resolve_neogradle_run_classpath_dedup_userdev_mods",
            entries = userdev_mods.len()
        )
        .entered();
        dedup_paths_preserve_order(userdev_mods)
    };
    tracing::info!(
        legacy_entries = legacy.len(),
        userdev_mods = userdev_mods.len(),
        "neogradle_run_classpath resolved"
    );
    Ok(RunClasspath {
        legacy,
        userdev_mods,
        held_dependency_remaps: Vec::new(),
    })
}

fn validate_game_puppet_completion(
    output: &str,
    launch_log: &Path,
    keep_open: jar_build::GamePuppetKeepOpen,
) -> eyre::Result<()> {
    if output.contains("SFM_GAME_PUPPET_FAILED") {
        eyre::bail!(
            "runGameTestPreview reported a game puppet failure. See {}",
            launch_log.display()
        );
    }
    let completions = puppet_marker_fields(output, "SFM_GAME_PUPPET_COMPLETE");
    let successful_completion = completions.len() == 1
        && completions[0].get("failed") == Some(&"0")
        && completions[0]
            .get("total")
            .is_some_and(|total| total.parse::<NonZeroU32>().is_ok());
    if !successful_completion {
        eyre::bail!(
            "runGameTestPreview exited successfully but did not report successful puppet completion. See {}",
            launch_log.display()
        );
    }
    let retained = valid_retained_puppet_viewport(output, keep_open);
    if !output.contains("SFM_GAME_PUPPET_VIEWPORT_RESTORED") && !retained {
        eyre::bail!(
            "runGameTestPreview completed without proving viewport restoration or the requested final-scene hold. See {}",
            launch_log.display()
        );
    }
    tracing::info!(
        retained_viewport = retained,
        "Validated game puppet preview completion."
    );
    Ok(())
}

fn puppet_marker_fields<'a>(output: &'a str, marker: &str) -> Vec<BTreeMap<&'a str, &'a str>> {
    output
        .lines()
        .filter_map(|line| {
            let (_, fields) = line.split_once(marker)?;
            // A prefix such as COMPLETE_PENDING is not the terminal marker.
            if !fields.starts_with(char::is_whitespace) {
                return None;
            }
            Some(
                fields
                    .split_whitespace()
                    .filter_map(|field| field.split_once('='))
                    .collect(),
            )
        })
        .collect()
}

fn valid_retained_puppet_viewport(output: &str, keep_open: jar_build::GamePuppetKeepOpen) -> bool {
    if matches!(keep_open, jar_build::GamePuppetKeepOpen::None) {
        return false;
    }
    let retained = puppet_marker_fields(output, "SFM_GAME_PUPPET_VIEWPORT_RETAINED");
    if retained.len() != 1 {
        return false;
    }
    let fields = &retained[0];
    if fields
        .get("keep_open_seconds")
        .and_then(|value| value.parse::<i32>().ok())
        != Some(keep_open.property_seconds())
    {
        return false;
    }
    let Some(viewport) = parse_game_puppet_preview_viewport(fields) else {
        return false;
    };
    viewport.actual_window_width > 0
        && viewport.actual_window_height > 0
        && viewport.framebuffer_width > 0
        && viewport.framebuffer_height > 0
        && viewport.effective_gui_scale > 0
        && viewport.logical_width > 0
        && viewport.logical_height > 0
}

#[derive(Debug)]
struct GamePuppetPreviewArtifact {
    puppet_name: String,
    variant: String,
    capture_name: String,
    figure_number: u32,
    relative_path: PathBuf,
    width: u32,
    height: u32,
    caption_pixel_height: u32,
    viewport_crop: GamePuppetPreviewViewportCrop,
    hash: ContentHash,
    metadata: GamePuppetPreviewCaptureMetadata,
}

#[derive(Debug)]
struct GamePuppetPreviewTerminalArtifact {
    puppet_name: String,
    variant: String,
    artifact_name: String,
    kind: String,
    relative_path: PathBuf,
    bytes: u64,
    hash: ContentHash,
}

#[derive(Debug)]
struct GamePuppetPreviewDataArtifact {
    puppet_name: String,
    variant: String,
    artifact_name: String,
    format: String,
    content_type: String,
    relative_path: PathBuf,
    bytes: u64,
    hash: ContentHash,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct GamePuppetPreviewTerminalArtifactMetadata {
    puppet_name: String,
    variant: String,
    artifact_name: String,
    file_name: String,
    kind: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct GamePuppetPreviewDataArtifactMetadata {
    puppet_name: String,
    variant: String,
    artifact_name: String,
    format: String,
    file_name: String,
    reported_bytes: u64,
}

#[derive(Clone, Debug, Default)]
struct GamePuppetPreviewCaptureMetadata {
    puppet: Option<String>,
    variant: Option<String>,
    capture: Option<String>,
    figure_number: Option<u32>,
    camera: Option<GamePuppetPreviewCamera>,
    screen: Option<String>,
    hud_hidden: Option<bool>,
    viewport: Option<GamePuppetPreviewVariantObservation>,
}

#[derive(Clone, Debug, Facet)]
pub(crate) struct GamePuppetPreviewCamera {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) z: f64,
    pub(crate) yaw: f64,
    pub(crate) pitch: f64,
}

#[derive(Debug, Facet)]
pub struct GamePuppetPreviewManifest {
    pub(crate) branch: String,
    #[facet(default)]
    pub projection: Option<String>,
    #[facet(rename = "minecraftVersion")]
    pub minecraft_version: String,
    #[facet(rename = "puppetSelection")]
    pub puppet_selection: String,
    #[facet(rename = "gameTest")]
    pub game_test: Option<String>,
    #[facet(rename = "sourceIdentity")]
    #[facet(default)]
    pub(crate) source_identity: Option<GamePuppetPreviewSourceIdentity>,
    /// Initial launch request, not the observed dimensions of every matrix capture.
    pub(crate) viewport: GamePuppetPreviewViewport,
    #[facet(rename = "viewportRole")]
    #[facet(default)]
    pub(crate) viewport_role: String,
    #[facet(rename = "viewportSelection")]
    #[facet(default)]
    pub(crate) viewport_selection: String,
    #[facet(rename = "captureProfile")]
    pub capture_profile: GamePuppetPreviewCaptureProfile,
    pub captures: Vec<GamePuppetPreviewManifestCapture>,
    #[facet(rename = "terminalArtifacts")]
    #[facet(default)]
    pub(crate) terminal_artifacts: Vec<GamePuppetPreviewManifestTerminalArtifact>,
    #[facet(default)]
    pub(crate) artifacts: Vec<GamePuppetPreviewManifestArtifact>,
}

#[derive(Debug, Facet)]
pub(crate) struct GamePuppetPreviewSourceIdentity {
    #[facet(rename = "gitRevision")]
    pub(crate) git_revision: String,
    #[facet(rename = "workingTreeDirty")]
    pub(crate) working_tree_dirty: bool,
    #[facet(rename = "sourceFingerprint")]
    pub(crate) source_fingerprint: ContentHash,
}

#[derive(Debug, Facet)]
pub(crate) struct GamePuppetPreviewViewport {
    pub(crate) width: u16,
    pub(crate) height: u16,
}

#[derive(Debug, Facet)]
pub struct GamePuppetPreviewCaptureProfile {
    #[facet(rename = "nativeMainRenderTarget")]
    pub(crate) native_main_render_target: bool,
    #[facet(default)]
    pub composition: String,
    #[facet(rename = "hideHud")]
    pub(crate) hide_hud: bool,
    #[facet(rename = "clearTransientOverlays")]
    pub(crate) clear_transient_overlays: bool,
}

#[derive(Debug, Facet)]
pub struct GamePuppetPreviewManifestCapture {
    pub puppet: String,
    pub figure: u32,
    pub capture: String,
    #[facet(default)]
    pub variant: String,
    #[facet(default)]
    pub viewport: Option<GamePuppetPreviewVariantObservation>,
    pub path: String,
    pub width: u32,
    pub height: u32,
    #[facet(rename = "captionPixelHeight")]
    #[facet(default)]
    pub caption_pixel_height: u32,
    #[facet(rename = "viewportCrop")]
    #[facet(default)]
    pub viewport_crop: Option<GamePuppetPreviewViewportCrop>,
    pub hash: ContentHash,
    pub(crate) camera: Option<GamePuppetPreviewCamera>,
    pub(crate) screen: Option<String>,
    #[facet(rename = "hudHidden")]
    pub(crate) hud_hidden: Option<bool>,
}

#[derive(Clone, Debug, Facet, PartialEq, Eq)]
pub struct GamePuppetPreviewViewportCrop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Facet)]
pub(crate) struct GamePuppetPreviewManifestTerminalArtifact {
    pub(crate) puppet: String,
    pub(crate) artifact: String,
    pub(crate) variant: String,
    pub(crate) kind: String,
    pub(crate) path: String,
    pub(crate) bytes: u64,
    pub(crate) hash: ContentHash,
}

#[derive(Debug, Facet)]
pub(crate) struct GamePuppetPreviewManifestArtifact {
    pub(crate) puppet: String,
    pub(crate) artifact: String,
    pub(crate) variant: String,
    pub(crate) format: String,
    #[facet(rename = "contentType")]
    pub(crate) content_type: String,
    pub(crate) path: String,
    pub(crate) bytes: u64,
    pub(crate) hash: ContentHash,
}

#[derive(Clone, Debug, Facet)]
pub struct GamePuppetPreviewVariantObservation {
    #[facet(rename = "actualWindowWidth")]
    pub(crate) actual_window_width: u16,
    #[facet(rename = "actualWindowHeight")]
    pub(crate) actual_window_height: u16,
    #[facet(rename = "framebufferWidth")]
    pub framebuffer_width: u16,
    #[facet(rename = "framebufferHeight")]
    pub framebuffer_height: u16,
    #[facet(rename = "requestedGuiScale")]
    pub(crate) requested_gui_scale: String,
    #[facet(rename = "effectiveGuiScale")]
    pub(crate) effective_gui_scale: u16,
    #[facet(rename = "logicalWidth")]
    pub(crate) logical_width: u16,
    #[facet(rename = "logicalHeight")]
    pub(crate) logical_height: u16,
}

#[expect(
    clippy::too_many_lines,
    reason = "Preview publishing keeps validation, copying, and manifest assembly visible together."
)]
fn publish_game_puppet_preview_artifacts(
    plan: &BuildPlan,
    working_dir: &Path,
    run_options: &RunOptions,
    launch_output: &str,
) -> eyre::Result<PathBuf> {
    plan.recheck_named_inputs()?;
    let staging_dir = working_dir.join("screenshots");
    if !staging_dir.is_dir() {
        eyre::bail!(
            "runGameTestPreview completed without a screenshot staging directory: {}",
            staging_dir.display()
        );
    }
    let artifact_root = if plan.identity.is_catalog_owned() {
        super::projection_preview_artifact_root(&plan.minecraft_dir)
    } else {
        game_puppet_preview_artifact_root(plan.repository_root())
    };
    fs::create_dir_all(&artifact_root)
        .wrap_err_with(|| format!("Failed to create {}", artifact_root.display()))?;
    let (_preview_run_id, preview_run_root) = create_game_puppet_preview_run_root(
        &artifact_root,
        run_options.game_puppet_filter.as_deref(),
    )?;
    let preview_run_relative_root = preview_run_root
        .strip_prefix(&artifact_root)
        .map(PathBuf::from)
        .wrap_err("Game-puppet preview run directory escaped the artifact root")?;

    let mut staging_paths = fs::read_dir(&staging_dir)
        .wrap_err_with(|| format!("Failed to read {}", staging_dir.display()))?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter_map(|entry| {
            entry
                .file_type()
                .ok()
                .filter(fs::FileType::is_file)
                .map(|_| entry.path())
        })
        .collect::<Vec<_>>();
    staging_paths.sort();
    let capture_metadata = parse_game_puppet_capture_metadata(launch_output);

    let mut artifacts = Vec::new();
    let mut used_figure_numbers = BTreeSet::new();
    for staging_path in staging_paths {
        let file_name = staging_path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| {
                eyre::eyre!(
                    "Screenshot filename was not valid UTF-8: {}",
                    staging_path.display()
                )
            })?;
        let metadata = capture_metadata.get(file_name).cloned().ok_or_else(|| {
            eyre::eyre!("Preview screenshot had no authoritative capture marker: {file_name}")
        })?;
        let puppet_name = metadata
            .puppet
            .as_deref()
            .ok_or_else(|| eyre::eyre!("Capture marker omitted puppet for {file_name}"))?;
        let capture_name = metadata
            .capture
            .as_deref()
            .ok_or_else(|| eyre::eyre!("Capture marker omitted capture for {file_name}"))?;
        let variant = metadata.variant.as_deref().ok_or_else(|| {
            eyre::eyre!("Capture marker omitted viewport variant for {file_name}")
        })?;
        if !is_safe_preview_name(puppet_name)
            || !is_safe_preview_name(capture_name)
            || !is_safe_variant_id(variant)
        {
            eyre::bail!("Preview screenshot marker was not safely namespaced: {file_name}");
        }

        let bytes = fs::read(&staging_path)
            .wrap_err_with(|| format!("Failed to read {}", staging_path.display()))?;
        let (width, height) = png_dimensions(&bytes).ok_or_else(|| {
            eyre::eyre!(
                "Preview screenshot was not a valid PNG: {}",
                staging_path.display()
            )
        })?;
        let viewport = metadata.viewport.as_ref().ok_or_else(|| {
            eyre::eyre!("Preview screenshot marker omitted viewport geometry: {file_name}")
        })?;
        let (caption_pixel_height, viewport_crop) =
            captioned_viewport_geometry(width, height, viewport)?;
        let hash = ContentHash::from_bytes(&bytes, ContentHashAlgorithm::Blake3);

        let figure_number = metadata.figure_number.ok_or_else(|| {
            eyre::eyre!("Preview screenshot did not report a positive figure number: {file_name}")
        })?;
        if !used_figure_numbers.insert((
            puppet_name.to_string(),
            capture_name.to_string(),
            variant.to_string(),
            figure_number,
        )) {
            eyre::bail!(
                "Preview screenshots reported duplicate figure number {figure_number}: {file_name}"
            );
        }
        let relative_path = preview_run_relative_root
            .join(puppet_name)
            .join(variant.replace('@', "_"))
            .join(game_puppet_preview_artifact_file_name(
                figure_number,
                capture_name,
            ));
        let destination = artifact_root.join(&relative_path);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)
                .wrap_err_with(|| format!("Failed to create {}", parent.display()))?;
        }
        fs::copy(&staging_path, &destination).wrap_err_with(|| {
            format!(
                "Failed to copy preview screenshot {} to {}",
                staging_path.display(),
                destination.display()
            )
        })?;
        tracing::info!(preview_artifact = %destination.display(), "Game puppet preview artifact");
        artifacts.push(GamePuppetPreviewArtifact {
            puppet_name: puppet_name.to_string(),
            variant: variant.to_string(),
            capture_name: capture_name.to_string(),
            figure_number,
            relative_path,
            width,
            height,
            caption_pixel_height,
            viewport_crop,
            hash,
            metadata,
        });
    }
    if artifacts.is_empty() {
        eyre::bail!("runGameTestPreview completed without any reported screenshots");
    }
    artifacts.sort_by_key(|artifact| artifact.figure_number);

    let terminal_artifact_metadata = parse_game_puppet_terminal_artifact_metadata(launch_output)?;
    let terminal_staging_dir = working_dir.join("terminal-content");
    let mut terminal_artifacts = Vec::new();
    let mut terminal_destinations = BTreeSet::new();
    for metadata in terminal_artifact_metadata {
        if !is_safe_preview_name(&metadata.puppet_name)
            || !is_safe_preview_name(&metadata.artifact_name)
            || !is_safe_variant_id(&metadata.variant)
            || !is_safe_terminal_artifact_file_name(&metadata.file_name)
        {
            eyre::bail!(
                "Terminal artifact marker was not safely namespaced: {}",
                metadata.file_name
            );
        }
        let staging_path = terminal_staging_dir.join(&metadata.file_name);
        let bytes = fs::read(&staging_path).wrap_err_with(|| {
            format!(
                "Terminal artifact marker reported a missing or unreadable file: {}",
                staging_path.display()
            )
        })?;
        let hash = ContentHash::from_bytes(&bytes, ContentHashAlgorithm::Blake3);
        let relative_path = preview_run_relative_root
            .join(&metadata.puppet_name)
            .join(metadata.variant.replace('@', "_"))
            .join(game_puppet_preview_terminal_artifact_file_name(
                &metadata.artifact_name,
                &metadata.kind,
            )?);
        if !terminal_destinations.insert(relative_path.clone()) {
            eyre::bail!(
                "Terminal artifact markers produced duplicate destination {}",
                relative_path.display()
            );
        }
        let destination = artifact_root.join(&relative_path);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)
                .wrap_err_with(|| format!("Failed to create {}", parent.display()))?;
        }
        fs::write(&destination, &bytes).wrap_err_with(|| {
            format!(
                "Failed to publish terminal artifact {} to {}",
                staging_path.display(),
                destination.display()
            )
        })?;
        tracing::info!(
            preview_terminal_artifact = %destination.display(),
            kind = %metadata.kind,
            "Game puppet terminal artifact"
        );
        terminal_artifacts.push(GamePuppetPreviewTerminalArtifact {
            puppet_name: metadata.puppet_name,
            variant: metadata.variant,
            artifact_name: metadata.artifact_name,
            kind: metadata.kind,
            relative_path,
            bytes: u64::try_from(bytes.len()).wrap_err("Terminal artifact exceeded u64")?,
            hash,
        });
    }
    terminal_artifacts.sort_by(|left, right| {
        (
            &left.puppet_name,
            &left.variant,
            &left.artifact_name,
            &left.kind,
        )
            .cmp(&(
                &right.puppet_name,
                &right.variant,
                &right.artifact_name,
                &right.kind,
            ))
    });

    let data_artifacts = publish_game_puppet_data_artifacts(
        launch_output,
        working_dir,
        &artifact_root,
        &preview_run_relative_root,
    )?;

    let manifest_path = artifact_root.join("preview-manifest.json");
    let manifest = render_game_puppet_preview_manifest(
        plan,
        run_options,
        &artifacts,
        &terminal_artifacts,
        &data_artifacts,
    )?;
    let run_manifest_path = preview_run_root.join("preview-manifest.json");
    fs::write(&run_manifest_path, manifest.as_bytes())
        .wrap_err_with(|| format!("Failed to write {}", run_manifest_path.display()))?;
    fs::write(&manifest_path, manifest)
        .wrap_err_with(|| format!("Failed to write {}", manifest_path.display()))?;
    let index_path = preview_run_root.join("index.html");
    fs::write(
        &index_path,
        render_game_puppet_preview_contact_sheet(&artifacts, true),
    )
    .wrap_err_with(|| format!("Failed to write {}", index_path.display()))?;
    fs::write(
        artifact_root.join("index.html"),
        render_game_puppet_preview_contact_sheet(&artifacts, false),
    )
    .wrap_err("Failed to write latest viewport contact sheet")?;
    tracing::info!(preview_contact_sheet = %index_path.display(), "Game puppet viewport contact sheet");
    tracing::info!(preview_manifest = %run_manifest_path.display(), "Durable game puppet preview manifest");
    Ok(manifest_path)
}

fn create_game_puppet_preview_run_root(
    artifact_root: &Path,
    puppet_selection: Option<&str>,
) -> eyre::Result<(String, PathBuf)> {
    let run_parent = artifact_root.join("runs");
    fs::create_dir_all(&run_parent)
        .wrap_err_with(|| format!("Failed to create {}", run_parent.display()))?;

    let run_base = format!(
        "{}-{}",
        safe_game_puppet_preview_run_name(puppet_selection.unwrap_or("puppet")),
        Local::now().format("%Y%m%d-%H%M%S")
    );
    allocate_game_puppet_preview_run_root(&run_parent, &run_base)
}

fn allocate_game_puppet_preview_run_root(
    run_parent: &Path,
    run_base: &str,
) -> eyre::Result<(String, PathBuf)> {
    // A 16-character hint, 15-character full-year timestamp and fixed-width
    // counter keep every run ID inside the legacy Windows file-URL budget.
    eyre::ensure!(
        run_base.len() + 4 <= 36,
        "game-puppet preview run ID is too long"
    );
    for index in 0..1000_u32 {
        let run_id = format!("{run_base}-{index:03}");
        let candidate = run_parent.join(&run_id);
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok((run_id, candidate)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(error)
                    .wrap_err_with(|| format!("Failed to create {}", candidate.display()));
            }
        }
    }
    eyre::bail!(
        "Could not allocate a unique game-puppet preview run directory under {}",
        run_parent.display()
    );
}

fn safe_game_puppet_preview_run_name(value: &str) -> String {
    // Keep generated image paths below the legacy Windows file-URL boundary.
    // The report still carries complete puppet/capture identities in its
    // manifest and headings, so a compact run-directory hint is sufficient.
    const MAX_RUN_NAME_CHARS: usize = 16;
    let mut output = value
        .bytes()
        .map(|byte| {
            let byte = byte.to_ascii_lowercase();
            if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-') {
                char::from(byte)
            } else {
                '-'
            }
        })
        .collect::<String>();
    output.truncate(MAX_RUN_NAME_CHARS);
    let output = output.trim_matches('-');
    if output.is_empty() {
        "puppet".to_string()
    } else {
        output.to_string()
    }
}

fn parse_game_puppet_capture_metadata(
    launch_output: &str,
) -> BTreeMap<String, GamePuppetPreviewCaptureMetadata> {
    let mut captures = BTreeMap::new();
    for line in launch_output
        .lines()
        .filter(|line| line.contains("SFM_GAME_PUPPET_CAPTURE_QUEUED"))
    {
        let fields = line
            .split_whitespace()
            .filter_map(|field| field.split_once('='))
            .collect::<BTreeMap<_, _>>();
        let Some(file) = fields.get("file").filter(|file| {
            Path::new(file)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        }) else {
            continue;
        };
        let metadata = GamePuppetPreviewCaptureMetadata {
            puppet: fields.get("puppet").map(|value| (*value).to_string()),
            variant: fields.get("variant").map(|value| (*value).to_string()),
            capture: fields.get("capture").map(|value| (*value).to_string()),
            figure_number: fields
                .get("figure")
                .and_then(|value| value.parse::<u32>().ok())
                .filter(|value| *value > 0),
            camera: parse_game_puppet_preview_camera(&fields),
            screen: fields
                .get("screen")
                .filter(|screen| !screen.is_empty())
                .map(|screen| (*screen).to_string()),
            hud_hidden: fields.get("hud_hidden").and_then(|value| match *value {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            }),
            viewport: parse_game_puppet_preview_viewport(&fields),
        };
        captures.insert((*file).to_string(), metadata);
    }
    captures
}

fn parse_game_puppet_terminal_artifact_metadata(
    launch_output: &str,
) -> eyre::Result<Vec<GamePuppetPreviewTerminalArtifactMetadata>> {
    const CONTENT_MARKER: &str = "SFM_GAME_PUPPET_TERMINAL_CONTENT_WRITTEN";
    const PUSH_EVIDENCE_MARKER: &str = "SFM_GAME_PUPPET_TERMINAL_PUSH_EVIDENCE_WRITTEN";
    const PROPERTIES_EVIDENCE_MARKER: &str = "SFM_GAME_PUPPET_TERMINAL_PROPERTIES_EVIDENCE_WRITTEN";
    let mut artifacts = Vec::new();
    let mut reported_files = BTreeSet::new();
    for line in launch_output.lines() {
        let kind = if line.contains(PROPERTIES_EVIDENCE_MARKER) {
            "terminal-properties"
        } else if line.contains(PUSH_EVIDENCE_MARKER) {
            "push-evidence"
        } else if line.contains(CONTENT_MARKER) {
            "terminal-content"
        } else {
            continue;
        };
        let fields = line
            .split_whitespace()
            .filter_map(|field| field.split_once('='))
            .collect::<BTreeMap<_, _>>();
        let field = |name: &str| {
            fields
                .get(name)
                .copied()
                .filter(|value| !value.is_empty())
                .ok_or_else(|| eyre::eyre!("Terminal artifact marker omitted {name}: {line}"))
        };
        let file_name = field("file")?.to_string();
        if !reported_files.insert(file_name.clone()) {
            eyre::bail!("Terminal artifact file was reported more than once: {file_name}");
        }
        artifacts.push(GamePuppetPreviewTerminalArtifactMetadata {
            puppet_name: field("puppet")?.to_string(),
            variant: field("variant")?.to_string(),
            artifact_name: field("artifact")?.to_string(),
            file_name,
            kind: kind.to_string(),
        });
    }
    Ok(artifacts)
}

const MAX_GAME_PUPPET_ARTIFACT_BYTES: usize = 1_048_576;

fn parse_game_puppet_data_artifact_metadata(
    launch_output: &str,
) -> eyre::Result<Vec<GamePuppetPreviewDataArtifactMetadata>> {
    const ARTIFACT_MARKER: &str = "SFM_GAME_PUPPET_ARTIFACT_WRITTEN";
    let mut artifacts = Vec::new();
    let mut reported_files = BTreeSet::new();
    for line in launch_output
        .lines()
        .filter(|line| line.contains(ARTIFACT_MARKER))
    {
        let fields = line
            .split_whitespace()
            .filter_map(|field| field.split_once('='))
            .collect::<BTreeMap<_, _>>();
        let field = |name: &str| {
            fields
                .get(name)
                .copied()
                .filter(|value| !value.is_empty())
                .ok_or_else(|| eyre::eyre!("Game puppet artifact marker omitted {name}: {line}"))
        };
        let file_name = field("file")?.to_string();
        if !reported_files.insert(file_name.clone()) {
            eyre::bail!("Game puppet artifact file was reported more than once: {file_name}");
        }
        let reported_bytes = field("bytes")?.parse::<u64>().wrap_err_with(|| {
            format!("Game puppet artifact marker reported invalid bytes: {line}")
        })?;
        artifacts.push(GamePuppetPreviewDataArtifactMetadata {
            puppet_name: field("puppet")?.to_string(),
            variant: field("variant")?.to_string(),
            artifact_name: field("artifact")?.to_string(),
            format: field("format")?.to_string(),
            file_name,
            reported_bytes,
        });
    }
    Ok(artifacts)
}

fn publish_game_puppet_data_artifacts(
    launch_output: &str,
    working_dir: &Path,
    artifact_root: &Path,
    preview_run_relative_root: &Path,
) -> eyre::Result<Vec<GamePuppetPreviewDataArtifact>> {
    let metadata = parse_game_puppet_data_artifact_metadata(launch_output)?;
    let staging_dir = working_dir.join("puppet-artifacts");
    let mut artifacts = Vec::with_capacity(metadata.len());
    let mut destinations = BTreeSet::new();
    for metadata in metadata {
        let (extension, content_type) = game_puppet_data_artifact_format(&metadata.format)?;
        let expected_file_name = format!(
            "{}__{}__{}.{}",
            metadata.puppet_name,
            metadata.artifact_name,
            metadata.variant.replace('@', "_"),
            extension
        );
        if !is_safe_preview_name(&metadata.puppet_name)
            || !is_safe_preview_name(&metadata.artifact_name)
            || metadata.artifact_name.len() > 64
            || !is_safe_variant_id(&metadata.variant)
            || !is_safe_game_puppet_data_artifact_file_name(&metadata.file_name, &metadata.format)
            || metadata.file_name != expected_file_name
        {
            eyre::bail!(
                "Game puppet artifact marker was not safely namespaced: {}",
                metadata.file_name
            );
        }
        let staging_path = staging_dir.join(&metadata.file_name);
        let bytes = fs::read(&staging_path).wrap_err_with(|| {
            format!(
                "Game puppet artifact marker reported a missing or unreadable file: {}",
                staging_path.display()
            )
        })?;
        validate_game_puppet_data_artifact_payload(&metadata, &bytes)?;
        let hash = ContentHash::from_bytes(&bytes, ContentHashAlgorithm::Blake3);
        let relative_path = preview_run_relative_root
            .join(&metadata.puppet_name)
            .join(metadata.variant.replace('@', "_"))
            .join(format!("artifact_{}.{}", metadata.artifact_name, extension));
        if !destinations.insert(relative_path.clone()) {
            eyre::bail!(
                "Game puppet artifact markers produced duplicate destination {}",
                relative_path.display()
            );
        }
        let destination = artifact_root.join(&relative_path);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)
                .wrap_err_with(|| format!("Failed to create {}", parent.display()))?;
        }
        fs::write(&destination, &bytes).wrap_err_with(|| {
            format!(
                "Failed to publish game puppet artifact {} to {}",
                staging_path.display(),
                destination.display()
            )
        })?;
        tracing::info!(
            preview_data_artifact = %destination.display(),
            format = %metadata.format,
            "Game puppet data artifact"
        );
        artifacts.push(GamePuppetPreviewDataArtifact {
            puppet_name: metadata.puppet_name,
            variant: metadata.variant,
            artifact_name: metadata.artifact_name,
            format: metadata.format,
            content_type: content_type.to_string(),
            relative_path,
            bytes: u64::try_from(bytes.len()).wrap_err("Game puppet artifact exceeded u64")?,
            hash,
        });
    }
    artifacts.sort_by(|left, right| {
        (
            &left.puppet_name,
            &left.variant,
            &left.artifact_name,
            &left.format,
        )
            .cmp(&(
                &right.puppet_name,
                &right.variant,
                &right.artifact_name,
                &right.format,
            ))
    });
    Ok(artifacts)
}

fn validate_game_puppet_data_artifact_payload(
    metadata: &GamePuppetPreviewDataArtifactMetadata,
    bytes: &[u8],
) -> eyre::Result<()> {
    if bytes.len() > MAX_GAME_PUPPET_ARTIFACT_BYTES {
        eyre::bail!(
            "Game puppet artifact {} exceeds the {} byte limit: {}",
            metadata.file_name,
            MAX_GAME_PUPPET_ARTIFACT_BYTES,
            bytes.len()
        );
    }
    let actual_bytes = u64::try_from(bytes.len()).wrap_err("Game puppet artifact exceeded u64")?;
    if metadata.reported_bytes != actual_bytes {
        eyre::bail!(
            "Game puppet artifact {} byte count disagrees with its marker: file has {}, marker reports {}",
            metadata.file_name,
            actual_bytes,
            metadata.reported_bytes
        );
    }
    let text = from_utf8(bytes).wrap_err_with(|| {
        format!(
            "Game puppet artifact was not valid UTF-8: {}",
            metadata.file_name
        )
    })?;
    if metadata.format == "json" {
        let _: facet_json::RawJson<'_> =
            facet_json::from_str_borrowed(text).wrap_err_with(|| {
                format!(
                    "Game puppet JSON artifact was not valid JSON: {}",
                    metadata.file_name
                )
            })?;
    }
    Ok(())
}

fn game_puppet_data_artifact_format(format: &str) -> eyre::Result<(&'static str, &'static str)> {
    match format {
        "utf8" => Ok(("txt", "text/plain; charset=utf-8")),
        "json" => Ok(("json", "application/json")),
        _ => { eyre::bail!("Unsupported game puppet artifact format {format}"); },
    }
}

fn is_safe_game_puppet_data_artifact_file_name(value: &str, format: &str) -> bool {
    let Ok((extension, _)) = game_puppet_data_artifact_format(format) else {
        return false;
    };
    Path::new(value).file_name().and_then(|name| name.to_str()) == Some(value)
        && Path::new(value)
            .extension()
            .is_some_and(|actual| actual.eq_ignore_ascii_case(extension))
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-' | b'.')
        })
}

fn parse_game_puppet_preview_viewport(
    fields: &BTreeMap<&str, &str>,
) -> Option<GamePuppetPreviewVariantObservation> {
    let number = |name| fields.get(name)?.parse::<u16>().ok();
    Some(GamePuppetPreviewVariantObservation {
        actual_window_width: number("actual_width")?,
        actual_window_height: number("actual_height")?,
        framebuffer_width: number("framebuffer_width")?,
        framebuffer_height: number("framebuffer_height")?,
        requested_gui_scale: fields.get("requested_gui_scale")?.to_string(),
        effective_gui_scale: number("effective_gui_scale")?,
        logical_width: number("logical_width")?,
        logical_height: number("logical_height")?,
    })
}

fn is_safe_variant_id(value: &str) -> bool {
    value.split_once('@').is_some_and(|(size, scale)| {
        size.split_once('x').is_some_and(|(width, height)| {
            width.parse::<u16>().is_ok() && height.parse::<u16>().is_ok()
        }) && (scale == "auto" || scale.parse::<NonZeroU16>().is_ok())
    })
}

fn game_puppet_preview_artifact_file_name(figure_number: u32, capture_name: &str) -> String {
    format!("figure_{figure_number:02}_{capture_name}.png")
}

fn is_safe_terminal_artifact_file_name(value: &str) -> bool {
    Path::new(value).file_name().and_then(|name| name.to_str()) == Some(value)
        && Path::new(value)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("txt"))
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-' | b'.')
        })
}

fn game_puppet_preview_terminal_artifact_file_name(
    artifact_name: &str,
    kind: &str,
) -> eyre::Result<String> {
    match kind {
        "terminal-content" => Ok(format!("terminal_{artifact_name}.txt")),
        "push-evidence" => Ok(format!("terminal_{artifact_name}__push-evidence.txt")),
        "terminal-properties" => Ok(format!("terminal_{artifact_name}__properties.txt")),
        _ => { eyre::bail!("Unsupported terminal artifact kind {kind}"); },
    }
}

fn parse_game_puppet_preview_camera(
    fields: &BTreeMap<&str, &str>,
) -> Option<GamePuppetPreviewCamera> {
    let parse = |name| {
        fields
            .get(name)?
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
    };
    Some(GamePuppetPreviewCamera {
        x: parse("camera_x")?,
        y: parse("camera_y")?,
        z: parse("camera_z")?,
        yaw: parse("camera_yaw")?,
        pitch: parse("camera_pitch")?,
    })
}

fn is_safe_preview_name(value: &str) -> bool {
    !value.is_empty()
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
        })
}

#[must_use]
pub fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
    if bytes.len() < 24 || bytes[..8] != PNG_SIGNATURE || bytes[12..16] != *b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    (width > 0 && height > 0).then_some((width, height))
}

const MAX_PUPPET_CAPTION_PIXEL_HEIGHT: u32 = 1_024;

fn captioned_viewport_geometry(
    artifact_width: u32,
    artifact_height: u32,
    viewport: &GamePuppetPreviewVariantObservation,
) -> eyre::Result<(u32, GamePuppetPreviewViewportCrop)> {
    let framebuffer_width = u32::from(viewport.framebuffer_width);
    let framebuffer_height = u32::from(viewport.framebuffer_height);
    if artifact_width != framebuffer_width || artifact_height <= framebuffer_height {
        eyre::bail!(
            "Captioned preview artifact is {artifact_width}x{artifact_height}, but its native framebuffer is {framebuffer_width}x{framebuffer_height}"
        );
    }
    let caption_pixel_height = artifact_height - framebuffer_height;
    if caption_pixel_height > MAX_PUPPET_CAPTION_PIXEL_HEIGHT {
        eyre::bail!(
            "Captioned preview added {caption_pixel_height} pixels, exceeding the bounded {}-pixel caption area",
            MAX_PUPPET_CAPTION_PIXEL_HEIGHT
        );
    }
    Ok((
        caption_pixel_height,
        GamePuppetPreviewViewportCrop {
            x: 0,
            y: caption_pixel_height,
            width: framebuffer_width,
            height: framebuffer_height,
        },
    ))
}

fn render_game_puppet_preview_manifest(
    plan: &BuildPlan,
    run_options: &RunOptions,
    artifacts: &[GamePuppetPreviewArtifact],
    terminal_artifacts: &[GamePuppetPreviewTerminalArtifact],
    data_artifacts: &[GamePuppetPreviewDataArtifact],
) -> eyre::Result<String> {
    plan.recheck_named_inputs()?;
    let manifest = GamePuppetPreviewManifest {
        branch: plan
            .identity
            .legacy_branch()
            .map_or_else(String::new, |branch| branch.as_str().to_owned()),
        projection: plan
            .identity
            .is_catalog_owned()
            .then(|| plan.target_label()),
        minecraft_version: plan.minecraft_version.as_ref().to_string(),
        puppet_selection: run_options.game_puppet_filter.clone().unwrap_or_default(),
        game_test: run_options.game_puppet_game_test.clone(),
        source_identity: Some(game_puppet_preview_source_identity(plan)?),
        viewport: GamePuppetPreviewViewport {
            width: run_options.preview_width,
            height: run_options.preview_height,
        },
        viewport_role: "initial-launch-window".to_string(),
        viewport_selection: run_options.game_puppet_viewport_selection.clone(),
        capture_profile: GamePuppetPreviewCaptureProfile {
            native_main_render_target: false,
            composition: "captioned-native-main-render-target".to_string(),
            hide_hud: true,
            clear_transient_overlays: false,
        },
        captures: artifacts
            .iter()
            .map(|artifact| GamePuppetPreviewManifestCapture {
                puppet: artifact.puppet_name.clone(),
                figure: artifact.figure_number,
                capture: artifact.capture_name.clone(),
                variant: artifact.variant.clone(),
                viewport: artifact.metadata.viewport.clone(),
                path: artifact.relative_path.to_string_lossy().replace('\\', "/"),
                width: artifact.width,
                height: artifact.height,
                caption_pixel_height: artifact.caption_pixel_height,
                viewport_crop: Some(artifact.viewport_crop.clone()),
                hash: artifact.hash,
                camera: artifact.metadata.camera.clone(),
                screen: artifact.metadata.screen.clone(),
                hud_hidden: artifact.metadata.hud_hidden,
            })
            .collect(),
        terminal_artifacts: terminal_artifacts
            .iter()
            .map(|artifact| GamePuppetPreviewManifestTerminalArtifact {
                puppet: artifact.puppet_name.clone(),
                artifact: artifact.artifact_name.clone(),
                variant: artifact.variant.clone(),
                kind: artifact.kind.clone(),
                path: artifact.relative_path.to_string_lossy().replace('\\', "/"),
                bytes: artifact.bytes,
                hash: artifact.hash,
            })
            .collect(),
        artifacts: data_artifacts
            .iter()
            .map(|artifact| GamePuppetPreviewManifestArtifact {
                puppet: artifact.puppet_name.clone(),
                artifact: artifact.artifact_name.clone(),
                variant: artifact.variant.clone(),
                format: artifact.format.clone(),
                content_type: artifact.content_type.clone(),
                path: artifact.relative_path.to_string_lossy().replace('\\', "/"),
                bytes: artifact.bytes,
                hash: artifact.hash,
            })
            .collect(),
    };
    Ok(facet_json::to_string_pretty(&manifest)?)
}

// The named project keeps a canonical Windows root while Java paths use
// Win32 spelling. Normalize both spellings without weakening containment.
fn game_puppet_preview_relative_source_path<'a>(
    root: &Path,
    file: &'a Path,
) -> eyre::Result<&'a Path> {
    dunce::simplified(file)
        .strip_prefix(dunce::simplified(root))
        .wrap_err_with(|| format!("Preview source escaped worktree: {}", file.display()))
}

fn game_puppet_preview_source_identity(
    plan: &BuildPlan,
) -> eyre::Result<GamePuppetPreviewSourceIdentity> {
    plan.recheck_named_inputs()?;
    let repository = gix::discover(plan.repository_root()).ok();
    let git_revision = repository
        .as_ref()
        .and_then(|repo| repo.head_id().ok())
        .map_or_else(|| "unavailable".to_owned(), |id| id.to_string());
    let working_tree_dirty = repository.as_ref().is_none_or(|repo| {
        git_read::working_tree_dirty(repo, Some(UntrackedFiles::Files)).unwrap_or(true)
    });

    let mut source_inputs = vec![plan.lockfile_path.clone()];
    let workspace = plan.repository_root().join("platform/cli");
    if workspace.join("Cargo.toml").is_file() {
        source_inputs.extend([
            workspace.join("Cargo.toml"),
            workspace.join("Cargo.lock"),
            workspace.join("crates"),
        ]);
    }
    let mut fingerprint_input = b"sfm-game-puppet-source-identity-v2\n".to_vec();
    let selected_project = match &plan.identity {
        BuildProjectIdentity::Worktree { root, .. } => {
            source_inputs.push(root.join("platform/minecraft/src"));
            None
        }
        BuildProjectIdentity::Catalog { project, .. } => Some(project.as_ref()),
    };
    if let Some(project) = selected_project {
        // The checked receipt binds selected authored and rendered bytes to this
        // projection's context. Unselected templates and the retired flat tree
        // cannot become evidence for a catalog runtime.
        fingerprint_input.extend_from_slice(project.ownership_identity()?.as_bytes());
        fingerprint_input.push(b'\n');
    }
    let mut files = Vec::new();
    for input in source_inputs {
        if input.is_file() {
            files.push(input);
        } else if input.is_dir() {
            files.extend(collect_files_under(&input)?);
        }
    }
    files.sort();
    files.dedup();
    for file in files {
        let relative = game_puppet_preview_relative_source_path(plan.repository_root(), &file)?;
        fingerprint_input
            .extend_from_slice(relative.to_string_lossy().replace('\\', "/").as_bytes());
        fingerprint_input.push(b'\n');
        fingerprint_input.extend_from_slice(
            ContentHash::from_path(&file, ContentHashAlgorithm::Blake3)?
                .to_string()
                .as_bytes(),
        );
        fingerprint_input.push(b'\n');
    }
    Ok(GamePuppetPreviewSourceIdentity {
        git_revision,
        working_tree_dirty,
        source_fingerprint: ContentHash::from_bytes(
            &fingerprint_input,
            ContentHashAlgorithm::Blake3,
        ),
    })
}

const GAME_PUPPET_PREVIEW_CONTACT_SHEET_HEADER: &str = r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>SFM viewport preview</title><style>
body{font:14px/1.4 system-ui,sans-serif;background:#111;color:#eee;margin:clamp(12px,3vw,24px)}
h1{margin:0 0 1rem;font-size:clamp(1.35rem,2vw,2rem)}
.preview-sections{display:flex;flex-wrap:wrap;align-items:flex-start;gap:1rem}
.capture-section{box-sizing:border-box;flex:1 1 34rem;min-width:min(100%,20rem);max-width:60rem;padding:1rem;border:1px solid #555;border-radius:6px;background:#181818}
.capture-section h2{margin:0 0 .75rem;font-size:1.05rem;overflow-wrap:anywhere}
.table-wrap{max-width:100%;overflow-x:auto;overscroll-behavior-x:contain}
table{border-collapse:collapse;width:100%;min-width:34rem}
th,td{border:1px solid #555;padding:8px;vertical-align:top;background:#222}
th{background:#181818;text-align:left}
.cell{min-width:220px}
.cell img{display:block;width:100%;max-width:420px;height:auto}
.meta{font-family:ui-monospace,SFMono-Regular,Consolas,monospace;margin-bottom:8px;color:#8ee;white-space:normal;overflow-wrap:anywhere}
@media (max-width:700px){body{margin:12px}.preview-sections{display:block}.capture-section{max-width:none;margin-bottom:1rem}.capture-section:last-child{margin-bottom:0}}
</style></head><body><h1>SFM viewport preview</h1><main class="preview-sections">"#;

fn render_game_puppet_preview_contact_sheet(
    artifacts: &[GamePuppetPreviewArtifact],
    from_run_root: bool,
) -> String {
    let mut groups = BTreeMap::<(&str, &str), Vec<&GamePuppetPreviewArtifact>>::new();
    for artifact in artifacts {
        groups
            .entry((&artifact.puppet_name, &artifact.capture_name))
            .or_default()
            .push(artifact);
    }
    let mut html = String::from(GAME_PUPPET_PREVIEW_CONTACT_SHEET_HEADER);
    for ((puppet, capture), cells) in groups {
        let sizes = cells
            .iter()
            .filter_map(|cell| {
                cell.metadata
                    .viewport
                    .as_ref()
                    .map(|view| (view.actual_window_width, view.actual_window_height))
            })
            .collect::<BTreeSet<_>>();
        let mut scales = cells
            .iter()
            .filter_map(|cell| {
                cell.metadata
                    .viewport
                    .as_ref()
                    .map(|view| view.requested_gui_scale.clone())
            })
            .collect::<Vec<_>>();
        scales.sort_by_key(|scale| {
            if scale == "auto" {
                0
            } else {
                scale.parse::<u16>().unwrap_or(u16::MAX).saturating_add(1)
            }
        });
        scales.dedup();
        let _ = write!(
            html,
            "<section class=\"capture-section\"><h2>{} / {}</h2><div class=\"table-wrap\"><table><thead><tr><th scope=\"col\">Window</th>",
            escape_html(puppet),
            escape_html(capture)
        );
        for scale in &scales {
            let _ = write!(html, "<th scope=\"col\">GUI {}</th>", escape_html(scale));
        }
        html.push_str("</tr></thead><tbody>");
        for (width, height) in sizes {
            let _ = write!(html, "<tr><th>{width}×{height}</th>");
            for scale in &scales {
                let cell = cells.iter().find_map(|cell| {
                    cell.metadata.viewport.as_ref().and_then(|view| {
                        (view.actual_window_width == width
                            && view.actual_window_height == height
                            && view.requested_gui_scale == *scale)
                            .then_some((cell, view))
                    })
                });
                if let Some((artifact, view)) = cell {
                    let path = if from_run_root {
                        artifact
                            .relative_path
                            .components()
                            .skip(2)
                            .collect::<PathBuf>()
                    } else {
                        artifact.relative_path.clone()
                    };
                    let path = escape_html(&path.to_string_lossy().replace('\\', "/"));
                    let _ = write!(
                        html,
                        "<td class=\"cell\"><div class=\"meta\">effective {} · logical {}×{} · framebuffer {}×{}</div><a href=\"{path}\"><img loading=\"lazy\" src=\"{path}\" alt=\"{}\"></a></td>",
                        view.effective_gui_scale,
                        view.logical_width,
                        view.logical_height,
                        view.framebuffer_width,
                        view.framebuffer_height,
                        escape_html(capture)
                    );
                } else {
                    html.push_str("<td>unsupported</td>");
                }
            }
            html.push_str("</tr>");
        }
        html.push_str("</tbody></table></div></section>");
    }
    html.push_str("</main></body></html>");
    html
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod game_puppet_preview_tests {
    use super::ContentHash;
    use super::ContentHashAlgorithm;
    use super::GamePuppetControlCli;
    use super::GamePuppetPreviewArtifact;
    use super::GamePuppetPreviewCaptureMetadata;
    use super::GamePuppetPreviewCaptureProfile;
    use super::GamePuppetPreviewDataArtifactMetadata;
    use super::GamePuppetPreviewManifest;
    use super::GamePuppetPreviewManifestArtifact;
    use super::GamePuppetPreviewManifestCapture;
    use super::GamePuppetPreviewManifestTerminalArtifact;
    use super::GamePuppetPreviewSourceIdentity;
    use super::GamePuppetPreviewVariantObservation;
    use super::GamePuppetPreviewViewport;
    use super::GamePuppetPreviewViewportCrop;
    use super::MAX_GAME_PUPPET_ARTIFACT_BYTES;
    use super::RunKind;
    use super::allocate_game_puppet_preview_run_root;
    use super::apply_game_puppet_control_cli_property;
    use super::captioned_viewport_geometry;
    use super::client_automation_requires_control_cli;
    use super::control_cli_locked_fetch_command;
    use super::create_game_puppet_preview_run_root;
    use super::game_puppet_control_cli_paths;
    use super::game_puppet_preview_artifact_file_name;
    use super::is_safe_preview_name;
    use super::parse_game_puppet_capture_metadata;
    use super::parse_game_puppet_data_artifact_metadata;
    use super::parse_game_puppet_terminal_artifact_metadata;
    use super::png_dimensions;
    use super::prepare_game_puppet_control_cli;
    use super::publish_game_puppet_data_artifacts;
    use super::render_game_puppet_preview_contact_sheet;
    use super::validate_game_puppet_data_artifact_payload;
    use crate::cancellation::CancellationToken;
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::Path;
    use tempfile::tempdir;

    #[test]
    fn preview_names_are_confined_to_the_artifact_namespace() {
        assert!(is_safe_preview_name("move_1_stack_direct"));
        assert!(is_safe_preview_name("overview-07"));
        assert!(!is_safe_preview_name(""));
        assert!(!is_safe_preview_name("../escape"));
        assert!(!is_safe_preview_name("not a capture"));
        assert!(!is_safe_preview_name("UPPERCASE"));
    }

    #[test]
    fn control_cli_cache_recovery_command_quotes_the_selected_manifest() {
        let manifest = Path::new("D:/SFM's worktree/$preserved/platform/cli/Cargo.toml");
        let command = control_cli_locked_fetch_command(manifest);
        #[cfg(windows)]
        assert_eq!(
            command,
            "cargo fetch --locked --manifest-path 'D:/SFM''s worktree/$preserved/platform/cli/Cargo.toml'"
        );
        #[cfg(not(windows))]
        assert_eq!(
            command,
            "cargo fetch --locked --manifest-path 'D:/SFM'\"'\"'s worktree/$preserved/platform/cli/Cargo.toml'"
        );
    }

    #[test]
    fn game_puppet_control_cli_is_checkout_scoped_and_explicitly_published() {
        let checkout = Path::new("D:/example/sfm/1.19.2");
        let (manifest, target_dir, executable) = game_puppet_control_cli_paths(checkout);
        assert_eq!(manifest, checkout.join("platform/cli/Cargo.toml"));
        assert_eq!(target_dir, checkout.join("platform/cli/target"));
        assert_eq!(
            executable,
            target_dir
                .join("debug")
                .join(format!("sfm{}", std::env::consts::EXE_SUFFIX))
        );
        let control_cli = GamePuppetControlCli {
            executable: executable.clone(),
            source_root: None,
        };

        let mut properties = BTreeMap::new();
        apply_game_puppet_control_cli_property(
            &mut properties,
            RunKind::GameTestPreview,
            Some(&control_cli),
        );
        assert_eq!(
            properties.get("sfm.controlCliExecutable"),
            Some(&executable.display().to_string())
        );
        assert!(!properties.contains_key("sfm.controlCliSourceRoot"));

        let mut ordinary_client_properties = BTreeMap::new();
        apply_game_puppet_control_cli_property(
            &mut ordinary_client_properties,
            RunKind::Client,
            Some(&control_cli),
        );
        assert!(ordinary_client_properties.is_empty());
    }

    #[test]
    fn ambient_client_tests_provision_and_publish_the_same_control_cli_as_puppets() {
        let (_, _, executable) = game_puppet_control_cli_paths(Path::new("example-checkout"));
        let control_cli = GamePuppetControlCli {
            executable: executable.clone(),
            source_root: None,
        };
        for kind in [RunKind::ClientPuppet, RunKind::GameTestPreview] {
            assert!(client_automation_requires_control_cli(kind));
            let mut properties = BTreeMap::new();
            apply_game_puppet_control_cli_property(&mut properties, kind, Some(&control_cli));
            assert_eq!(
                properties.get("sfm.controlCliExecutable"),
                Some(&executable.display().to_string())
            );
            let mut missing = BTreeMap::new();
            apply_game_puppet_control_cli_property(&mut missing, kind, None);
            assert!(missing.is_empty());
        }
        for kind in [
            RunKind::Client,
            RunKind::ClientSmoke,
            RunKind::Server,
            RunKind::GameTestServer,
            RunKind::Data,
            RunKind::Test,
        ] {
            assert!(!client_automation_requires_control_cli(kind));
            let mut properties = BTreeMap::new();
            apply_game_puppet_control_cli_property(&mut properties, kind, Some(&control_cli));
            assert!(properties.is_empty());
        }
    }

    #[test]
    fn control_cli_source_override_dry_run_does_not_need_destination_manifests_or_build() {
        let directory = tempdir().unwrap();
        let baseline = directory.path().join("baseline");
        let destination = directory.path().join("destination");
        fs::create_dir_all(&destination).unwrap();
        let (manifest, target, _) = game_puppet_control_cli_paths(&baseline);
        fs::create_dir_all(manifest.parent().unwrap()).unwrap();
        // These deliberately cannot build. A dry run must only validate the existing inputs.
        fs::write(&manifest, "unchanged manifest").unwrap();
        let lockfile = manifest.with_file_name("Cargo.lock");
        fs::write(&lockfile, "unchanged lockfile").unwrap();
        let source_root = baseline.canonicalize().unwrap();
        let (_, _, expected_executable) = game_puppet_control_cli_paths(&source_root);
        for kind in [
            RunKind::Client,
            RunKind::ClientPuppet,
            RunKind::GameTestPreview,
        ] {
            let prepared = prepare_game_puppet_control_cli(
                &Default::default(),
                &destination,
                kind,
                Some(&baseline),
                true,
                &CancellationToken::new(),
            )
            .unwrap()
            .unwrap();
            assert_eq!(prepared.executable, expected_executable);
            assert_eq!(prepared.source_root.as_ref(), Some(&source_root));
            let mut properties = BTreeMap::new();
            apply_game_puppet_control_cli_property(&mut properties, kind, Some(&prepared));
            assert_eq!(
                properties["sfm.controlCliExecutable"],
                expected_executable.display().to_string()
            );
            assert_eq!(
                properties["sfm.controlCliSourceRoot"],
                source_root.display().to_string()
            );
        }
        assert!(!target.exists(), "dry run must not start Cargo");
        assert!(!destination.join("platform").exists());
        assert_eq!(fs::read_to_string(manifest).unwrap(), "unchanged manifest");
        assert_eq!(fs::read_to_string(lockfile).unwrap(), "unchanged lockfile");
        let error = prepare_game_puppet_control_cli(
            &Default::default(),
            &destination,
            RunKind::ClientPuppet,
            None,
            true,
            &CancellationToken::new(),
        )
        .unwrap_err();
        assert!(error.to_string().contains("Cargo.toml"), "{error}");
    }

    #[test]
    fn control_cli_source_override_rejects_missing_inputs_without_fallback() {
        let directory = tempdir().unwrap();
        let source = directory.path().join("source");
        let (manifest, _, _) = game_puppet_control_cli_paths(&source);
        fs::create_dir_all(manifest.parent().unwrap()).unwrap();
        fs::write(&manifest, "manifest").unwrap();
        let error = prepare_game_puppet_control_cli(
            &Default::default(),
            directory.path(),
            RunKind::ClientPuppet,
            Some(&source),
            true,
            &CancellationToken::new(),
        )
        .unwrap_err();
        assert!(error.to_string().contains("Cargo.lock"), "{error}");
        for invalid in [directory.path().join("missing"), std::path::PathBuf::new()] {
            assert!(
                prepare_game_puppet_control_cli(
                    &Default::default(),
                    &source,
                    RunKind::ClientPuppet,
                    Some(&invalid),
                    true,
                    &CancellationToken::new(),
                )
                .is_err()
            );
        }
        assert!(
            prepare_game_puppet_control_cli(
                &Default::default(),
                directory.path(),
                RunKind::Client,
                None,
                true,
                &CancellationToken::new(),
            )
            .unwrap()
            .is_none()
        );
    }

    #[test]
    fn preview_artifact_file_names_begin_with_the_caption_figure_number() {
        assert_eq!(
            game_puppet_preview_artifact_file_name(1, "overview-00"),
            "figure_01_overview-00.png"
        );
        assert_eq!(
            game_puppet_preview_artifact_file_name(12, "disk-program"),
            "figure_12_disk-program.png"
        );
    }

    #[test]
    fn preview_contact_sheet_wraps_independent_capture_sections() {
        let artifact =
            |puppet: &str, capture: &str, figure: u32, scale: &str| GamePuppetPreviewArtifact {
                puppet_name: puppet.to_string(),
                variant: format!("1280x720@{scale}"),
                capture_name: capture.to_string(),
                figure_number: figure,
                relative_path: std::path::PathBuf::from(format!("{puppet}/{capture}-{scale}.png")),
                width: 1280,
                height: 834,
                caption_pixel_height: 114,
                viewport_crop: GamePuppetPreviewViewportCrop {
                    x: 0,
                    y: 114,
                    width: 1280,
                    height: 720,
                },
                hash: ContentHash::from_bytes(b"preview", ContentHashAlgorithm::Blake3),
                metadata: GamePuppetPreviewCaptureMetadata {
                    puppet: Some(puppet.to_string()),
                    variant: Some(format!("1280x720@{scale}")),
                    capture: Some(capture.to_string()),
                    figure_number: Some(figure),
                    camera: None,
                    screen: Some("title".to_string()),
                    hud_hidden: Some(true),
                    viewport: Some(GamePuppetPreviewVariantObservation {
                        actual_window_width: 1280,
                        actual_window_height: 720,
                        framebuffer_width: 1280,
                        framebuffer_height: 720,
                        requested_gui_scale: scale.to_string(),
                        effective_gui_scale: if scale == "auto" { 3 } else { 2 },
                        logical_width: 427,
                        logical_height: 240,
                    }),
                },
            };
        let html = render_game_puppet_preview_contact_sheet(
            &[
                artifact("puppet_a", "first", 1, "auto"),
                artifact("puppet_b", "second", 2, "1"),
            ],
            false,
        );

        assert!(html.contains("<main class=\"preview-sections\">"));
        assert_eq!(
            html.matches("<section class=\"capture-section\">").count(),
            2
        );
        assert!(html.contains("display:flex"));
        assert!(html.contains("flex-wrap:wrap"));
        assert!(html.contains("overflow-x:auto"));
        assert!(html.contains("@media (max-width:700px)"));
        assert!(html.contains("alt=\"first\""));
        assert!(html.contains("height:auto"));
        assert!(html.contains("</main></body></html>"));
    }

    #[test]
    fn preview_runs_receive_unique_nonce_directories() {
        let temporary = tempdir().expect("temporary artifact root");
        let artifact_root = temporary.path().join("game-test-preview");
        let (first_id, first_root) = create_game_puppet_preview_run_root(
            &artifact_root,
            Some("title_screen_command_palette_echo"),
        )
        .expect("first preview run directory");
        let (second_id, second_root) = create_game_puppet_preview_run_root(
            &artifact_root,
            Some("title_screen_command_palette_echo"),
        )
        .expect("second preview run directory");

        assert_ne!(first_id, second_id);
        assert!(first_root.is_dir());
        assert!(second_root.is_dir());
        assert!(first_id.starts_with("title_screen_com-"));
        assert!(second_id.starts_with("title_screen_com-"));
        assert!(first_id.len() <= 36);
        assert!(second_id.len() <= 36);
    }

    #[test]
    fn preview_run_collision_keeps_nonce_within_legacy_path_budget() {
        let temporary = tempdir().expect("temporary artifact root");
        let run_parent = temporary.path().join("runs");
        fs::create_dir(&run_parent).unwrap();
        let run_base = "title_screen_com-20260929-201530";
        assert_eq!(run_base.len(), 32);
        assert_eq!(format!("{run_base}-999").len(), 36);

        let (first_id, first_root) =
            allocate_game_puppet_preview_run_root(&run_parent, run_base).unwrap();
        let (second_id, second_root) =
            allocate_game_puppet_preview_run_root(&run_parent, run_base).unwrap();
        assert_eq!(first_id, format!("{run_base}-000"));
        assert_eq!(second_id, format!("{run_base}-001"));
        assert!(first_root.is_dir() && second_root.is_dir());
        assert!(first_id.len() <= 36 && second_id.len() <= 36);
    }

    #[test]
    fn png_dimensions_require_a_complete_ihdr() {
        let mut png = vec![137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13];
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&1280_u32.to_be_bytes());
        png.extend_from_slice(&720_u32.to_be_bytes());
        assert_eq!(png_dimensions(&png), Some((1280, 720)));
        assert_eq!(png_dimensions(&png[..23]), None);
        assert_eq!(png_dimensions(&[0; 24]), None);
    }

    #[test]
    fn captioned_capture_records_a_bounded_native_viewport_crop() {
        let normal = GamePuppetPreviewVariantObservation {
            actual_window_width: 1280,
            actual_window_height: 720,
            framebuffer_width: 1280,
            framebuffer_height: 720,
            requested_gui_scale: "auto".to_string(),
            effective_gui_scale: 3,
            logical_width: 427,
            logical_height: 240,
        };
        let (caption, crop) =
            captioned_viewport_geometry(1280, 834, &normal).expect("normal caption geometry");
        assert_eq!(caption, 114);
        assert_eq!(
            crop,
            GamePuppetPreviewViewportCrop {
                x: 0,
                y: 114,
                width: 1280,
                height: 720,
            }
        );

        let scale_seven = GamePuppetPreviewVariantObservation {
            actual_window_width: 3840,
            actual_window_height: 2130,
            framebuffer_width: 3840,
            framebuffer_height: 2130,
            requested_gui_scale: "7".to_string(),
            effective_gui_scale: 7,
            logical_width: 549,
            logical_height: 305,
        };
        let (caption, crop) = captioned_viewport_geometry(3840, 2396, &scale_seven)
            .expect("GUI-scale-7 caption geometry");
        assert_eq!(caption, 266);
        assert_eq!(crop.y, 266);
        assert_eq!((crop.width, crop.height), (3840, 2130));

        let _ = captioned_viewport_geometry(1279, 834, &normal).unwrap_err();
        let _ = captioned_viewport_geometry(1280, 1745, &normal).unwrap_err();
    }

    #[test]
    fn preview_manifest_uses_facet_json_with_the_stable_external_field_names() {
        let hash = ContentHash::from_bytes(b"preview", ContentHashAlgorithm::Blake3);
        let manifest = GamePuppetPreviewManifest {
            branch: "1.19.2".to_string(),
            projection: None,
            minecraft_version: "1.19.2".to_string(),
            puppet_selection: "move_1_stack_direct_walkthrough".to_string(),
            game_test: None,
            source_identity: Some(GamePuppetPreviewSourceIdentity {
                git_revision: "0123456789abcdef".to_string(),
                working_tree_dirty: true,
                source_fingerprint: hash,
            }),
            viewport: GamePuppetPreviewViewport {
                width: 1280,
                height: 720,
            },
            viewport_role: "initial-launch-window".to_string(),
            viewport_selection: "preferred".to_string(),
            capture_profile: GamePuppetPreviewCaptureProfile {
                native_main_render_target: false,
                composition: "captioned-native-main-render-target".to_string(),
                hide_hud: true,
                clear_transient_overlays: false,
            },
            captures: vec![GamePuppetPreviewManifestCapture {
                puppet: "move_1_stack_direct_walkthrough".to_string(),
                figure: 1,
                capture: "overview-00".to_string(),
                variant: "1280x720@auto".to_string(),
                viewport: None,
                path: "move_1_stack_direct_walkthrough/figure_01_overview-00.png".to_string(),
                width: 1280,
                height: 807,
                caption_pixel_height: 87,
                viewport_crop: Some(GamePuppetPreviewViewportCrop {
                    x: 0,
                    y: 87,
                    width: 1280,
                    height: 720,
                }),
                hash,
                camera: None,
                screen: Some("SFM \"editor\"".to_string()),
                hud_hidden: Some(true),
            }],
            terminal_artifacts: vec![GamePuppetPreviewManifestTerminalArtifact {
                puppet: "move_1_stack_direct_walkthrough".to_string(),
                artifact: "full_png".to_string(),
                variant: "1280x720@auto".to_string(),
                kind: "terminal-content".to_string(),
                path: "runs/example/terminal_full_png.txt".to_string(),
                bytes: 42,
                hash,
            }],
            artifacts: vec![GamePuppetPreviewManifestArtifact {
                puppet: "move_1_stack_direct_walkthrough".to_string(),
                artifact: "query-counts".to_string(),
                variant: "1280x720@auto".to_string(),
                format: "json".to_string(),
                content_type: "application/json".to_string(),
                path: "runs/example/artifact_query-counts.json".to_string(),
                bytes: 24,
                hash,
            }],
        };

        let json =
            facet_json::to_string_pretty(&manifest).expect("preview manifest should serialize");
        assert!(json.contains("\"minecraftVersion\": \"1.19.2\""));
        assert!(json.contains("\"puppetSelection\": \"move_1_stack_direct_walkthrough\""));
        assert!(json.contains("\"gitRevision\": \"0123456789abcdef\""));
        assert!(json.contains("\"workingTreeDirty\": true"));
        assert!(json.contains("\"sourceFingerprint\""));
        assert!(json.contains("\"viewportRole\": \"initial-launch-window\""));
        assert!(json.contains("\"nativeMainRenderTarget\": false"));
        assert!(json.contains("\"composition\": \"captioned-native-main-render-target\""));
        assert!(json.contains("\"captionPixelHeight\": 87"));
        assert!(json.contains("\"viewportCrop\""));
        assert!(json.contains("\"hudHidden\": true"));
        assert!(json.contains("\"clearTransientOverlays\": false"));
        assert!(json.contains(&format!("\"hash\": \"{hash}\"")));
        assert!(json.contains("\"screen\": \"SFM \\\"editor\\\"\""));
        assert!(json.contains("\"terminalArtifacts\""));
        assert!(json.contains("\"kind\": \"terminal-content\""));
        assert!(json.contains("\"artifacts\""));
        assert!(json.contains("\"contentType\": \"application/json\""));
        assert!(json.contains("\"artifact\": \"query-counts\""));
        assert!(!json.contains("minecraft_version"));
    }

    #[test]
    fn generic_artifact_marker_publishes_validated_utf8_and_hash_beside_captures() {
        let temporary = tempdir().expect("temporary preview roots");
        let working_dir = temporary.path().join("working");
        let staging_dir = working_dir.join("puppet-artifacts");
        let artifact_root = temporary.path().join("published");
        fs::create_dir_all(&staging_dir).expect("create staging directory");
        let file_name = "artifact-probe__machine-state__1280x720_auto.json";
        let payload = "{\"schema\":\"sfm.puppet-evidence/1\",\"label\":\"\u{96ea}\"}";
        fs::write(staging_dir.join(file_name), payload.as_bytes()).expect("write staged artifact");
        let marker = format!(
            "SFM_GAME_PUPPET_ARTIFACT_WRITTEN puppet=artifact-probe variant=1280x720@auto artifact=machine-state format=json file={file_name} bytes={}",
            payload.len()
        );

        let published = publish_game_puppet_data_artifacts(
            &marker,
            &working_dir,
            &artifact_root,
            Path::new("runs/probe"),
        )
        .expect("publish data artifact");

        assert_eq!(published.len(), 1);
        assert_eq!(published[0].content_type, "application/json");
        assert_eq!(published[0].bytes, u64::try_from(payload.len()).unwrap());
        let relative =
            Path::new("runs/probe/artifact-probe/1280x720_auto/artifact_machine-state.json");
        assert_eq!(published[0].relative_path, relative);
        assert_eq!(
            fs::read_to_string(artifact_root.join(relative)).expect("read published artifact"),
            payload
        );
        assert_eq!(
            published[0].hash,
            ContentHash::from_bytes(payload.as_bytes(), ContentHashAlgorithm::Blake3)
        );
    }

    #[test]
    fn generic_artifact_validation_rejects_duplicates_size_mismatch_and_invalid_json() {
        let duplicate = "SFM_GAME_PUPPET_ARTIFACT_WRITTEN puppet=p variant=1280x720@auto artifact=a format=utf8 file=p__a__1280x720_auto.txt bytes=1\n\
                         SFM_GAME_PUPPET_ARTIFACT_WRITTEN puppet=p variant=1280x720@auto artifact=b format=utf8 file=p__a__1280x720_auto.txt bytes=1";
        assert!(
            parse_game_puppet_data_artifact_metadata(duplicate)
                .expect_err("duplicate source files must fail")
                .to_string()
                .contains("reported more than once")
        );

        let temporary = tempdir().expect("temporary preview roots");
        let mismatched_marker = "SFM_GAME_PUPPET_ARTIFACT_WRITTEN puppet=p variant=1280x720@auto artifact=a format=utf8 file=p__other__1280x720_auto.txt bytes=1";
        assert!(
            publish_game_puppet_data_artifacts(
                mismatched_marker,
                temporary.path(),
                &temporary.path().join("published"),
                Path::new("runs/probe"),
            )
            .expect_err("marker identity must match the deterministic staging filename")
            .to_string()
            .contains("not safely namespaced")
        );

        let metadata = GamePuppetPreviewDataArtifactMetadata {
            puppet_name: "p".to_string(),
            variant: "1280x720@auto".to_string(),
            artifact_name: "a".to_string(),
            format: "json".to_string(),
            file_name: "p__a__1280x720_auto.json".to_string(),
            reported_bytes: 2,
        };
        assert!(
            validate_game_puppet_data_artifact_payload(&metadata, b"{}\n")
                .expect_err("reported byte mismatch must fail")
                .to_string()
                .contains("byte count disagrees")
        );
        let invalid_json = GamePuppetPreviewDataArtifactMetadata {
            reported_bytes: 1,
            ..metadata.clone()
        };
        assert!(
            validate_game_puppet_data_artifact_payload(&invalid_json, b"{")
                .expect_err("invalid JSON must fail")
                .to_string()
                .contains("not valid JSON")
        );
        let invalid_utf8 = GamePuppetPreviewDataArtifactMetadata {
            format: "utf8".to_string(),
            reported_bytes: 1,
            ..metadata.clone()
        };
        assert!(
            validate_game_puppet_data_artifact_payload(&invalid_utf8, &[0xff])
                .expect_err("invalid UTF-8 must fail")
                .to_string()
                .contains("not valid UTF-8")
        );
        let oversized = GamePuppetPreviewDataArtifactMetadata {
            format: "utf8".to_string(),
            reported_bytes: u64::try_from(MAX_GAME_PUPPET_ARTIFACT_BYTES + 1).unwrap(),
            ..metadata
        };
        assert!(
            validate_game_puppet_data_artifact_payload(
                &oversized,
                &vec![b'x'; MAX_GAME_PUPPET_ARTIFACT_BYTES + 1],
            )
            .expect_err("oversized data must fail")
            .to_string()
            .contains("exceeds")
        );
    }

    #[test]
    fn terminal_artifact_metadata_distinguishes_content_push_and_properties_evidence() {
        let metadata = parse_game_puppet_terminal_artifact_metadata(
            "SFM_GAME_PUPPET_TERMINAL_CONTENT_WRITTEN puppet=terminal_transport variant=1280x720@auto artifact=full_png file=terminal_transport__full_png.txt chars=42\n\
             SFM_GAME_PUPPET_TERMINAL_PUSH_EVIDENCE_WRITTEN puppet=terminal_transport variant=1280x720@auto artifact=full_png file=terminal_transport__full_png__push-evidence.txt chars=99\n\
             SFM_GAME_PUPPET_TERMINAL_PROPERTIES_EVIDENCE_WRITTEN puppet=terminal_transport variant=1280x720@auto artifact=full_png file=terminal_transport__full_png__terminal-properties.txt chars=199",
        )
        .expect("terminal artifact markers should parse");

        assert_eq!(metadata.len(), 3);
        assert_eq!(metadata[0].kind, "terminal-content");
        assert_eq!(metadata[0].variant, "1280x720@auto");
        assert_eq!(metadata[1].kind, "push-evidence");
        assert_eq!(metadata[2].kind, "terminal-properties");
        assert_ne!(metadata[0].file_name, metadata[1].file_name);
        assert_ne!(metadata[1].file_name, metadata[2].file_name);
    }

    #[test]
    fn duplicate_terminal_artifact_files_are_rejected() {
        let error = parse_game_puppet_terminal_artifact_metadata(
            "SFM_GAME_PUPPET_TERMINAL_CONTENT_WRITTEN puppet=p variant=1280x720@auto artifact=a file=p__a.txt\n\
             SFM_GAME_PUPPET_TERMINAL_PUSH_EVIDENCE_WRITTEN puppet=p variant=1280x720@auto artifact=a file=p__a.txt",
        )
        .expect_err("duplicate source files must not silently overwrite evidence");

        assert!(error.to_string().contains("reported more than once"));
    }

    #[test]
    fn capture_metadata_is_read_from_the_structured_client_marker() {
        let metadata = parse_game_puppet_capture_metadata(
            "SFM_GAME_PUPPET_CAPTURE_QUEUED puppet=move_1_stack_direct_walkthrough variant=1280x720@auto capture=overview-00 file=move_1_stack_direct_walkthrough__overview-00.png figure=1 actual_width=1280 actual_height=720 framebuffer_width=1280 framebuffer_height=720 requested_gui_scale=auto effective_gui_scale=3 logical_width=427 logical_height=240 camera_x=7.5 camera_y=-52.5 camera_z=0.5 camera_yaw=90.0 camera_pitch=35.5 screen=world hud_hidden=true",
        );
        let capture = metadata
            .get("move_1_stack_direct_walkthrough__overview-00.png")
            .expect("capture metadata should be indexed by emitted file");
        let camera = capture
            .camera
            .as_ref()
            .expect("camera pose should be recorded");
        assert!((camera.x - 7.5).abs() < f64::EPSILON);
        assert!((camera.y + 52.5).abs() < f64::EPSILON);
        assert!((camera.yaw - 90.0).abs() < f64::EPSILON);
        assert_eq!(capture.figure_number, Some(1));
        assert_eq!(capture.screen.as_deref(), Some("world"));
        assert_eq!(capture.hud_hidden, Some(true));
        assert_eq!(capture.variant.as_deref(), Some("1280x720@auto"));
        assert_eq!(
            capture
                .viewport
                .as_ref()
                .map(|viewport| viewport.logical_width),
            Some(427)
        );
    }

    #[test]
    fn held_capture_viewport_is_not_replaced_by_restored_launch_dimensions() {
        let metadata = parse_game_puppet_capture_metadata(
            "SFM_GAME_PUPPET_CAPTURE_QUEUED puppet=title_screen variant=2000x2000@4 capture=held file=held.png figure=1 actual_width=2000 actual_height=2000 framebuffer_width=2000 framebuffer_height=2000 requested_gui_scale=4 effective_gui_scale=4 logical_width=500 logical_height=500\n\
             SFM_GAME_PUPPET_VIEWPORT_RETAINED keep_open_seconds=5 variant=2000x2000@4 actual_width=2000 actual_height=2000\n\
             SFM_GAME_PUPPET_VIEWPORT_RESTORED actual_width=1280 actual_height=720 framebuffer_width=1280 framebuffer_height=720 effective_gui_scale=3 logical_width=427 logical_height=240",
        );
        let capture = metadata.get("held.png").unwrap();
        let viewport = capture.viewport.as_ref().unwrap();
        assert_eq!(capture.variant.as_deref(), Some("2000x2000@4"));
        assert_eq!(viewport.actual_window_width, 2000);
        assert_eq!(viewport.actual_window_height, 2000);
        assert_eq!(viewport.framebuffer_width, 2000);
        assert_eq!(viewport.framebuffer_height, 2000);
        assert_eq!(viewport.requested_gui_scale, "4");
        assert_eq!(viewport.effective_gui_scale, 4);
        assert_eq!(viewport.logical_width, 500);
        assert_eq!(viewport.logical_height, 500);
    }
}

pub(super) fn should_include_project_run_dependencies(
    kind: RunKind,
    run_options: &RunOptions,
) -> bool {
    !is_solo_client_like_launch(kind, run_options)
}

pub(super) fn should_include_plain_run_dependencies(
    kind: RunKind,
    run_options: &RunOptions,
) -> bool {
    should_include_project_run_dependencies(kind, run_options)
        || matches!(kind, RunKind::Client | RunKind::ClientSmoke)
}

fn is_solo_client_like_launch(kind: RunKind, run_options: &RunOptions) -> bool {
    run_options.client_solo && matches!(kind, RunKind::Client | RunKind::ClientSmoke)
}

// A path and its input marker alone do not establish that a retained runtime
// derivative still contains the bytes produced for those inputs.
fn run_jar_current(output: &Path, input_state: &str, refresh: bool) -> eyre::Result<bool> {
    if refresh || !output.is_file() {
        return Ok(false);
    }
    let recorded_input = match fs::read_to_string(output.with_extension("inputs.sha1")) {
        Ok(value) => value,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    if recorded_input != input_state {
        return Ok(false);
    }
    let expected = match fs::read_to_string(output.with_extension("output.blake3")) {
        Ok(value) => value,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    let actual = ContentHash::from_path(output, ContentHashAlgorithm::Blake3)?;
    Ok(expected.trim() == actual.to_string())
}

fn record_run_jar(output: &Path, input_state: &str) -> eyre::Result<()> {
    let digest = ContentHash::from_path(output, ContentHashAlgorithm::Blake3)?.to_string();
    atomic_write_file_in_parent(
        &output.with_extension("output.blake3"),
        ".run-jar-digest-",
        |file| {
            file.write_all(digest.as_bytes())?;
            Ok(())
        },
    )?;
    atomic_write_file_in_parent(
        &output.with_extension("inputs.sha1"),
        ".run-jar-inputs-",
        |file| {
            file.write_all(input_state.as_bytes())?;
            Ok(())
        },
    )?;
    Ok(())
}

fn short_runtime_cache_key(state: &str) -> String {
    let digest =
        ContentHash::from_bytes(state.as_bytes(), ContentHashAlgorithm::Blake3).to_string();
    let hex = digest.strip_prefix("blake3:").unwrap_or(&digest);
    hex.chars().take(16).collect()
}

fn run_jar_platform_identity(context: &ExecutionContext<'_>) -> String {
    format!(
        "mc={}\nloader={:?}\nuserdev={}\njdk={}\nos={}\narch={}\n",
        context.plan.minecraft_version,
        context.plan.loader_toolchain.kind,
        context.plan.loader_toolchain.userdev_coordinate,
        context.plan.java.version_output,
        env::consts::OS,
        env::consts::ARCH
    )
}

#[test]
fn retained_run_jar_requires_matching_inputs_and_output_bytes() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let output = temp.path().join("run.jar");
    fs::write(&output, b"original")?;
    assert!(!run_jar_current(&output, "inputs-v1", false)?);
    record_run_jar(&output, "inputs-v1")?;
    assert!(run_jar_current(&output, "inputs-v1", false)?);
    assert!(!run_jar_current(&output, "inputs-v2", false)?);
    assert!(!run_jar_current(&output, "inputs-v1", true)?);
    fs::write(&output, b"changed!")?;
    assert!(!run_jar_current(&output, "inputs-v1", false)?);
    record_run_jar(&output, "inputs-v1")?;
    assert!(run_jar_current(&output, "inputs-v1", false)?);
    Ok(())
}

#[test]
fn concurrent_same_version_projections_share_runtime_artifacts_without_lock_contention()
-> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = dunce::canonicalize(temp.path())?;
    let repository = root.join("repo");
    let proj_a = repository.join("platform/minecraft/projections/sfm-4.35.0/mc-1.19.2");
    let proj_b = repository.join("platform/minecraft/projections/sfm-dev/mc-1.19.2");
    let cache_a = proj_a.join("build/sfm-native");
    let cache_b = proj_b.join("build/sfm-native");
    fs::create_dir_all(&cache_a)?;
    fs::create_dir_all(&cache_b)?;

    let shared_root = root.join("shared-user-cache");
    let cancel = CancellationToken::new();
    let owner_a =
        native_cache_root::NativeCacheRoot::acquire_for_source(&shared_root, &repository, &proj_a, &cancel)?;
    let owner_b =
        native_cache_root::NativeCacheRoot::acquire_for_source(&shared_root, &repository, &proj_b, &cancel)?;
    let common_cache_dir = shared_root.join("minecraft-toolchain");
    let version_dir = common_cache_dir.join("minecraft/versions/1.19.2");
    let maven_dir = common_cache_dir.join("maven");
    fs::create_dir_all(&version_dir)?;
    fs::create_dir_all(&maven_dir)?;

    // Build minimal valid client.jar, forge-universal.jar, and dev compile jar fixtures.
    let write_zip = |path: &Path, entries: &[(&str, &[u8])]| -> eyre::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let file = File::create(path)?;
        let mut writer = ZipWriter::new(file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, content) in entries {
            writer.start_file(*name, options)?;
            writer.write_all(content)?;
        }
        writer.finish()?;
        Ok(())
    };
    write_zip(
        &version_dir.join("client.jar"),
        &[
            ("assets/minecraft/lang/en_us.json", b"{}"),
            ("net/minecraft/Dummy.class", b"\xCA\xFE\xBA\xBE"),
        ],
    )?;
    let forge_universal_path = maven_dir.join("net/minecraftforge/forge/1.19.2-43.4.0/forge-1.19.2-43.4.0-universal.jar");
    write_zip(
        &forge_universal_path,
        &[(
            "META-INF/MANIFEST.MF",
            concat!(
                "Manifest-Version: 1.0\r\n",
                "Implementation-Version: 43.4.0\r\n\r\n",
                "Name: net/minecraftforge/fml/loading/\r\n",
                "Implementation-Version: 43.4.0\r\n\r\n",
                "Name: net/minecraftforge/versions/forge/\r\n",
                "Implementation-Version: 43.4.0\r\n\r\n",
                "Name: net/minecraftforge/versions/mcp/\r\n",
                "Implementation-Version: 20220805.130853\r\n\r\n",
            )
            .as_bytes(),
        )],
    )?;
    let tsrg_content = b"tsrg2 srg official\ncom/example/Foo com/example/Foo\n\tf_1_ fieldOne\n\tm_1_()V methodOne\n";

    let build_fixture_plan = |minecraft_dir: PathBuf,
                              cache_dir: PathBuf,
                              owner: Arc<native_cache_root::NativeCacheRoot>|
     -> eyre::Result<BuildPlan> {
        let mut plan = tests::minimal_plan_for_paths();
        plan.worktree_path = Some(repository.clone());
        plan.minecraft_dir = minecraft_dir;
        plan.cache_dir = cache_dir.clone();
        plan.state_dir = cache_dir.join("state");
        plan.common_cache_dir = common_cache_dir.clone();
        plan.maven_cache_dir = maven_dir.clone();
        plan.minecraft_cache_dir = common_cache_dir.join("minecraft");
        plan.minecraft_version_cache_dir = version_dir.clone();
        plan.derived_cache_root = Some(shared_root.clone());
        plan.cache_owner = Some(owner);
        plan.properties
            .insert("neo_version".to_owned(), "43.4.0".to_owned());
        let mut universal_artifact = plan.artifacts[0].clone();
        universal_artifact.id = ArtifactId::from("forge-universal");
        universal_artifact.coordinate =
            Some("net.minecraftforge:forge:1.19.2-43.4.0:universal".to_owned());
        universal_artifact.url = Some("https://example.invalid/forge.jar".to_owned());
        universal_artifact.cache_path = forge_universal_path.clone();
        plan.artifacts = vec![universal_artifact];
        let mapping_dir = cache_dir.join("forge").join("1.19.2").join("mappings");
        fs::create_dir_all(&mapping_dir)?;
        fs::write(mapping_dir.join("srg_to_official.tsrg"), tsrg_content)?;
        let dev_jar = cache_dir
            .join("forge")
            .join("1.19.2")
            .join("classes")
            .join("dev-compile.jar");
        write_zip(
            &dev_jar,
            &[("net/minecraft/World.class", b"\xCA\xFE\xBA\xBE")],
        )?;
        Ok(plan)
    };

    let plan_a = build_fixture_plan(proj_a.clone(), cache_a.clone(), owner_a)?;
    let plan_b = build_fixture_plan(proj_b.clone(), cache_b.clone(), owner_b)?;

    // Two different 1.19.2 projections have independent per-projection build locks.
    let lock_a_path = build_cache_lock_path(&plan_a);
    let lock_b_path = build_cache_lock_path(&plan_b);
    assert_ne!(lock_a_path, lock_b_path);
    let _held_a = ArtifactLock::try_acquire(&lock_a_path, "proj_a")?
        .expect("proj_a build lock should acquire cleanly");
    let _held_b = ArtifactLock::try_acquire(&lock_b_path, "proj_b")?
        .expect("proj_b build lock should acquire concurrently without contention");

    // Simultaneously generate shared runtime artifacts from both 1.19.2 projections.
    let barrier = Arc::new(std::sync::Barrier::new(2));
    let run_worker = |plan: BuildPlan, barrier: Arc<std::sync::Barrier>| {
        std::thread::spawn(move || -> eyre::Result<(PathBuf, PathBuf, PathBuf, PathBuf)> {
            let ctx = ExecutionContext::new(&plan, CancellationToken::new())?;
            barrier.wait();
            let extra = ensure_client_extra_jar(&ctx)?;
            let mcp_csv = ensure_runtime_mcp_csv_mappings(&ctx)?;
            let refmap = ensure_run_refmap_remapping_file(&ctx)?;
            let forge_dev = ensure_run_forge_dev_jar(&ctx)?;
            Ok((extra, mcp_csv, refmap, forge_dev))
        })
    };
    let handle_a = run_worker(plan_a, Arc::clone(&barrier));
    let handle_b = run_worker(plan_b, barrier);
    let out_a = handle_a.join().expect("worker A panicked")?;
    let out_b = handle_b.join().expect("worker B panicked")?;

    assert_eq!(out_a, out_b, "both 1.19.2 projections must share exact runtime artifact paths");
    let (extra, mcp_csv, refmap, forge_dev) = out_a;
    assert!(extra.starts_with(&common_cache_dir) && extra.is_file());
    assert!(mcp_csv.starts_with(&common_cache_dir) && mcp_csv.join("fields.csv").is_file() && mcp_csv.join("methods.csv").is_file());
    assert!(refmap.starts_with(&common_cache_dir) && refmap.is_file());
    assert!(forge_dev.starts_with(&common_cache_dir) && forge_dev.is_file());

    // Per-projection build/sfm-native dirs must NOT contain duplicated runtime JARs or CSVs.
    for cache in [&cache_a, &cache_b] {
        assert!(!cache.join("run/client-extra.jar").exists());
        assert!(!cache.join("run/mcp-mappings").exists());
        assert!(!cache.join("project/run-refmap-remap.srg").exists());
    }
    Ok(())
}

fn build_split_neoforge_runtime(
    context: &ExecutionContext<'_>,
    input: &Path,
    universal: &Path,
    neoforge_version: &str,
    shared_runtime_dir: &Path,
) -> eyre::Result<Vec<PathBuf>> {
    let minecraft_input_state = {
        let _span = tracing::debug_span!(
            "ensure_run_neoforge_hash_split_runtime_inputs",
            input = %input.display(),
            universal = %universal.display()
        )
        .entered();
        format!(
            "{}\n{}\nsplit-minecraft-v3\n{}",
            ContentHash::from_path(input, ContentHashAlgorithm::Blake3)?,
            ContentHash::from_path(universal, ContentHashAlgorithm::Blake3)?,
            run_jar_platform_identity(context)
        )
    };
    let state_key = short_runtime_cache_key(&minecraft_input_state);
    let minecraft_output =
        shared_runtime_dir.join(format!("minecraft-{neoforge_version}-{state_key}.jar"));
    if !run_jar_current(
        &minecraft_output,
        &minecraft_input_state,
        context.plan.refresh,
    )? {
        let _ancestry = native_cache_root::NativeCacheRoot::guard_artifact_parent_if_owned(
            context.plan.cache_owner.as_deref(),
            &minecraft_output,
            &context.cancellation_token,
        )?;
        let _lock = ArtifactLock::acquire_with_cancellation(
            minecraft_output.with_extension("jar.lock"),
            format!("NeoForge split runtime jar {}", minecraft_output.display()),
            context.cancellation_token.clone(),
        )?;
        if !run_jar_current(
            &minecraft_output,
            &minecraft_input_state,
            context.plan.refresh,
        )? {
            let _span = tracing::debug_span!(
                "ensure_run_neoforge_write_split_minecraft_jar",
                output = %minecraft_output.display()
            )
            .entered();
            write_run_neoforge_minecraft_dev_jar(input, universal, &minecraft_output)?;
            record_run_jar(&minecraft_output, &minecraft_input_state)?;
        }
    }
    Ok(vec![minecraft_output, universal.to_owned()])
}

fn ensure_run_neoforge_dev_jars(
    context: &ExecutionContext<'_>,
    kind: RunKind,
) -> eyre::Result<Vec<PathBuf>> {
    let _span =
        tracing::debug_span!("ensure_run_neoforge_dev_jars", kind = %kind.command_name()).entered();
    let input = loader_dev_compile_jar(context)?;
    if !input.is_file() {
        eyre::bail!(
            "{} requires the Rust-owned NeoForm dev jar first: {}",
            kind.command_name(),
            input.display()
        );
    }
    context.assert_allowed_input(&input)?;
    let neoforge_universal = context.artifact(ArtifactId::from("neoforge-universal"))?;
    context.assert_allowed_input(&neoforge_universal.cache_path)?;
    let neoforge_version = required_property(&context.plan.properties, "neo_version")?;
    let requires_split_runtime = {
        let _span = tracing::debug_span!(
            "ensure_run_neoforge_check_split_runtime",
            universal = %neoforge_universal.cache_path.display()
        )
        .entered();
        neoforge_requires_split_runtime(&neoforge_universal.cache_path)?
    };
    let shared_runtime_dir = context
        .plan
        .common_cache_dir
        .join("neoforge-runtime")
        .join(format!("{}-{neoforge_version}", context.plan.minecraft_version));
    if requires_split_runtime {
        return build_split_neoforge_runtime(
            context, &input, &neoforge_universal.cache_path, neoforge_version, &shared_runtime_dir,
        );
    }

    let input_state = {
        let _span = tracing::debug_span!(
            "ensure_run_neoforge_hash_runtime_inputs",
            input = %input.display(),
            universal = %neoforge_universal.cache_path.display()
        )
        .entered();
        format!(
            "{}\n{}\nneoforge-run-v1\n{}",
            ContentHash::from_path(&input, ContentHashAlgorithm::Blake3)?,
            ContentHash::from_path(&neoforge_universal.cache_path, ContentHashAlgorithm::Blake3)?,
            run_jar_platform_identity(context)
        )
    };
    let state_key = short_runtime_cache_key(&input_state);
    let output = shared_runtime_dir.join(format!("neoforge-{neoforge_version}-{state_key}.jar"));
    if !run_jar_current(&output, &input_state, context.plan.refresh)? {
        let _ancestry = native_cache_root::NativeCacheRoot::guard_artifact_parent_if_owned(
            context.plan.cache_owner.as_deref(),
            &output,
            &context.cancellation_token,
        )?;
        let _lock = ArtifactLock::acquire_with_cancellation(
            output.with_extension("jar.lock"),
            format!("NeoForge runtime jar {}", output.display()),
            context.cancellation_token.clone(),
        )?;
        if !run_jar_current(&output, &input_state, context.plan.refresh)? {
            let _span = tracing::debug_span!(
                "ensure_run_neoforge_write_runtime_jar",
                output = %output.display()
            )
            .entered();
            write_run_neoforge_dev_jar(&input, &neoforge_universal.cache_path, &output)?;
            record_run_jar(&output, &input_state)?;
        }
    }
    Ok(vec![output])
}

fn ensure_run_forge_dev_jar(context: &ExecutionContext<'_>) -> eyre::Result<PathBuf> {
    let _span = tracing::debug_span!("ensure_run_forge_dev_jar").entered();
    let forge_version = required_property(&context.plan.properties, "neo_version")?;
    #[cfg(target_os = "linux")]
    linux_forge_cache::reopen_for_consumer(context)?;
    #[cfg(windows)]
    let held = forge_preparation_cache::hold_dev_jar_for_run(context)?;
    #[cfg(windows)]
    let input = match held.as_ref() {
        Some(held) => held.path().to_path_buf(),
        None => loader_dev_compile_jar(context)?,
    };
    #[cfg(not(windows))]
    let input = loader_dev_compile_jar(context)?;
    if !input.is_file() {
        eyre::bail!(
            "Forge userdev launch requires the Rust-owned mapped dev compile jar first: {}",
            input.display()
        );
    }
    context.assert_allowed_input(&input)?;
    let forge_universal = context.artifact(ArtifactId::from("forge-universal"))?;
    context.assert_allowed_input(&forge_universal.cache_path)?;

    let input_state = format!(
        "{}\n{}\nforge-run-v1\n{}",
        ContentHash::from_path(&input, ContentHashAlgorithm::Blake3)?,
        ContentHash::from_path(&forge_universal.cache_path, ContentHashAlgorithm::Blake3)?,
        run_jar_platform_identity(context)
    );
    let state_key = short_runtime_cache_key(&input_state);
    let output = context
        .plan
        .common_cache_dir
        .join("forge-runtime")
        .join(format!("{}-{forge_version}", context.plan.minecraft_version))
        .join(format!(
            "forge-{}-{forge_version}-{state_key}-dev-compile.jar",
            context.plan.minecraft_version
        ));
    if !run_jar_current(&output, &input_state, context.plan.refresh)? {
        let _ancestry = native_cache_root::NativeCacheRoot::guard_artifact_parent_if_owned(
            context.plan.cache_owner.as_deref(),
            &output,
            &context.cancellation_token,
        )?;
        let _lock = ArtifactLock::acquire_with_cancellation(
            output.with_extension("jar.lock"),
            format!("Forge runtime dev jar {}", output.display()),
            context.cancellation_token.clone(),
        )?;
        if !run_jar_current(&output, &input_state, context.plan.refresh)? {
            let _span = tracing::debug_span!(
                "ensure_run_forge_write_dev_jar",
                input = %input.display(),
                output = %output.display()
            )
            .entered();
            write_run_forge_dev_jar(&input, &forge_universal.cache_path, &output)?;
            context.recheck_compiler_image()?;
            record_run_jar(&output, &input_state)?;
        }
    }
    context.recheck_compiler_image()?;
    Ok(output)
}

fn ensure_client_extra_jar(context: &ExecutionContext<'_>) -> eyre::Result<PathBuf> {
    let _span = tracing::debug_span!("ensure_client_extra_jar").entered();
    let client_jar = context.plan.minecraft_version_cache_dir.join("client.jar");
    if !client_jar.is_file() {
        let _span = tracing::debug_span!(
            "ensure_client_extra_download_client_jar",
            output = %client_jar.display()
        )
        .entered();
        let client = Client::builder()
            .user_agent("sfm-propagate-changes/no-gradle-toolchain")
            .build()
            .wrap_err("Failed to create HTTP client")?;
        download_to_path(
            context.plan.cache_owner.as_deref(),
            &context.cancellation_token,
            &client,
            &context.plan.minecraft.client_jar_url,
            &client_jar,
        )?;
    }
    context.assert_allowed_input(&client_jar)?;

    let output = context
        .plan
        .minecraft_version_cache_dir
        .join("client-extra.jar");
    if output.is_file() && !context.plan.refresh {
        return Ok(output);
    }

    let _ancestry = native_cache_root::NativeCacheRoot::guard_artifact_parent_if_owned(
        context.plan.cache_owner.as_deref(),
        &output,
        &context.cancellation_token,
    )?;
    let _lock = ArtifactLock::acquire_with_cancellation(
        output.with_extension("jar.lock"),
        format!("client-extra jar {}", output.display()),
        context.cancellation_token.clone(),
    )?;
    if output.is_file() && !context.plan.refresh {
        return Ok(output);
    }

    let _span = tracing::debug_span!(
        "ensure_client_extra_write_jar",
        input = %client_jar.display(),
        output = %output.display()
    )
    .entered();
    write_client_extra_jar(&client_jar, &output)?;
    Ok(output)
}

fn ensure_runtime_mcp_csv_mappings(context: &ExecutionContext<'_>) -> eyre::Result<PathBuf> {
    let _span = tracing::debug_span!("ensure_runtime_mcp_csv_mappings").entered();
    let input = context.forge_mapping_path("srg_to_official.tsrg")?;
    if !input.is_file() {
        eyre::bail!(
            "Forge userdev launch requires SRG-to-named mappings first: {}",
            input.display()
        );
    }
    context.assert_allowed_input(&input)?;

    let forge_version = context
        .plan
        .properties
        .get("neo_version")
        .map_or("default", String::as_str);
    let mapping_hash = ContentHash::from_path(&input, ContentHashAlgorithm::Blake3)?.to_string();
    let state_key = short_runtime_cache_key(&mapping_hash);
    let output = context
        .plan
        .common_cache_dir
        .join("forge-runtime")
        .join(format!("{}-{forge_version}", context.plan.minecraft_version))
        .join(format!("mcp-mappings-{state_key}"));
    if !context.plan.refresh
        && output.join("fields.csv").is_file()
        && output.join("methods.csv").is_file()
    {
        return Ok(output);
    }

    let _ancestry = native_cache_root::NativeCacheRoot::guard_artifact_parent_if_owned(
        context.plan.cache_owner.as_deref(),
        &output,
        &context.cancellation_token,
    )?;
    let _lock = ArtifactLock::acquire_with_cancellation(
        output.with_extension("lock"),
        format!("Forge runtime MCP CSV mappings {}", output.display()),
        context.cancellation_token.clone(),
    )?;
    if !context.plan.refresh
        && output.join("fields.csv").is_file()
        && output.join("methods.csv").is_file()
    {
        return Ok(output);
    }

    let _span = tracing::debug_span!(
        "ensure_runtime_mcp_write_csv_mappings",
        input = %input.display(),
        output = %output.display()
    )
    .entered();
    write_runtime_mcp_csv_mappings(&input, &output)?;
    context.recheck_compiler_image()?;
    Ok(output)
}

fn ensure_run_refmap_remapping_file(context: &ExecutionContext<'_>) -> eyre::Result<PathBuf> {
    let input = context.forge_mapping_path("srg_to_official.tsrg")?;
    if !input.is_file() {
        eyre::bail!(
            "Forge userdev launch requires SRG-to-named mappings first: {}",
            input.display()
        );
    }
    context.assert_allowed_input(&input)?;

    let forge_version = context
        .plan
        .properties
        .get("neo_version")
        .map_or("default", String::as_str);
    let mapping_hash = ContentHash::from_path(&input, ContentHashAlgorithm::Blake3)?.to_string();
    let state_key = short_runtime_cache_key(&mapping_hash);
    let output = context
        .plan
        .common_cache_dir
        .join("forge-runtime")
        .join(format!("{}-{forge_version}", context.plan.minecraft_version))
        .join(format!("run-refmap-remap-{state_key}.srg"));
    if !context.plan.refresh && output.is_file() {
        return Ok(output);
    }

    let _ancestry = native_cache_root::NativeCacheRoot::guard_artifact_parent_if_owned(
        context.plan.cache_owner.as_deref(),
        &output,
        &context.cancellation_token,
    )?;
    let _lock = ArtifactLock::acquire_with_cancellation(
        output.with_extension("srg.lock"),
        format!("Forge runtime refmap remap {}", output.display()),
        context.cancellation_token.clone(),
    )?;
    if !context.plan.refresh && output.is_file() {
        return Ok(output);
    }

    write_srg_to_named_mapping_file(&input, &output)?;
    context.recheck_compiler_image()?;
    Ok(output)
}

fn resolve_run_plain_dependencies(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
    kind: RunKind,
) -> eyre::Result<Vec<PathBuf>> {
    let _span = tracing::debug_span!("resolve_run_plain_dependencies", kind = %kind.command_name())
        .entered();
    let dependencies = context.plan.parsed_dependencies()?;
    let mut artifacts = Vec::new();
    for (index, dependency) in dependencies
        .iter()
        .filter(|dependency| {
            !dependency.loader_managed()
                && dependency_selected_for_run(
                    &dependency.configuration,
                    dependency.data_run_policy,
                    kind,
                )
                && !is_api_classifier(&dependency.coordinate)
        })
        .enumerate()
    {
        artifacts.push((
            ArtifactId::from(format!("run-plain-dependency-{index}")),
            dependency.coordinate.clone(),
            ArtifactPurpose::from("Forge userdev run classpath"),
        ));
    }
    let _span = tracing::debug_span!(
        "resolve_run_plain_dependencies_resolve_artifacts",
        dependencies = artifacts.len()
    )
    .entered();
    Ok(resolver
        .resolve_artifacts(artifacts)?
        .into_iter()
        .map(|artifact| artifact.cache_path)
        .collect())
}

fn is_api_classifier(coordinate: &MavenCoordinate) -> bool {
    coordinate.classifier.as_deref() == Some("api")
}

#[expect(
    clippy::too_many_lines,
    reason = "Keep original configuration order and platform-specific held remap admission together."
)]
fn resolve_run_deobf_dependencies(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
    kind: RunKind,
) -> eyre::Result<(Vec<PathBuf>, Vec<DependencyRemapHold>)> {
    #[cfg(windows)]
    use self::forge_preparation_cache::managed_remap_receipt::MissingSeal;

    let _span = tracing::debug_span!("resolve_run_deobf_dependencies", kind = %kind.command_name())
        .entered();
    let dependency_output = context.plan.cache_dir.join("dependencies");
    let mapping_path = context.forge_mapping_path("srg_to_official.tsrg")?;
    if !mapping_path.is_file() {
        eyre::bail!(
            "{} requires generated dependency mappings first: {}",
            kind.command_name(),
            mapping_path.display()
        );
    }
    #[cfg(windows)]
    let remap_authority = if forge_preparation_cache::eligible(context) {
        forge_preparation_cache::ForgePreparationInputs::prepare_remap(context, &mapping_path)?
    } else {
        None
    };
    #[cfg(windows)]
    if let Some(owner) = &remap_authority {
        owner.recheck(context)?;
    }
    let mut selected = Vec::new();
    for dependency in context.plan.dependencies.iter().filter(|dependency| {
        dependency.artifact_treatment
            == toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3::LoaderManagedMod
            && dependency_selected_for_run(
                &dependency.configuration,
                dependency.data_run_policy,
                kind,
            )
    }) {
        let coordinate = MavenCoordinate::parse(&dependency.resolved_notation)?;
        if is_api_classifier(&coordinate) {
            continue;
        }
        let index = selected.len();
        selected.push((dependency, coordinate, index));
    }
    let artifacts = selected
        .iter()
        .map(|(dependency, coordinate, index)| {
            (
                ArtifactId::from(format!("run-deobf-dependency-{index}")),
                coordinate.clone(),
                ArtifactPurpose::from(format!("{} runtime dependency", dependency.configuration)),
            )
        })
        .collect::<Vec<_>>();
    let resolved_artifacts = {
        let _span = tracing::debug_span!(
            "resolve_run_deobf_dependencies_resolve_artifacts",
            dependencies = artifacts.len()
        )
        .entered();
        resolver.resolve_artifacts(artifacts)?
    };
    #[cfg(target_os = "linux")]
    if linux_forge_cache::eligible(context.plan) {
        let rows = selected
            .iter()
            .zip(&resolved_artifacts)
            .map(|((_, coordinate, _), artifact)| (artifact, coordinate))
            .collect::<Vec<_>>();
        return Ok((linux_forge_cache::remaps(context, &rows, true)?, Vec::new()));
    }
    #[cfg(windows)]
    let admitted_hash = remap_authority.as_ref().map(forge_preparation_cache::ForgePreparationInputs::mapping_hash).transpose()?;
    #[cfg(not(windows))]
    let admitted_hash = None;
    let mapping_hash = match admitted_hash {
        Some(hash) => hash,
        None => ContentHash::from_path(&mapping_path, ContentHashAlgorithm::Blake3)?,
    };
    let mut output = Vec::new();
    let mut held_remaps = Vec::new();
    for ((_, coordinate, _), artifact) in selected.into_iter().zip(resolved_artifacts) {
        let _span = tracing::debug_span!(
            "resolve_run_deobf_dependency_output",
            coordinate = %coordinate,
            artifact = %artifact.cache_path.display()
        )
        .entered();
        context.assert_allowed_input(&artifact.cache_path)?;
        let artifact_hash = resolved_artifact_hash(&artifact)?;
        let remapped = remapped_dependency_output_path(
            &dependency_output,
            &artifact_hash,
            &mapping_hash,
            &coordinate,
        );
        #[cfg(windows)]
        if let Some(owner) = &remap_authority
            && let Some(held) = dependency_remap_cache::hold_for_runtime(
                context,
                &artifact.cache_path,
                &coordinate.to_string(),
                artifact_hash,
                owner.fingerprint(),
                MissingSeal::VerifyAndPublish,
            )?
        {
            context.assert_allowed_input(held.path())?;
            output.push(held.path().to_path_buf());
            held_remaps.push(held);
            continue;
        }
        if !remapped.is_file() {
            eyre::bail!(
                "{} requires remapped dependency jar {}. Run jar build first.",
                kind.command_name(),
                remapped.display()
            );
        }
        context.assert_allowed_input(&remapped)?;
        output.push(remapped);
    }
    #[cfg(windows)]
    if let Some(owner) = &remap_authority {
        owner.recheck(context)?;
    }
    Ok((output, held_remaps))
}

fn resolve_neogradle_run_dependencies(
    context: &ExecutionContext<'_>,
    kind: RunKind,
    options: &RunOptions,
) -> eyre::Result<(Vec<PathBuf>, Vec<PathBuf>)> {
    use toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3;
    let include_libraries = should_include_plain_run_dependencies(kind, options);
    let include_mods = should_include_project_run_dependencies(kind, options);
    let _span =
        tracing::debug_span!("resolve_neogradle_run_dependencies", kind = %kind.command_name())
            .entered();
    let dependency_output = context.plan.cache_dir.join("dependencies");
    let mut libraries = Vec::new();
    let mut mods = Vec::new();
    for dependency in context.plan.dependencies.iter().filter(|dependency| {
        (include_mods || dependency.artifact_treatment != ArtifactTreatmentV3::LoaderManagedMod)
            && dependency_selected_for_run(
                &dependency.configuration,
                dependency.data_run_policy,
                kind,
            )
    }) {
        let Ok(coordinate) = MavenCoordinate::parse(&dependency.resolved_notation) else {
            continue;
        };
        if is_api_classifier(&coordinate) {
            continue;
        }
        let _span = tracing::debug_span!(
            "resolve_neogradle_run_dependency_output",
            coordinate = %coordinate,
            configuration = %dependency.configuration
        )
        .entered();
        let copied = copied_neogradle_dependency_output_path(
            &dependency_output,
            &dependency.configuration,
            &coordinate,
        );
        if !copied.is_file() {
            eyre::bail!(
                "{} requires copied NeoGradle dependency jar {}. Run jar build first.",
                kind.command_name(),
                copied.display()
            );
        }
        context.assert_allowed_input(&copied)?;
        // Older release locks describe how Gradle handled the dependency at
        // compile time. NeoForge discovers mod descriptors on its userdev path.
        let is_mod = dependency.artifact_treatment == ArtifactTreatmentV3::LoaderManagedMod
            || neogradle_has_mod_descriptor(&copied)?;
        if is_mod {
            if include_mods {
                mods.push(copied);
            }
        } else if include_libraries {
            libraries.push(copied);
        }
    }

    Ok((libraries, mods))
}

fn neogradle_has_mod_descriptor(path: &Path) -> eyre::Result<bool> {
    let archive = ZipArchive::new(File::open(path)?)
        .wrap_err_with(|| format!("reading NeoForge runtime dependency {}", path.display()))?;
    Ok(["META-INF/neoforge.mods.toml", "META-INF/mods.toml"]
        .iter()
        .any(|descriptor| archive.index_for_name(descriptor).is_some()))
}

fn run_dependency_configurations(kind: RunKind) -> &'static [&'static str] {
    match kind {
        RunKind::Data => &["jarJar"],
        RunKind::Test => &[
            "implementation",
            "compileOnly",
            "runtimeOnly",
            "testImplementation",
            "testCompileOnly",
            "testRuntimeOnly",
            "transitiveRuntime",
        ],
        RunKind::Client
        | RunKind::ClientSmoke
        | RunKind::ClientPuppet
        | RunKind::GameTestPreview
        | RunKind::Server
        | RunKind::GameTestServer => &[
            "implementation",
            "jarJar",
            "runtimeOnly",
            "gametestImplementation",
            "gametestRuntimeOnly",
            "transitiveRuntime",
        ],
    }
}

fn write_classpath_file(path: &Path, classpath: &[PathBuf]) -> eyre::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let lines = classpath
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>();
    fs::write(path, format!("{}\n", lines.join("\n")))
        .wrap_err_with(|| format!("Failed to write {}", path.display()))
}

fn run_source_roots(
    context: &ExecutionContext<'_>,
    session: &RuntimeSession,
) -> eyre::Result<String> {
    let mod_id = required_property(&context.plan.properties, "mod_id")?;
    #[cfg(windows)]
    if let Some(roots) = session.shared_roots() {
        return Ok(roots
            .iter()
            .map(|root| format!("{mod_id}%%{}", root.display()))
            .collect::<Vec<_>>()
            .join(";"));
    }
    Ok(format!(
        "{mod_id}%%{}",
        session.receipt.mod_root().display()
    ))
}

fn dependency_selected_for_run(
    configuration: &str,
    data_run_policy: toolchain_lockfile_schema::version::v3::DataRunPolicyV3,
    kind: RunKind,
) -> bool {
    if matches!(kind, RunKind::Data) {
        return data_run_policy == toolchain_lockfile_schema::version::v3::DataRunPolicyV3::Include
            && matches!(
                configuration,
                "implementation" | "compileOnly" | "runtimeOnly" | "jarJar"
            );
    }
    run_dependency_configurations(kind).contains(&configuration)
}

// Launch-only inputs live beside the session, never in mutable compile staging.
fn retain_launch_preparation_lock(
    context: &ExecutionContext<'_>,
    lock: &mut Option<ArtifactLock>,
) -> eyre::Result<()> {
    let path = build_cache_lock_path(context.plan);
    if let Some(held) = lock {
        eyre::ensure!(
            held.path() == path,
            "launch preparation holds the wrong producer lock"
        );
    } else {
        *lock = Some(ArtifactLock::acquire_with_cancellation(
            path,
            "prepare immutable runtime inputs",
            context.cancellation_token.clone(),
        )?);
    }
    Ok(())
}

fn release_launch_preparation_lock(
    kind: RunKind,
    options: &RunOptions,
    lock: &mut Option<ArtifactLock>,
) {
    if releases_build_cache_lock_before_launch(kind, options) {
        drop(lock.take());
        tracing::info!(
            kind = kind.command_name(),
            "released producer lock after capturing owned launch inputs"
        );
    }
}

fn checked_launch_input(path: &Path) -> eyre::Result<PathBuf> {
    let parent = path
        .parent()
        .ok_or_else(|| eyre::eyre!("launch input has no parent"))?;
    source_projection::checked_path::checked_directory(parent)?;
    let metadata = fs::symlink_metadata(path)?;
    eyre::ensure!(
        !source_projection::checked_path::is_reparse(&metadata)
            && (metadata.is_dir() || metadata.is_file()),
        "launch input is a link or nonregular path"
    );
    Ok(dunce::canonicalize(path)?)
}

fn capture_mutable_launch_input(
    context: &ExecutionContext<'_>,
    session: &Path,
    source: &Path,
    captured: &mut BTreeMap<PathBuf, PathBuf>,
    force: bool,
    budget: &mut (usize, u64),
) -> eyre::Result<PathBuf> {
    context.bail_if_cancelled()?;
    context.assert_allowed_input(source)?;
    let source = checked_launch_input(source)?;
    let cache = dunce::canonicalize(&context.plan.cache_dir)?;
    if !force && super::build_snapshot_receipt::checked_descendant(&cache, &source).is_err() {
        let pinned_file_roots = [
            &context.plan.maven_cache_dir,
            &context.plan.minecraft_libraries_dir,
            &context.plan.minecraft_version_cache_dir,
        ];
        let shared_data_root = context
            .plan
            .derived_cache_root
            .as_deref()
            .or_else(|| context.plan.common_cache_dir.parent());
        let mut shared_runtime_roots = vec![
            context.plan.common_cache_dir.join("forge-runtime"),
            context.plan.common_cache_dir.join("neoforge-runtime"),
            context.plan.common_cache_dir.join("local-dependencies-v1"),
        ];
        if let Some(root) = shared_data_root {
            shared_runtime_roots.push(root.join("forge-preparation-v1"));
            shared_runtime_roots.push(root.join("nfrt"));
            shared_runtime_roots.push(root.join("local-dependencies-v1"));
        }
        let shared = (source.is_file()
            && pinned_file_roots.iter().any(|root| {
                dunce::canonicalize(root).is_ok_and(|root| {
                    super::build_snapshot_receipt::checked_descendant(&root, &source).is_ok()
                })
            }))
            || ((source.is_file() || source.is_dir())
                && shared_runtime_roots.iter().any(|root| {
                    dunce::canonicalize(root).is_ok_and(|root| {
                        super::build_snapshot_receipt::checked_descendant(&root, &source).is_ok()
                    })
                }));
        eyre::ensure!(
            shared,
            "launch input outside owned staging or pinned artifact caches: {}",
            source.display()
        );
        return Ok(source);
    }
    eyre::ensure!(
        !super::build_snapshot_receipt::same_path_spelling(&source, &cache),
        "cannot capture the entire producer cache as a launch input"
    );
    if let Some(existing) = captured.get(&source) {
        return Ok(existing.clone());
    }
    eyre::ensure!(captured.len() < 4096, "launch input count exceeds limit");
    let name = source
        .file_name()
        .ok_or_else(|| eyre::eyre!("launch input has no filename"))?;
    let owner = session
        .join("launch-inputs")
        .join(captured.len().to_string());
    super::build_snapshot_receipt::ensure_owned_directory(session, &owner)?;
    let target = owner.join(name);
    if source.is_dir() {
        capture_launch_directory(context, session, &source, &target, budget)?;
    } else {
        copy_launch_file(context, &source, &target, budget)?;
    }
    captured.insert(source, target.clone());
    Ok(target)
}

fn capture_launch_directory(
    context: &ExecutionContext<'_>,
    session: &Path,
    source: &Path,
    target: &Path,
    budget: &mut (usize, u64),
) -> eyre::Result<()> {
    super::build_snapshot_receipt::ensure_owned_directory(session, target)?;
    let mut entries = 0;
    for entry in walkdir::WalkDir::new(source)
        .min_depth(1)
        .max_depth(129)
        .follow_links(false)
    {
        context.bail_if_cancelled()?;
        let entry = entry?;
        entries += 1;
        eyre::ensure!(
            entries <= 100_000 && entry.depth() <= 128,
            "launch directory exceeds entry/depth limit"
        );
        let input = checked_launch_input(entry.path())?;
        let relative = super::build_snapshot_receipt::checked_descendant(source, &input)
            .wrap_err("launch directory entry escaped its owner")?;
        let output = target.join(relative);
        if input.is_dir() {
            budget.0 += 1;
            eyre::ensure!(budget.0 <= 100_000, "launch entry count exceeds limit");
            super::build_snapshot_receipt::ensure_owned_directory(session, &output)?;
        } else {
            let parent = output
                .parent()
                .ok_or_else(|| eyre::eyre!("launch output has no parent"))?;
            super::build_snapshot_receipt::ensure_owned_directory(session, parent)?;
            copy_launch_file(context, &input, &output, budget)?;
        }
    }
    Ok(())
}

fn open_launch_input(source: &Path) -> eyre::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        options.custom_flags(0x0020_0000);
    };
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(0o400_000);
    };
    let file = options.open(source)?;
    let metadata = file.metadata()?;
    eyre::ensure!(
        metadata.is_file() && !source_projection::checked_path::is_reparse(&metadata),
        "launch input is not a regular non-reparse file"
    );
    Ok(file)
}

fn copy_launch_file(
    context: &ExecutionContext<'_>,
    source: &Path,
    target: &Path,
    budget: &mut (usize, u64),
) -> eyre::Result<()> {
    let mut input = open_launch_input(source)?;
    let before = input.metadata()?;
    let identity = file_identity::file_identity(&input)?;
    eyre::ensure!(
        before.len() <= 1024 * 1024 * 1024,
        "launch file exceeds byte limit"
    );
    budget.0 += 1;
    budget.1 = budget
        .1
        .checked_add(before.len())
        .ok_or_else(|| eyre::eyre!("launch byte count overflow"))?;
    eyre::ensure!(
        budget.0 <= 100_000 && budget.1 <= 8 * 1024 * 1024 * 1024,
        "launch inputs exceed file/byte limit"
    );
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        use std::os::unix::fs::PermissionsExt as _;
        options.mode(before.permissions().mode() & 0o777);
    };
    let mut output = options.open(target)?;
    let copied = io::copy(
        &mut Read::by_ref(&mut input).take(before.len() + 1),
        &mut output,
    )?;
    eyre::ensure!(
        copied == before.len(),
        "launch input changed during bounded copy"
    );
    output.flush()?;
    input.rewind()?;
    output.rewind()?;
    compare_launch_copy(context, &mut input, &mut output, before.len())?;
    let after = input.metadata()?;
    eyre::ensure!(
        before.len() == after.len() && before.modified()? == after.modified()?,
        "launch input changed during capture"
    );
    eyre::ensure!(
        file_identity::file_identity(&open_launch_input(&checked_launch_input(source)?)?)?
            == identity,
        "launch input path was replaced during capture"
    );
    Ok(())
}

fn compare_launch_copy(
    context: &ExecutionContext<'_>,
    input: &mut File,
    output: &mut File,
    expected: u64,
) -> eyre::Result<()> {
    // Direct bytes verify a final pair; no additional digest is computed for equality.
    let mut first = vec![0_u8; 65_536].into_boxed_slice();
    let mut second = vec![0_u8; 65_536].into_boxed_slice();
    let mut remaining = expected;
    while remaining != 0 {
        context.bail_if_cancelled()?;
        let count = usize::try_from(remaining.min(65_536))?;
        input.read_exact(&mut first[..count])?;
        output.read_exact(&mut second[..count])?;
        eyre::ensure!(
            first[..count] == second[..count],
            "launch input changed while verifying copy"
        );
        remaining -= u64::try_from(count)?;
    }
    eyre::ensure!(
        input.read(&mut first[..1])? == 0 && output.read(&mut second[..1])? == 0,
        "launch input grew during capture"
    );
    Ok(())
}

fn launch_path_text(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

// These are textual representations of one admitted path, not filesystem aliases.
fn launch_path_spellings(path: &Path) -> Vec<String> {
    let text = launch_path_text(path);
    let mut spellings = vec![text.clone()];
    #[cfg(windows)]
    {
        use std::path::Component;
        use std::path::Prefix;
        if let Some(Component::Prefix(prefix)) = path.components().next() {
            match prefix.kind() {
                Prefix::Disk(_) => spellings.push(format!("//?/{text}")),
                Prefix::VerbatimDisk(_) => {
                    if let Some(normal) = text.strip_prefix("//?/") {
                        spellings.push(normal.to_owned());
                    }
                }
                Prefix::UNC(_, _) => spellings.push(format!("//?/UNC/{}", &text[2..])),
                Prefix::VerbatimUNC(_, _) => {
                    if let Some(normal) = text.strip_prefix("//?/UNC/") {
                        spellings.push(format!("//{normal}"));
                    }
                }
                _ => {}
            }
        }
    }
    spellings.sort_by_key(|spelling| Reverse(spelling.len()));
    spellings.dedup();
    spellings
}

fn launch_authority_matches(source: &Path, matched: &str) -> bool {
    #[cfg(windows)]
    {
        use std::path::Component;
        use std::path::Prefix;
        if let Some(Component::Prefix(prefix)) = source.components().next()
            && let Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) = prefix.kind()
        {
            let candidate = PathBuf::from(matched.replace('/', "\\"));
            return match candidate.components().next() {
                Some(Component::Prefix(prefix)) => match prefix.kind() {
                    Prefix::UNC(actual_server, actual_share)
                    | Prefix::VerbatimUNC(actual_server, actual_share) => {
                        server == actual_server && share == actual_share
                    }
                    _ => false,
                },
                _ => false,
            };
        }
    }
    let _ = (source, matched);
    true
}

fn rewrite_captured_launch_value(value: &str, captured: &BTreeMap<PathBuf, PathBuf>) -> String {
    let mut pairs = captured.iter().collect::<Vec<_>>();
    pairs.sort_by_key(|(source, _)| Reverse(source.as_os_str().len()));
    pairs
        .into_iter()
        .fold(value.to_owned(), |value, (source, target)| {
            replace_launch_path(&value, source, target)
        })
}

fn launch_path_delimiter(character: char) -> bool {
    character.is_whitespace() || ";:,!=\"'[]".contains(character)
}

fn launch_path_matches(
    value: &str,
    source: &Path,
    descendants: bool,
    leading_delimiter: bool,
) -> Vec<(usize, usize)> {
    let portable = value.replace('\\', "/");
    let searchable = if cfg!(windows) {
        portable.to_ascii_lowercase()
    } else {
        portable
    };
    let mut matches = Vec::new();
    for spelling in launch_path_spellings(source) {
        let needle = if cfg!(windows) {
            spelling.to_ascii_lowercase()
        } else {
            spelling
        };
        for (start, _) in searchable.match_indices(&needle) {
            let end = start + needle.len();
            let before = value[..start].chars().next_back();
            let after = value[end..].chars().next();
            if (!leading_delimiter || before.is_none_or(launch_path_delimiter))
                && (after.is_none_or(launch_path_delimiter)
                    || (descendants
                        && after.is_some_and(|character| matches!(character, '/' | '\\'))))
            {
                matches.push((start, end));
            }
        }
    }
    matches.sort_unstable_by_key(|(start, end)| (*start, Reverse(*end)));
    matches.dedup();
    matches
}

fn replace_launch_path(value: &str, source: &Path, target: &Path) -> String {
    let mut output = String::with_capacity(value.len());
    let mut consumed = 0;
    for (start, end) in launch_path_matches(value, source, source.is_dir(), true) {
        if start < consumed || !launch_authority_matches(source, &value[start..end]) {
            continue;
        }
        output.push_str(&value[consumed..start]);
        output.push_str(&target.to_string_lossy());
        consumed = end;
    }
    output.push_str(&value[consumed..]);
    output
}

fn matches_exempt_launch_root(value: &str, start: usize, exempt_roots: &[PathBuf]) -> bool {
    if exempt_roots.is_empty() {
        return false;
    }
    let before_ok = value[..start]
        .chars()
        .next_back()
        .is_none_or(launch_path_delimiter)
        || value[..start].ends_with("%%");
    if !before_ok {
        return false;
    }
    let portable = value[start..].replace('\\', "/");
    let searchable = if cfg!(windows) {
        portable.to_ascii_lowercase()
    } else {
        portable
    };
    for root in exempt_roots {
        for spelling in launch_path_spellings(root) {
            let needle = if cfg!(windows) {
                spelling.to_ascii_lowercase()
            } else {
                spelling
            };
            if searchable.starts_with(&needle) {
                let end = start + needle.len();
                let after_ok = value[end..].chars().next().is_none_or(launch_path_delimiter);
                if after_ok && launch_authority_matches(root, &value[start..end]) {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(all(test, windows))]
fn cache_path_in_launch_value(value: &str, cache: &Path) -> eyre::Result<Option<PathBuf>> {
    cache_path_in_launch_value_with_exemptions(value, cache, &[])
}

fn cache_path_in_launch_value_with_exemptions(
    value: &str,
    cache: &Path,
    exempt_roots: &[PathBuf],
) -> eyre::Result<Option<PathBuf>> {
    eyre::ensure!(
        value.len() <= 1024 * 1024,
        "launch argument/environment value exceeds limit"
    );
    let Some((start, root_end)) = launch_path_matches(value, cache, true, false)
        .into_iter()
        .find(|(start, _)| !matches_exempt_launch_root(value, *start, exempt_roots))
    else {
        return Ok(None);
    };
    eyre::ensure!(
        value[..start]
            .chars()
            .next_back()
            .is_none_or(launch_path_delimiter),
        "mutable launch cache path has unsupported token boundary"
    );
    eyre::ensure!(
        launch_authority_matches(cache, &value[start..root_end]),
        "mutable launch cache authority spelling differs from owner"
    );
    let portable = value.replace('\\', "/");
    let tail = &portable[start..];
    let mut ends = tail
        .char_indices()
        .filter_map(|(offset, character)| {
            (offset >= root_end - start
                && (character.is_whitespace() || ";:,!=\"'".contains(character)))
            .then_some(offset)
        })
        .collect::<Vec<_>>();
    ends.push(tail.len());
    for end in ends.into_iter().rev() {
        let spelling = &tail[..end];
        let path = if cfg!(windows) {
            PathBuf::from(spelling.replace('/', "\\"))
        } else {
            PathBuf::from(spelling)
        };
        if path.exists() {
            return Ok(Some(path));
        }
    }
    eyre::bail!("unresolved mutable cache path in launch argument/environment: {value}");
}

#[cfg(all(test, windows))]
fn rewrite_owned_launch_values(
    context: &ExecutionContext<'_>,
    session: &Path,
    args: &mut [String],
    env: &mut BTreeMap<String, String>,
    captured: &mut BTreeMap<PathBuf, PathBuf>,
    budget: &mut (usize, u64),
) -> eyre::Result<()> {
    rewrite_owned_launch_values_with_shared_roots(context, session, args, env, captured, budget, &[])
}

fn rewrite_owned_launch_values_with_shared_roots(
    context: &ExecutionContext<'_>,
    session: &Path,
    args: &mut [String],
    env: &mut BTreeMap<String, String>,
    captured: &mut BTreeMap<PathBuf, PathBuf>,
    budget: &mut (usize, u64),
    held_shared_roots: &[PathBuf],
) -> eyre::Result<()> {
    let cache = dunce::canonicalize(&context.plan.cache_dir)?;
    for value in args.iter_mut().chain(env.values_mut()) {
        *value = rewrite_captured_launch_value(value, captured);
        // Also admit path-valued properties, native-library directories and agents
        // supplied by the loader config, not only the explicit classpath vectors.
        for _ in 0..4096 {
            let Some(input) =
                cache_path_in_launch_value_with_exemptions(value, &cache, held_shared_roots)?
            else {
                break;
            };
            capture_mutable_launch_input(context, session, &input, captured, false, budget)?;
            let rewritten = rewrite_captured_launch_value(value, captured);
            eyre::ensure!(
                rewritten != *value,
                "cannot rewrite mutable launch input spelling"
            );
            *value = rewritten;
        }
        eyre::ensure!(
            cache_path_in_launch_value_with_exemptions(value, &cache, held_shared_roots)?.is_none(),
            "unowned mutable cache input remains in launch argument/environment"
        );
    }
    Ok(())
}

fn runtime_snapshot_roots(
    snapshot: &BuildSnapshotReceipt,
    kind: RunKind,
    run_options: &RunOptions,
) -> Vec<&'static str> {
    let mut roots = vec!["staged-resources", "classes"];
    if !is_solo_client_like_launch(kind, run_options) {
        roots.extend(match kind.optional_source_set() {
            "gametest" => ["gametest/resources", "gametest/classes"],
            "datagen" => ["datagen/resources", "datagen/classes"],
            _ => ["test/resources", "test/classes"],
        });
    }
    roots.retain(|root| snapshot.has_root(root));
    roots
}

fn kind_extra_program_args(plan: &BuildPlan, kind: RunKind) -> eyre::Result<Vec<String>> {
    if !matches!(kind, RunKind::Data) {
        return Ok(Vec::new());
    }
    Ok(vec![
        "--mod".to_string(),
        required_property(&plan.properties, "mod_id")?.to_string(),
        "--all".to_string(),
        "--output".to_string(),
        plan.minecraft_dir
            .join("src")
            .join("generated")
            .join("resources")
            .display()
            .to_string(),
        "--existing".to_string(),
        plan.minecraft_dir
            .join("src")
            .join("main")
            .join("resources")
            .display()
            .to_string(),
    ])
}

fn preview_program_args(kind: RunKind, run_options: &RunOptions) -> Vec<String> {
    if !matches!(kind, RunKind::GameTestPreview) {
        return Vec::new();
    }
    vec![
        "--width".to_string(),
        run_options.preview_width.to_string(),
        "--height".to_string(),
        run_options.preview_height.to_string(),
    ]
}

#[expect(
    clippy::too_many_lines,
    reason = "Asset preparation follows the Minecraft version manifest shape linearly."
)]
#[tracing::instrument(
    level = "info",
    skip_all,
    fields(mc = %context.plan.minecraft_version)
)]
fn prepare_minecraft_assets(context: &ExecutionContext<'_>) -> eyre::Result<MinecraftAssets> {
    context.bail_if_cancelled()?;
    let client = Client::builder()
        .user_agent("sfm-propagate-changes/no-gradle-toolchain")
        .build()
        .wrap_err("Failed to create HTTP client")?;
    let version_json: MinecraftVersionJson = {
        let _span = tracing::debug_span!(
            "prepare_minecraft_assets_read_version_json",
            path = %context.plan.minecraft.version_json.cache_path.display()
        )
        .entered();
        read_json_file(&context.plan.minecraft.version_json.cache_path)?
    };
    let asset_index = version_json
        .asset_index
        .ok_or_else(|| eyre::eyre!("Minecraft version JSON missing assetIndex"))?;
    let MinecraftAssetIndex {
        id: index_id,
        url: index_url,
        sha1: index_sha1,
        size: index_size,
    } = asset_index;
    source_projection::checked_path::validate_relative_path(&index_id)?;
    eyre::ensure!(
        !index_id.contains('/'),
        "Asset index id must be one component"
    );
    let assets_root = context.plan.minecraft_assets_dir.clone();
    let checked_index_name = frozen_asset_index_name(&index_id, &index_sha1)?;
    let index_path = assets_root
        .join("indexes")
        .join(format!("{checked_index_name}.json"));
    let index_json = {
        let _span = tracing::debug_span!(
            "prepare_minecraft_assets_download_index",
            index_id = index_id.as_str(),
            path = %index_path.display()
        )
        .entered();
        acquire_checked_asset_index(
            context.plan.cache_owner.as_deref(),
            &context.cancellation_token,
            &client,
            &index_url,
            &index_path,
            &index_sha1,
            index_size,
            || context.plan.recheck_named_inputs(),
        )?
    };
    context.bail_if_cancelled()?;
    context.assert_allowed_input(&index_path)?;
    let objects = index_json.objects;
    let total_assets = objects.len();
    let assets = {
        let _span = tracing::debug_span!(
            "prepare_minecraft_assets_collect_unique",
            total = total_assets
        )
        .entered();
        minecraft_asset_downloads(&assets_root, &objects)?
    };
    let unique_assets = assets.len();
    let stats = {
        let _span = tracing::debug_span!(
            "prepare_minecraft_assets_download_objects",
            unique_assets,
            workers = rayon::current_num_threads()
        )
        .entered();
        let checked = AtomicUsize::new(0);
        let downloaded = AtomicUsize::new(0);
        let stats = assets
            .par_iter()
            .map(|asset| {
                let asset_downloaded = prepare_minecraft_asset(context, &client, asset)?;
                let checked = checked.fetch_add(1, AtomicOrdering::Relaxed) + 1;
                if asset_downloaded {
                    let downloaded = downloaded.fetch_add(1, AtomicOrdering::Relaxed) + 1;
                    if downloaded.is_multiple_of(100) {
                        tracing::info!(
                            "Downloaded {downloaded} missing Minecraft assets ({checked}/{unique_assets})"
                        );
                    }
                }
                Ok(MinecraftAssetPrepareStats {
                    checked: 1,
                    downloaded: usize::from(asset_downloaded),
                })
            })
            .collect::<Vec<eyre::Result<_>>>()
            .into_iter()
            .collect::<eyre::Result<Vec<_>>>()?;
        stats
            .into_iter()
            .fold(MinecraftAssetPrepareStats::default(), |mut total, stats| {
                total.checked += stats.checked;
                total.downloaded += stats.downloaded;
                total
            })
    };
    let downloaded = stats.downloaded;
    if downloaded > 0 {
        tracing::info!(
            "Downloaded {downloaded} Minecraft assets into {}",
            assets_root.display()
        );
    }
    tracing::info!(
        asset_index = index_id.as_str(),
        checked = stats.checked,
        downloaded,
        total = total_assets,
        unique_assets,
        workers = rayon::current_num_threads(),
        assets_root = %assets_root.display(),
        "minecraft_assets_prepared"
    );

    Ok(MinecraftAssets {
        root: assets_root,
        index_id: checked_index_name,
    })
}

const MAX_MINECRAFT_ASSET_INDEX_BYTES: u64 = 16 * 1024 * 1024;

#[expect(
    clippy::too_many_arguments,
    reason = "The selected cache, cancellation, and exact parent pin also apply to the missing-only acquisition."
)]
fn acquire_checked_asset_index(
    cache_owner: Option<&native_cache_root::NativeCacheRoot>,
    cancellation: &CancellationToken,
    client: &Client,
    url: &str,
    path: &Path,
    expected: &ContentHash,
    size: u64,
    before_missing_effect: impl Fn() -> eyre::Result<()>,
) -> eyre::Result<MinecraftAssetIndexJson> {
    eyre::ensure!(
        expected.algorithm == ContentHashAlgorithm::Sha1,
        "Minecraft asset index requires a SHA-1 parent pin"
    );
    eyre::ensure!(
        size <= MAX_MINECRAFT_ASSET_INDEX_BYTES,
        "Minecraft asset index exceeds bounded byte limit"
    );
    let raw = acquire_named_frozen_download(
        cache_owner,
        cancellation,
        client,
        url,
        path,
        expected,
        MAX_MINECRAFT_ASSET_INDEX_BYTES,
        Some(size),
        before_missing_effect,
    )?;
    Ok(facet_json::from_slice(&raw)?)
}

#[cfg(test)]
mod asset_index_cache_tests {
    use super::*;

    #[test]
    fn changed_index_bytes_get_distinct_launch_names_and_shared_cache_paths() -> eyre::Result<()> {
        let before = ContentHash::from_bytes(b"before", ContentHashAlgorithm::Sha1);
        let after = ContentHash::from_bytes(b"after", ContentHashAlgorithm::Sha1);
        let old_name = frozen_asset_index_name("30", &before)?;
        let new_name = frozen_asset_index_name("30", &after)?;
        assert_ne!(old_name, new_name);
        assert!(old_name.starts_with("30-"));
        assert!(new_name.starts_with("30-"));
        assert!(frozen_asset_index_name("../30", &after).is_err());
        assert!(
            frozen_asset_index_name(
                "30",
                &ContentHash::from_bytes(b"after", ContentHashAlgorithm::Blake3)
            )
            .is_err()
        );
        let old_path = frozen_version_metadata_path(
            Path::new("minecraft"),
            "26.1.2",
            "https://piston-meta.mojang.com/v1/packages/1111111111111111111111111111111111111111/26.1.2.json",
        )?;
        let new_path = frozen_version_metadata_path(
            Path::new("minecraft"),
            "26.1.2",
            "https://piston-meta.mojang.com/v1/packages/2222222222222222222222222222222222222222/26.1.2.json",
        )?;
        assert_ne!(old_path, new_path);
        assert_eq!(old_path.parent(), new_path.parent());
        assert!(
            frozen_version_metadata_path(
                Path::new("minecraft"),
                "26.1.2",
                "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json"
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn asset_index_cache_requires_parent_hash_and_size_on_every_hit() -> eyre::Result<()> {
        let fixture = tempfile::tempdir()?;
        let path = fixture.path().join("indexes/fixture.json");
        fs::create_dir_all(path.parent().expect("index has a parent"))?;
        let raw = b"{\"objects\":{}}";
        let expected = ContentHash::from_bytes(raw, ContentHashAlgorithm::Sha1);
        let metadata = format!(
            "{{\"id\":\"fixture\",\"url\":\"http://127.0.0.1:1/no-download\",\"sha1\":\"{}\",\"size\":{}}}",
            expected.hex(),
            raw.len()
        );
        let index: MinecraftAssetIndex = facet_json::from_str(&metadata)?;
        assert!(
            facet_json::from_str::<MinecraftAssetIndex>(
                "{\"id\":\"fixture\",\"url\":\"http://127.0.0.1:1/no-download\"}"
            )
            .is_err()
        );
        fs::write(&path, raw)?;
        let client = Client::builder().no_proxy().build()?;
        let cancel = CancellationToken::new();
        let parsed = acquire_checked_asset_index(
            None,
            &cancel,
            &client,
            &index.url,
            &path,
            &index.sha1,
            index.size,
            || { eyre::bail!("valid cache hit unexpectedly attempted a download"); },
        )?;
        assert!(parsed.objects.is_empty());
        let wrong_algorithm = ContentHash::from_bytes(raw, ContentHashAlgorithm::Blake3);
        assert!(
            acquire_checked_asset_index(
                None,
                &cancel,
                &client,
                &index.url,
                &path,
                &wrong_algorithm,
                index.size,
                || Ok(()),
            )
            .is_err()
        );
        assert!(
            acquire_checked_asset_index(
                None,
                &cancel,
                &client,
                &index.url,
                &path,
                &index.sha1,
                index.size + 1,
                || { eyre::bail!("size mismatch unexpectedly attempted a download"); },
            )
            .is_err()
        );
        let same_size_damage = b"{\"objects\":[]}";
        assert_eq!(same_size_damage.len(), raw.len());
        fs::write(&path, same_size_damage)?;
        let damaged = fs::read(&path)?;
        assert!(
            acquire_checked_asset_index(
                None,
                &cancel,
                &client,
                &index.url,
                &path,
                &index.sha1,
                index.size,
                || { eyre::bail!("corrupt cache unexpectedly attempted a download"); },
            )
            .is_err()
        );
        assert_eq!(fs::read(&path)?, damaged);
        fs::remove_file(&path)?;
        let interrupted = acquire_checked_asset_index(
            None,
            &cancel,
            &client,
            &index.url,
            &path,
            &index.sha1,
            index.size,
            || { eyre::bail!("simulated interruption before download"); },
        )
        .expect_err("missing index must not be admitted");
        assert!(interrupted.to_string().contains("simulated interruption"));
        assert!(!path.exists());
        let partial = &raw[..raw.len() - 1];
        fs::write(&path, partial)?;
        let partial_error = acquire_checked_asset_index(
            None,
            &cancel,
            &client,
            &index.url,
            &path,
            &index.sha1,
            index.size,
            || { eyre::bail!("partial index requires a verified download"); },
        )
        .expect_err("partial index must not be admitted");
        assert!(
            partial_error
                .to_string()
                .contains("named frozen cache size mismatch")
        );
        assert_eq!(fs::read(&path)?, partial);
        assert!(
            acquire_checked_asset_index(
                None,
                &cancel,
                &client,
                &index.url,
                &path,
                &index.sha1,
                MAX_MINECRAFT_ASSET_INDEX_BYTES + 1,
                || Ok(()),
            )
            .is_err()
        );
        Ok(())
    }
}

#[derive(Debug)]
struct MinecraftAssetDownload {
    hash: ContentHash,
    path: PathBuf,
    url: String,
}

#[derive(Debug, Default)]
struct MinecraftAssetPrepareStats {
    checked: usize,
    downloaded: usize,
}

fn minecraft_asset_downloads(
    assets_root: &Path,
    objects: &BTreeMap<String, MinecraftAssetObject>,
) -> eyre::Result<Vec<MinecraftAssetDownload>> {
    let mut assets = BTreeMap::new();
    for object in objects.values() {
        let hash = object.hash;
        let hash_hex = hash.hex();
        let prefix = hash_hex
            .get(..2)
            .ok_or_else(|| eyre::eyre!("Minecraft asset hash is too short: {hash}"))?;
        let key = hash.to_string();
        if assets.contains_key(&key) {
            continue;
        }
        assets.insert(
            key,
            MinecraftAssetDownload {
                hash,
                path: assets_root.join("objects").join(prefix).join(&hash_hex),
                url: format!("https://resources.download.minecraft.net/{prefix}/{hash_hex}"),
            },
        );
    }
    Ok(assets.into_values().collect())
}

fn prepare_minecraft_asset(
    context: &ExecutionContext<'_>,
    client: &Client,
    asset: &MinecraftAssetDownload,
) -> eyre::Result<bool> {
    let _span = tracing::debug_span!(
        "prepare_minecraft_asset",
        hash = %asset.hash,
        path = %asset.path.display()
    )
    .entered();
    context.bail_if_cancelled()?;
    if existing_file_matches_hash(&asset.path, &asset.hash)? {
        context.assert_allowed_input(&asset.path)?;
        return Ok(false);
    }
    download_to_path_overwrite_with_expected_hash(
        context.plan.cache_owner.as_deref(),
        &context.cancellation_token,
        client,
        &asset.url,
        &asset.path,
        true,
        &asset.hash,
    )?;
    context.assert_allowed_input(&asset.path)?;
    Ok(true)
}

#[derive(Debug)]
struct ExecutionContext<'a> {
    plan: &'a BuildPlan,
    forbidden_input_roots: Vec<PathBuf>,
    cancellation_token: CancellationToken,
    minecraft_libraries_cache: Mutex<Option<Vec<PathBuf>>>,
    #[cfg(windows)]
    held_forge_dev_jar_path: Mutex<Option<PathBuf>>,
    #[cfg(windows)]
    held_shared_preparation: Mutex<Vec<(String, String, PathBuf)>>,
    // One held, exact SDK image per execution context. Every Forge input
    // authority shares its file handles and independently rechecks membership.
    #[cfg(any(windows, target_os = "linux"))]
    forge_sdk_image: Mutex<Option<Arc<super::local_dependency_image::LocalDependencyImage>>>,
    #[cfg(target_os = "linux")]
    linux_forge: Mutex<linux_forge_cache::State>,
    // Exact deobfuscated classpath selected for this build. Its shared leaves
    // are held by execute_project_build through compile and package.
    selected_dependency_remaps: Mutex<Option<Vec<PathBuf>>>,
    // Borrowed only inside the owned NeoForm session's consumer callback.
    held_neoform_compile_jar: Option<&'a Path>,
    // Immutable image profile hit; writable javac caches are not authority.
    immutable_neoform_profile: bool,
    // Require locally recorded input/output integrity before javac reuse.
    verify_compilation_outputs: bool,
    compiler_image_identity: Option<String>,
    #[cfg(target_os = "linux")]
    held_linux_prepared: Option<&'a super::nfrt_launch_contract::PreparedNfrtInvocationInput>,
    #[cfg(target_os = "linux")]
    held_linux_dependencies: Option<&'a super::local_dependency_cache::linux::LocalDependencyCache>,
    #[cfg(any(windows, target_os = "linux"))]
    compiler_image: Option<&'a super::local_dependency_image::LocalDependencyImage>,
}

#[cfg(test)]
mod junit_container_failure_regression {
    use super::JunitExecutionReport;
    use super::JunitSummary;
    #[test]
    fn failed_class_setup_cannot_be_reported_as_success_without_failed_methods() {
        let report = JunitExecutionReport {
            summary: Some(JunitSummary {
                tests_found: 5,
                tests_started: 0,
                containers_found: 3,
                containers_failed: 1,
                ..JunitSummary::default()
            }),
            ..JunitExecutionReport::default()
        };
        assert!(report.has_failed_tests_or_containers());
        assert!(report.summary_message().contains("0 started"));
        assert!(report.summary_message().contains("1 containers failed"));
        let report = JunitExecutionReport {
            summary: Some(JunitSummary {
                tests_found: 5,
                tests_started: 5,
                tests_succeeded: 5,
                containers_found: 3,
                ..JunitSummary::default()
            }),
            ..JunitExecutionReport::default()
        };
        assert!(!report.has_failed_tests_or_containers());
    }
}

/// # Errors
/// Returns an error if the log does not contain exactly one valid `JUnit` summary.
pub fn junit_summary_from_log(log: &str) -> eyre::Result<JunitSummary> {
    let mut result = None;
    for line in log.lines() {
        if let Some(event) = parse_junit_protocol_line(line)
            && let JunitProtocolEvent::Summary(summary) = event?
        {
            eyre::ensure!(result.is_none(), "duplicate JUnit summary refused");
            result = Some(summary);
        }
    }
    result.ok_or_else(|| eyre::eyre!("JUnit summary missing"))
}

#[cfg(test)]
mod junit_persisted_summary_regression {
    use super::JunitProtocolEvent;
    use super::JunitSummary;
    use super::junit_summary_from_log;
    use super::write_junit_event_log_line;
    #[test]
    fn exported_console_retains_unstarted_tests_and_failed_containers() {
        let expected = JunitSummary {
            tests_found: 5,
            tests_started: 0,
            containers_found: 3,
            containers_failed: 1,
            ..JunitSummary::default()
        };
        let mut log = String::new();
        write_junit_event_log_line(&mut log, &JunitProtocolEvent::Summary(expected)).unwrap();
        let actual = junit_summary_from_log(&log).unwrap();
        assert_eq!(actual.tests_found, 5);
        assert_eq!(actual.tests_started, 0);
        assert_eq!(actual.containers_found, 3);
        assert_eq!(actual.containers_failed, 1);
        assert!(junit_summary_from_log(&format!("{log}{log}")).is_err());
    }
}

#[cfg(all(test, windows))]
mod preview_source_prefix_tests {
    use super::game_puppet_preview_relative_source_path;
    use std::path::Path;

    #[test]
    fn mixed_windows_prefix_spellings_preserve_the_same_relative_identity() {
        let relative = Path::new(r"platform\minecraft\sfm-toolchain.lock.json");
        let normal_root = Path::new(r"D:\SFM");
        let verbatim_root = Path::new(r"\\?\D:\SFM");
        let normal_file = normal_root.join(relative);
        let verbatim_file = verbatim_root.join(relative);
        for root in [normal_root, verbatim_root] {
            for file in [&normal_file, &verbatim_file] {
                assert_eq!(
                    game_puppet_preview_relative_source_path(root, file).unwrap(),
                    relative
                );
            }
        }
    }

    #[test]
    fn normalization_keeps_outside_and_relative_source_paths_rejected() {
        let root = Path::new(r"\\?\D:\SFM");
        for file in [
            Path::new(r"D:\Other\sfm-toolchain.lock.json"),
            Path::new("sfm-toolchain.lock.json"),
        ] {
            assert!(game_puppet_preview_relative_source_path(root, file).is_err());
        }
    }
}
