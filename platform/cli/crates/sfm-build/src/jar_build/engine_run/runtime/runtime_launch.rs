use super::super::build_execution::execution_context::ExecutionContext;
use super::super::game_puppet::client_automation_world::clean_client_automation_world;
use super::super::game_puppet::client_automation_world::prepare_client_automation_options;
use super::super::game_puppet::client_automation_world::preview_runtime_owns_capture_options;
use super::super::game_puppet::client_puppet_failure::extract_client_puppet_failure;
use super::super::game_puppet::game_puppet_control_cli::apply_game_puppet_control_cli_property;
use super::super::game_puppet::game_puppet_control_cli::prepare_game_puppet_control_cli;
use super::super::game_puppet::game_puppet_properties::apply_client_automation_timing_properties;
use super::super::game_puppet::game_puppet_properties::apply_client_projection_key_property;
use super::super::game_puppet::game_puppet_properties::apply_client_title_screen_property;
use super::super::game_puppet::game_puppet_properties::apply_game_puppet_filter_property;
use super::super::game_puppet::game_puppet_properties::apply_game_puppet_game_test_property;
use super::super::game_puppet::game_puppet_properties::apply_game_puppet_viewport_selection_property;
use super::super::game_puppet::game_puppet_properties::preview_program_args;
use super::super::game_puppet::game_puppet_results::extract_client_puppet_pass_count;
use super::super::game_puppet::game_puppet_results::validate_game_puppet_completion;
use super::super::game_puppet_preview::publish_preview::publish_game_puppet_preview_artifacts;
use super::super::game_test::game_test_properties::apply_game_test_filter_property;
use super::super::game_test::game_test_properties::game_test_namespace_property;
use super::super::game_test::game_test_results::extract_required_gametest_pass_count;
use super::super::game_test::game_test_results::extract_running_gametest_count;
use super::super::game_test::game_test_world::clean_gametest_server_world;
use super::super::game_test::game_test_world::prepare_gametest_loader_config;
use super::super::junit::junit_runner::execute_junit_tests;
use super::super::minecraft_assets::prepare_assets::prepare_minecraft_assets;
use super::super::process::launch_process::run_launch_command;
use super::forge_run_config::read_forge_run_config;
use super::forge_run_config::run_config_requires_assets;
use super::held_launch_inputs::capture_mutable_launch_input;
use super::held_launch_inputs::release_launch_preparation_lock;
use super::held_launch_inputs::retain_launch_preparation_lock;
use super::launch_path_rewrite::rewrite_owned_launch_values_with_shared_roots;
use super::runtime_classpath::kind_extra_program_args;
use super::runtime_classpath::replace_placeholders;
use super::runtime_classpath::resolve_forge_userdev_modules;
use super::runtime_classpath::resolve_run_classpath;
use super::runtime_classpath::run_lockfile_cache_artifact_paths;
use super::runtime_classpath::run_mcp_mappings;
use super::runtime_classpath::run_source_roots;
use super::runtime_classpath::write_classpath_file;
use super::runtime_dependencies::is_solo_client_like_launch;
use super::runtime_jars::ensure_run_refmap_remapping_file;
use crate::artifact_lock::ArtifactLock;
use crate::cancellation::CancellationToken;
use crate::jar_build::RunKind;
use crate::jar_build::RunOptions;
use crate::jar_build::RunTestOptions;
use crate::jar_build::build_snapshot_receipt::BuildSnapshotReceipt;
use crate::jar_build::build_snapshot_receipt::ensure_owned_directory;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::BuildProjectIdentity;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::dedup_paths_preserve_order;
use crate::jar_build::engine::ensure_projection_client_plan;
use crate::jar_build::engine::escape_argfile_arg;
#[cfg(windows)]
use crate::jar_build::engine::forge_preparation_cache;
use crate::jar_build::engine::join_classpath;
#[cfg(target_os = "linux")]
use crate::jar_build::engine::linux_forge_cache;
use crate::jar_build::engine::required_property;
use crate::jar_build::engine::resolve::Resolver;
use crate::jar_build::engine::run_launch_policy::RunLaunchPolicy;
use crate::jar_build::engine::run_launch_state::RunLaunchState;
use crate::jar_build::engine::write_artifact_lockfile_with_extra_cache_paths;
use crate::jar_build::java_mitigation;
#[cfg(windows)]
use crate::jar_build::runtime_session::OwnedSessionInputs;
use crate::jar_build::runtime_session::RuntimeSession;
use crate::source_projection;
use eyre::Context as _;
use std::collections::BTreeMap;
#[cfg(not(target_os = "linux"))]
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

pub(in crate::jar_build::engine) const fn run_max_launch_attempts(kind: RunKind) -> usize {
    match kind {
        RunKind::GameTestServer => 3,
        _ => 1,
    }
}

#[tracing::instrument(
    target = ENGINE_TRACE_TARGET,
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
pub(in crate::jar_build::engine) fn execute_run(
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
    launch_run_with_context(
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
        true,
    )?;
    Ok(owned_log)
}

pub(in crate::jar_build::engine) fn execute_run_with_context(
    context: &ExecutionContext<'_>,
    snapshot: &BuildSnapshotReceipt,
    kind: RunKind,
    run_options: &RunOptions,
    dry_run: bool,
    state: RunLaunchState<'_>,
) -> eyre::Result<()> {
    launch_run_with_context(context, snapshot, kind, run_options, dry_run, state, false)
}

#[expect(
    clippy::too_many_lines,
    reason = "Run launch orchestration intentionally mirrors Forge userdev config shape."
)]
fn launch_run_with_context(
    context: &ExecutionContext<'_>,
    snapshot: &BuildSnapshotReceipt,
    kind: RunKind,
    run_options: &RunOptions,
    dry_run: bool,
    state: RunLaunchState<'_>,
    projection_plan_checked: bool,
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
    if !projection_plan_checked && plan.identity.is_catalog_owned() {
        ensure_projection_client_plan(plan)?;
    }
    let run_config_started = Instant::now();
    let run_config = read_forge_run_config(context, kind)?;
    tracing::info!(target: ENGINE_TRACE_TARGET,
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
        tracing::info!(target: ENGINE_TRACE_TARGET, kind = kind.command_name(), snapshot = %snapshot.receipt_path().display(),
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
    tracing::info!(target: ENGINE_TRACE_TARGET,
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
        tracing::info!(target: ENGINE_TRACE_TARGET,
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
    ensure_owned_directory(working_dir_owner, &working_dir)?;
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
    tracing::info!(target: ENGINE_TRACE_TARGET,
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
    let held_remap_paths = BTreeSet::<PathBuf>::new();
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
    tracing::info!(target: ENGINE_TRACE_TARGET,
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
    tracing::info!(target: ENGINE_TRACE_TARGET,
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
        tracing::info!(target: ENGINE_TRACE_TARGET,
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
        tracing::info!(target: ENGINE_TRACE_TARGET, port, "client hotswap JDWP enabled");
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
    tracing::info!(target: ENGINE_TRACE_TARGET,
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

    tracing::info!(target: ENGINE_TRACE_TARGET,
        "Launching {} from {}",
        kind.command_name(),
        working_dir.display()
    );
    tracing::info!(target: ENGINE_TRACE_TARGET, "Launch args: {}", argfile.display());
    tracing::info!(target: ENGINE_TRACE_TARGET,
        "MOD_CLASSES={}",
        env.get("MOD_CLASSES").map_or("", String::as_str)
    );
    tracing::info!(target: ENGINE_TRACE_TARGET,
        "Userdev mod jars on launch classpath: {}",
        launch_classpath.userdev_mods.len()
    );
    tracing::info!(target: ENGINE_TRACE_TARGET,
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
                tracing::warn!(target: ENGINE_TRACE_TARGET, %error, "Cannot track owned bounded-run inputs; retaining this session");
                None
            }
        }
    } else {
        None
    };
    #[cfg(windows)]
    tracing::info!(target: ENGINE_TRACE_TARGET,
        phase = "warm_run_owned_capture",
        elapsed_ms = owned_capture_started.elapsed().as_millis(),
        "warm_run_stage"
    );
    let launch_log = run_state_dir.join("console.log");
    *owned_console_log = Some(launch_log.clone());
    if let Some(holds) = build_holds {
        let release_started = Instant::now();
        holds.release_prelaunch_input_owners(context)?;
        tracing::info!(target: ENGINE_TRACE_TARGET,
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
        tracing::info!(target: ENGINE_TRACE_TARGET,
            "Dry run prepared {} launch setup and skipped Minecraft JVM launch.",
            kind.command_name()
        );
        tracing::info!(target: ENGINE_TRACE_TARGET,
            kind = kind.command_name(),
            argfile = %argfile.display(),
            "run_dry_run_skip_launch"
        );
        return Ok(());
    }
    tracing::info!(target: ENGINE_TRACE_TARGET,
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
            tracing::info!(target: ENGINE_TRACE_TARGET, "Game-test server attempt {attempt}/{max_launch_attempts}");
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
        tracing::info!(target: ENGINE_TRACE_TARGET,
            "{} attempt {attempt}/{max_launch_attempts} exited with {}; retrying. See {}",
            kind.command_name(),
            attempt_output.status,
            launch_log.display()
        );
    }
    tracing::info!(target: ENGINE_TRACE_TARGET,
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
        tracing::info!(target: ENGINE_TRACE_TARGET, "Validated {pass_count} required game tests passed.");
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
        tracing::info!(target: ENGINE_TRACE_TARGET, "Validated client reached the title screen.");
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
        tracing::info!(target: ENGINE_TRACE_TARGET, "Validated client puppet completed {pass_count} required game tests.");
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
        tracing::info!(target: ENGINE_TRACE_TARGET,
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
                Ok((files, bytes)) => tracing::info!(target: ENGINE_TRACE_TARGET,
                    files,
                    bytes,
                    "Retired private immutable inputs from completed bounded session"
                ),
                Err(error) => tracing::warn!(target: ENGINE_TRACE_TARGET, %error,
                    "Bounded run completed; private input retirement was incomplete or skipped"),
            },
            Err(error) => tracing::warn!(target: ENGINE_TRACE_TARGET, %error,
                "Bounded run completed; session receipt could not close before retirement; retaining inputs"),
        }
    }
    tracing::info!(target: ENGINE_TRACE_TARGET,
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
