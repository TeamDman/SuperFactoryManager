use super::super::graph::cache_state_matches;
use super::super::graph::input_fingerprint;
use super::super::graph::reset_cache_directory;
use super::super::graph::write_cache_state;
use super::incremental_javac::IncrementalJavacRequest;
use super::incremental_javac::record_clean_incremental_manifest;
use super::incremental_javac::try_incremental_javac;
use super::incremental_javac_manifest::IncrementalJavacManifest;
use super::incremental_javac_outcome::IncrementalJavacOutcome;
use super::java_compilation_cache::verified_java_cache_matches;
use super::java_compilation_cache::write_project_java_cache;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::collect_source_set_java_sources;
use crate::jar_build::engine::compilation_argfile_fingerprint_path;
use crate::jar_build::engine::dedup_paths_preserve_order;
use crate::jar_build::engine::engine_mappings_compare_artifacts::javac_executable;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::engine_run::run_command_capture_output;
use crate::jar_build::engine::engine_run::trace_subprocess_bytes;
use crate::jar_build::engine::junit_inputs;
use crate::jar_build::engine::source_exclusion_fingerprint_path;
use crate::jar_build::engine::source_set_java_source_roots;
use crate::jar_build::engine::write_javac_no_ap_argfile;
use crate::jar_build::java_trust::JavaTrust;
use eyre::Context as _;
use std::fs;
use std::iter::once;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;
use tracing::debug_span;
use tracing::info;

#[expect(
    clippy::too_many_lines,
    reason = "Optional source-set compilation keeps all javac cache, trace, and log handling together."
)]
pub(in crate::jar_build::engine) fn compile_optional_java_source_set(
    context: &ExecutionContext<'_>,
    source_set: &str,
    base_classpath: &[PathBuf],
    main_classes_dir: &Path,
    classes_dir: &Path,
    upstream_fingerprint: &str,
    prepared_junit: Option<&junit_inputs::PreparedJunitInputs>,
) -> eyre::Result<()> {
    let _source_set_span =
        debug_span!(target: ENGINE_TRACE_TARGET, "compile_optional_java_source_set", source_set)
            .entered();
    context.bail_if_cancelled()?;
    let project_root = context.plan.cache_dir.join("project");
    let source_root = context
        .plan
        .minecraft_dir
        .join("src")
        .join(source_set)
        .join("java");
    if !source_root.exists() {
        reset_cache_directory(&context.plan.cache_dir, classes_dir)?;
        return Ok(());
    }

    let sources = {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "compile_optional_collect_sources",
            source_set,
            root = %source_root.display()
        )
        .entered();
        collect_source_set_java_sources(context, source_set)?
    };
    context.bail_if_cancelled()?;
    if sources.is_empty() {
        reset_cache_directory(&context.plan.cache_dir, classes_dir)?;
        return Ok(());
    }

    let classpath = {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "compile_optional_build_classpath",
            source_set,
            base_entries = base_classpath.len()
        )
        .entered();
        dedup_paths_preserve_order(
            once(main_classes_dir.to_path_buf())
                .chain(base_classpath.iter().cloned())
                .collect(),
        )
    };
    let argfile = project_root.join(format!("javac-{source_set}.args"));
    {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "compile_optional_write_argfile",
            source_set,
            argfile = %argfile.display(),
            sources = sources.len(),
            classpath = classpath.len()
        )
        .entered();
        write_javac_no_ap_argfile(context, &argfile, &classpath, &sources, classes_dir)?;
    };
    context.bail_if_cancelled()?;

    let started = Instant::now();
    info!(target: ENGINE_TRACE_TARGET,
        "javac {source_set}: start sources={} argfile={}",
        sources.len(),
        argfile.display()
    );
    let mut fingerprint_paths = sources.clone();
    fingerprint_paths.push(compilation_argfile_fingerprint_path(context, &argfile));
    if let Some(source_excludes) = source_exclusion_fingerprint_path(context, source_set)? {
        fingerprint_paths.push(source_excludes);
    }
    context.bail_if_cancelled()?;
    let fingerprint = {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "compile_optional_fingerprint",
            source_set,
            inputs = fingerprint_paths.len()
        )
        .entered();
        input_fingerprint(
            context,
            &format!("javac-{source_set}"),
            &fingerprint_paths,
            &[
                context.plan.java.cache_identity(),
                context.plan.java_release.to_string(),
                source_set.to_string(),
                upstream_fingerprint.to_string(),
            ],
        )?
    };
    context.bail_if_cancelled()?;
    let state_path = project_root.join(format!("javac-{source_set}.inputs.sha1"));
    let incremental_manifest = project_root.join(format!("javac-{source_set}.incremental.json"));
    let main_incremental_manifest = project_root.join("javac-main.incremental.json");
    let source_root_bufs = source_set_java_source_roots(context, source_set);
    let source_roots: Vec<&Path> = source_root_bufs.iter().map(PathBuf::as_path).collect();
    let cache_hit = {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "compile_optional_check_cache",
            source_set,
            state = %state_path.display(),
            output = %classes_dir.display()
        )
        .entered();
        if context.verify_compilation_outputs {
            verified_java_cache_matches(
                context,
                &state_path,
                &fingerprint,
                &[("classes", classes_dir)],
            )?
        } else {
            !context.immutable_neoform_profile
                && cache_state_matches(context, &state_path, &fingerprint, &[classes_dir])?
        }
    };
    if cache_hit {
        if prepared_junit.is_some() {
            junit_inputs::PreparedJunitInputs::recheck(context.plan, &context.cancellation_token)?;
        }
        if !context.plan.is_catalog_release()
            && !IncrementalJavacManifest::has_current_schema(&incremental_manifest)
        {
            let mut env_paths = base_classpath.to_vec();
            if let Some(source_excludes) = source_exclusion_fingerprint_path(context, source_set)? {
                env_paths.push(source_excludes);
            }
            let env_fingerprint = input_fingerprint(
                context,
                &format!("javac-{source_set}-env"),
                &env_paths,
                &[
                    context.plan.java.cache_identity(),
                    context.plan.java_release.to_string(),
                    source_set.to_string(),
                    format!("{:?}", context.plan.loader_toolchain.kind),
                ],
            )?;
            let inc_request = IncrementalJavacRequest {
                source_set,
                source_roots: &source_roots,
                sources: &sources,
                classpath: &classpath,
                classes_dir,
                manifest_path: &incremental_manifest,
                upstream_manifest_path: Some(&main_incremental_manifest),
                environment_fingerprint: &env_fingerprint,
                require_clean_on_mixin: false,
                prepared_junit,
            };
            record_clean_incremental_manifest(context, &inc_request)?;
        }
        info!(target: ENGINE_TRACE_TARGET,
            "javac {source_set}: reused cached outputs in {} ms",
            started.elapsed().as_millis()
        );
        return Ok(());
    }

    context.bail_if_cancelled()?;
    let mut env_paths = base_classpath.to_vec();
    if let Some(source_excludes) = source_exclusion_fingerprint_path(context, source_set)? {
        env_paths.push(source_excludes);
    }
    let env_fingerprint = input_fingerprint(
        context,
        &format!("javac-{source_set}-env"),
        &env_paths,
        &[
            context.plan.java.cache_identity(),
            context.plan.java_release.to_string(),
            source_set.to_string(),
            format!("{:?}", context.plan.loader_toolchain.kind),
        ],
    )?;
    let inc_request = IncrementalJavacRequest {
        source_set,
        source_roots: &source_roots,
        sources: &sources,
        classpath: &classpath,
        classes_dir,
        manifest_path: &incremental_manifest,
        upstream_manifest_path: Some(&main_incremental_manifest),
        environment_fingerprint: &env_fingerprint,
        require_clean_on_mixin: false,
        prepared_junit,
    };
    match try_incremental_javac(context, &inc_request)? {
        IncrementalJavacOutcome::NoOpAbiUnchanged => {
            if prepared_junit.is_some() {
                junit_inputs::PreparedJunitInputs::recheck(
                    context.plan,
                    &context.cancellation_token,
                )?;
            }
            if context.verify_compilation_outputs {
                write_project_java_cache(
                    context,
                    &state_path,
                    &fingerprint,
                    &[("classes", classes_dir)],
                )?;
            } else {
                write_cache_state(&state_path, &fingerprint)?;
            }
            info!(target: ENGINE_TRACE_TARGET,
                "javac {source_set}: skipped compile (upstream ABI unchanged) in {} ms",
                started.elapsed().as_millis()
            );
            return Ok(());
        }
        IncrementalJavacOutcome::Compiled {
            compiled_files,
            rounds,
        } => {
            if context.verify_compilation_outputs {
                write_project_java_cache(
                    context,
                    &state_path,
                    &fingerprint,
                    &[("classes", classes_dir)],
                )?;
            } else {
                write_cache_state(&state_path, &fingerprint)?;
            }
            info!(target: ENGINE_TRACE_TARGET,
                "javac {source_set}: incremental compiled {compiled_files} file(s) in {rounds} round(s) in {} ms",
                started.elapsed().as_millis()
            );
            return Ok(());
        }
        IncrementalJavacOutcome::NeedsCleanBuild(reason) => {
            info!(target: ENGINE_TRACE_TARGET, "javac {source_set}: full compile ({reason})");
        }
    }

    context.bail_if_cancelled()?;
    {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "compile_optional_reset_classes",
            source_set,
            output = %classes_dir.display()
        )
        .entered();
        reset_cache_directory(&context.plan.cache_dir, classes_dir)?;
    };
    context.bail_if_cancelled()?;
    let mut command = Command::new(javac_executable(&context.plan.java));
    context.plan.host.configure_java_process(&mut command);
    let java_trust = context.plan.java_trust.configure_java(
        &mut command,
        true,
        context.plan.java.major_version,
    )?;
    command.arg(format!("@{}", argfile.display()));
    let source = format!("javac-{source_set}");
    context.bail_if_cancelled()?;
    let output = {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "compile_optional_run_javac",
            source_set,
            sources = sources.len(),
            argfile = %argfile.display()
        )
        .entered();
        context.plan.recheck_named_inputs()?;
        context.plan.recheck_named_sdk()?;
        let mut launch = || {
            context.recheck_compiler_image()?;
            run_command_capture_output(&context.cancellation_token, &mut command, &source)
                .wrap_err_with(|| format!("Failed to run javac for {source_set}"))
        };
        if prepared_junit.is_some() {
            junit_inputs::PreparedJunitInputs::recheck(context.plan, &context.cancellation_token)?;
        }
        launch()?
    };
    JavaTrust::recheck_optional(java_trust.as_deref())?;
    context.bail_if_cancelled()?;
    {
        let _span =
            debug_span!(target: ENGINE_TRACE_TARGET, "compile_optional_trace_javac_output", source_set).entered();
        trace_subprocess_bytes(context.plan, "java-tool", &source, "stdout", &output.stdout);
        trace_subprocess_bytes(context.plan, "java-tool", &source, "stderr", &output.stderr);
    };
    context.bail_if_cancelled()?;
    let log_path = project_root.join(format!("javac-{source_set}.log"));
    {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "compile_optional_write_javac_log",
            source_set,
            log = %log_path.display()
        )
        .entered();
        let mut log = Vec::new();
        log.extend_from_slice(b"--- stdout ---\n");
        log.extend_from_slice(&output.stdout);
        log.extend_from_slice(b"\n--- stderr ---\n");
        log.extend_from_slice(&output.stderr);
        fs::write(&log_path, log)
            .wrap_err_with(|| format!("Failed to write {}", log_path.display()))?;
    };
    context.bail_if_cancelled()?;
    if output.cancelled {
        eyre::bail!(
            "javac {source_set} was cancelled by Ctrl+C. See {}",
            log_path.display()
        );
    }
    if !output.status.success() {
        eyre::bail!(
            "javac {source_set} failed with {}. See {}",
            output.status,
            log_path.display()
        );
    }
    record_clean_incremental_manifest(context, &inc_request)?;
    {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "compile_optional_write_cache_state",
            source_set,
            state = %state_path.display()
        )
        .entered();
        if context.verify_compilation_outputs {
            write_project_java_cache(
                context,
                &state_path,
                &fingerprint,
                &[("classes", classes_dir)],
            )?;
        } else {
            write_cache_state(&state_path, &fingerprint)?;
        }
    };
    context.bail_if_cancelled()?;
    info!(target: ENGINE_TRACE_TARGET,
        "javac {source_set}: done in {} ms",
        started.elapsed().as_millis()
    );
    Ok(())
}
