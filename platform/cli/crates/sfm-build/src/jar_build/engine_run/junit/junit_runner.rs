use super::super::build_execution::execution_context::ExecutionContext;
use super::super::process::capture_process::run_command_capture_output;
use super::super::runtime::runtime_classpath::write_classpath_file;
use super::super::runtime::runtime_jars::ensure_client_extra_jar;
use super::junit_event_runner::build_junit_runtime_classpath;
use super::junit_event_runner::compile_junit_event_runner;
use super::junit_event_runner::write_junit_runner_argfile;
use super::junit_execution_report::process_junit_event_output;
use super::test_classpath_kind::TestClasspathKind;
use super::test_dependency_classpath::resolve_junit_console_standalone;
use super::test_dependency_classpath::resolve_test_dependency_classpath;
use crate::cancellation::CancellationToken;
use crate::jar_build::RunKind;
use crate::jar_build::RunTestAction;
use crate::jar_build::RunTestOptions;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::compile_optional_java_source_set;
use crate::jar_build::engine::dedup_paths_preserve_order;
use crate::jar_build::engine::input_fingerprint;
use crate::jar_build::engine::java_tool_option_host;
use crate::jar_build::engine::junit_fixture;
use crate::jar_build::engine::junit_inputs;
use crate::jar_build::engine::junit_logging;
#[cfg(target_os = "linux")]
use crate::jar_build::engine::linux_forge_cache;
use crate::jar_build::engine::resolve::Resolver;
use crate::jar_build::engine::resolve_antlr_classpath;
use crate::jar_build::engine::resolve_project_compile_classpath;
use crate::jar_build::engine::stage_optional_resource_source_set;
use crate::jar_build::engine::write_artifact_lockfile_with_extra_cache_paths;
use crate::jar_build::java_trust::JavaTrust;
use eyre::Context as _;
use std::fs;
use std::process::Command;
use std::time::Instant;

#[tracing::instrument(
    target = ENGINE_TRACE_TARGET,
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
pub(in crate::jar_build::engine) fn execute_junit_tests(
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
pub(in crate::jar_build::engine) fn execute_junit_tests_with_context(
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
    tracing::info!(target: ENGINE_TRACE_TARGET, "Build node compile-test: start");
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
    tracing::info!(target: ENGINE_TRACE_TARGET,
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
        tracing::info!(target: ENGINE_TRACE_TARGET,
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

    tracing::info!(target: ENGINE_TRACE_TARGET, "Launching JUnit tests from {}", working_directory.display());
    tracing::info!(target: ENGINE_TRACE_TARGET, "JUnit args: {}", argfile.display());
    if let Some(logging) = &logging {
        tracing::info!(target: ENGINE_TRACE_TARGET, log_file = %logging.log_file().display(), "JUnit JVM logging output");
    }
    tracing::info!(target: ENGINE_TRACE_TARGET,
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
        tracing::info!(target: ENGINE_TRACE_TARGET, "Dry run prepared runTest launch setup and skipped JUnit execution.");
        tracing::info!(target: ENGINE_TRACE_TARGET, argfile = %argfile.display(), "run_test_dry_run_skip_launch");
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
    JavaTrust::recheck_optional(java_trust.as_deref())?;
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
    tracing::info!(target: ENGINE_TRACE_TARGET, "JUnit tests completed successfully.");
    Ok(())
}
