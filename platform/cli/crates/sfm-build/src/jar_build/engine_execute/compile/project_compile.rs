use super::super::graph::input_fingerprint;
use super::super::graph::reset_cache_directory;
use super::super::graph::write_cache_state;
use super::super::package::stage_project_resources;
use super::incremental_javac::IncrementalJavacRequest;
use super::incremental_javac::record_clean_incremental_manifest;
use super::incremental_javac::try_incremental_javac;
use super::incremental_javac_manifest::IncrementalJavacManifest;
use super::incremental_javac_outcome::IncrementalJavacOutcome;
use super::java_compilation_cache::main_compilation_cache_matches;
use super::java_compilation_cache::main_explicit_output_files;
use super::java_compilation_cache::project_java_cache_reuse_allowed;
use super::java_compilation_cache::write_project_java_cache;
use super::neogradle_constructor_debug_names::patch_neogradle_anonymous_constructor_debug_names;
use super::optional_java_source_set::compile_optional_java_source_set;
use super::optional_resource_source_set::stage_optional_resource_source_set;
use crate::jar_build::engine::DependencyPlan;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::collect_project_java_sources;
use crate::jar_build::engine::compilation_argfile_fingerprint_path;
use crate::jar_build::engine::engine_mappings_compare_artifacts::javac_executable;
use crate::jar_build::engine::engine_run::BuildTarget;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::engine_run::ensure_run_refmap_remapping_file;
use crate::jar_build::engine::engine_run::run_command_capture_output;
use crate::jar_build::engine::engine_run::trace_subprocess_bytes;
use crate::jar_build::engine::project_compilation_cache;
use crate::jar_build::engine::project_main_java_source_roots;
use crate::jar_build::engine::resolve_antlr_classpath;
use crate::jar_build::engine::resolve_project_compile_classpath;
use crate::jar_build::engine::run_antlr;
use crate::jar_build::engine::source_exclusion_fingerprint_path;
use crate::jar_build::engine::write_javac_argfile;
use crate::jar_build::engine::write_minecraft_libraries_cfg;
use crate::jar_build::java_trust::JavaTrust;
use crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3;
use eyre::Context as _;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;
use tracing::debug_span;
use tracing::info;
use tracing::instrument;

#[expect(
    clippy::too_many_lines,
    reason = "project compile orchestration keeps generated sources, resources, and javac inputs visible."
)]
#[instrument(
    target = ENGINE_TRACE_TARGET,
    level = "info",
    skip_all,
    fields(mc = %context.plan.minecraft_version)
)]
pub(in crate::jar_build::engine) fn execute_project_compile(
    context: &ExecutionContext<'_>,
    target: BuildTarget,
) -> eyre::Result<()> {
    context.bail_if_cancelled()?;
    let (
        project_root,
        generated_sources,
        classes_dir,
        resources_dir,
        staged_resources_dir,
        gametest_classes_dir,
        gametest_resources_dir,
        datagen_classes_dir,
        datagen_resources_dir,
    ) = {
        let _span =
            debug_span!(target: ENGINE_TRACE_TARGET, "project_compile_resolve_paths").entered();
        let project_root = context.plan.cache_dir.join("project");
        let generated_sources = project_root
            .join("generated-src")
            .join("antlr")
            .join("main")
            .join("ca")
            .join("teamdman")
            .join("langs");
        let classes_dir = project_root.join("classes");
        let resources_dir = project_root.join("resources");
        let staged_resources_dir = project_root.join("staged-resources");
        let gametest_classes_dir = project_root.join("gametest").join("classes");
        let gametest_resources_dir = project_root.join("gametest").join("resources");
        let datagen_classes_dir = project_root.join("datagen").join("classes");
        let datagen_resources_dir = project_root.join("datagen").join("resources");
        (
            project_root,
            generated_sources,
            classes_dir,
            resources_dir,
            staged_resources_dir,
            gametest_classes_dir,
            gametest_resources_dir,
            datagen_classes_dir,
            datagen_resources_dir,
        )
    };
    info!(target: ENGINE_TRACE_TARGET,
        classes_dir = %classes_dir.display(),
        resources_dir = %resources_dir.display(),
        gametest_classes_dir = %gametest_classes_dir.display(),
        datagen_classes_dir = %datagen_classes_dir.display(),
        "project_compile_outputs_will_be_recreated"
    );
    {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "project_compile_prepare_generated_sources",
            output = %generated_sources.display()
        )
        .entered();
        fs::create_dir_all(&generated_sources)?;
    };
    context.bail_if_cancelled()?;

    let resolver = {
        let _span =
            debug_span!(target: ENGINE_TRACE_TARGET, "project_compile_create_resolver").entered();
        context.plan.resolver(&context.cancellation_token)?
    };
    context.bail_if_cancelled()?;
    {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET, "project_compile_write_minecraft_libraries_cfg").entered();
        write_minecraft_libraries_cfg(
            context,
            &resolver.client,
            &project_root.join("minecraft-libraries.cfg"),
        )?;
    };
    context.bail_if_cancelled()?;
    let antlr_classpath = {
        let _span =
            debug_span!(target: ENGINE_TRACE_TARGET, "project_compile_resolve_antlr_classpath")
                .entered();
        resolve_antlr_classpath(context, &resolver)?
    };
    context.bail_if_cancelled()?;
    {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "project_compile_run_antlr",
            generated_sources = %generated_sources.display()
        )
        .entered();
        run_antlr(context, &antlr_classpath, &generated_sources)?;
    };
    context.bail_if_cancelled()?;

    let (classpath, sources) = {
        let resolver = resolver.clone();
        let generated_sources = generated_sources.as_path();
        let (classpath, sources) = rayon::join(
            || {
                let _span =
                    debug_span!(target: ENGINE_TRACE_TARGET, "project_compile_resolve_main_classpath").entered();
                context.bail_if_cancelled()?;
                resolve_project_compile_classpath(context, &resolver, &antlr_classpath)
                    .wrap_err("Failed to resolve project compile classpath")
            },
            || {
                let _span = debug_span!(target: ENGINE_TRACE_TARGET,
                    "project_compile_collect_main_sources",
                    generated_sources = %generated_sources.display()
                )
                .entered();
                context.bail_if_cancelled()?;
                collect_project_java_sources(context, generated_sources)
                    .wrap_err("Failed to collect project Java sources")
            },
        );
        (classpath?, sources?)
    };
    context.bail_if_cancelled()?;
    let argfile = project_root.join("javac-main.args");
    {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "project_compile_write_main_argfile",
            argfile = %argfile.display(),
            sources = sources.len(),
            classpath = classpath.len(),
        )
        .entered();
        write_javac_argfile(context, &argfile, &classpath, &sources, &classes_dir)?;
    };
    context.bail_if_cancelled()?;

    let started = Instant::now();
    info!(target: ENGINE_TRACE_TARGET,
        "javac main: start sources={} argfile={}",
        sources.len(),
        argfile.display()
    );
    let mut main_fingerprint_paths = classpath.clone();
    main_fingerprint_paths.extend(sources.iter().cloned());
    main_fingerprint_paths.push(compilation_argfile_fingerprint_path(context, &argfile));
    if let Some(main_source_excludes) = source_exclusion_fingerprint_path(context, "main")? {
        main_fingerprint_paths.push(main_source_excludes);
    }
    context.bail_if_cancelled()?;
    let main_fingerprint = {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "project_compile_fingerprint_main",
            inputs = main_fingerprint_paths.len()
        )
        .entered();
        input_fingerprint(
            context,
            "javac-main",
            &main_fingerprint_paths,
            &[
                context.plan.java.cache_identity(),
                context.plan.java_release.to_string(),
                format!("{:?}", context.plan.loader_toolchain.kind),
            ],
        )?
    };
    context.bail_if_cancelled()?;
    let main_state_path = project_root.join("javac-main.inputs.sha1");
    let main_incremental_manifest = project_root.join("javac-main.incremental.json");
    let main_refmap = resources_dir.join("sfm.refmap.json");
    let generated_antlr_root = project_root
        .join("generated-src")
        .join("antlr")
        .join("main");
    let main_source_root_bufs = project_main_java_source_roots(context, &generated_antlr_root);
    let main_source_roots: Vec<&Path> =
        main_source_root_bufs.iter().map(PathBuf::as_path).collect();
    let main_cache_hit = {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "project_compile_check_main_cache",
            state = %main_state_path.display(),
            classes = %classes_dir.display(),
            refmap = %main_refmap.display(),
        )
        .entered();
        main_compilation_cache_matches(
            context,
            &main_state_path,
            &main_fingerprint,
            &classes_dir,
            &main_refmap,
        )?
    };
    context.bail_if_cancelled()?;
    if main_cache_hit {
        if !context.plan.is_catalog_release()
            && !IncrementalJavacManifest::has_current_schema(&main_incremental_manifest)
        {
            let mut env_paths = classpath.clone();
            if let Some(excludes) = source_exclusion_fingerprint_path(context, "main")? {
                env_paths.push(excludes);
            }
            let env_fingerprint = input_fingerprint(
                context,
                "javac-main-env",
                &env_paths,
                &[
                    context.plan.java.cache_identity(),
                    context.plan.java_release.to_string(),
                    format!("{:?}", context.plan.loader_toolchain.kind),
                ],
            )?;
            let inc_request = IncrementalJavacRequest {
                source_set: "main",
                source_roots: &main_source_roots,
                sources: &sources,
                classpath: &classpath,
                classes_dir: &classes_dir,
                manifest_path: &main_incremental_manifest,
                upstream_manifest_path: None,
                environment_fingerprint: &env_fingerprint,
                require_clean_on_mixin: true,
                prepared_junit: None,
            };
            record_clean_incremental_manifest(context, &inc_request)?;
        }
        info!(target: ENGINE_TRACE_TARGET,
            "javac main: reused cached outputs in {} ms",
            started.elapsed().as_millis()
        );
    } else {
        context.bail_if_cancelled()?;
        let mut env_paths = classpath.clone();
        if let Some(excludes) = source_exclusion_fingerprint_path(context, "main")? {
            env_paths.push(excludes);
        }
        let env_fingerprint = input_fingerprint(
            context,
            "javac-main-env",
            &env_paths,
            &[
                context.plan.java.cache_identity(),
                context.plan.java_release.to_string(),
                format!("{:?}", context.plan.loader_toolchain.kind),
            ],
        )?;
        let inc_request = IncrementalJavacRequest {
            source_set: "main",
            source_roots: &main_source_roots,
            sources: &sources,
            classpath: &classpath,
            classes_dir: &classes_dir,
            manifest_path: &main_incremental_manifest,
            upstream_manifest_path: None,
            environment_fingerprint: &env_fingerprint,
            require_clean_on_mixin: true,
            prepared_junit: None,
        };
        let has_required_ap_outputs = context.plan.loader_toolchain.kind
            == LoaderToolchainKind::NeoGradleUserdev
            || main_refmap.is_file();
        let incremental_outcome = if has_required_ap_outputs {
            try_incremental_javac(context, &inc_request)?
        } else {
            IncrementalJavacOutcome::NeedsCleanBuild("mixin refmap absent")
        };
        match incremental_outcome {
            IncrementalJavacOutcome::NoOpAbiUnchanged => {
                if !context.verify_compilation_outputs {
                    write_cache_state(&main_state_path, &main_fingerprint)?;
                }
                info!(target: ENGINE_TRACE_TARGET,
                    "javac main: skipped compile (unchanged ABI) in {} ms",
                    started.elapsed().as_millis()
                );
            }
            IncrementalJavacOutcome::Compiled {
                compiled_files,
                rounds,
            } => {
                if !context.verify_compilation_outputs {
                    write_cache_state(&main_state_path, &main_fingerprint)?;
                }
                info!(target: ENGINE_TRACE_TARGET,
                    "javac main: incremental compiled {compiled_files} file(s) in {rounds} round(s) in {} ms",
                    started.elapsed().as_millis()
                );
            }
            IncrementalJavacOutcome::NeedsCleanBuild(reason) => {
                info!(target: ENGINE_TRACE_TARGET, "javac main: full compile ({reason})");
                {
                    let _span = debug_span!(target: ENGINE_TRACE_TARGET,
                        "project_compile_reset_main_classes",
                        output = %classes_dir.display()
                    )
                    .entered();
                    reset_cache_directory(&context.plan.cache_dir, &classes_dir)?;
                };
                context.bail_if_cancelled()?;
                {
                    let _span = debug_span!(target: ENGINE_TRACE_TARGET,
                        "project_compile_reset_javac_resources",
                        output = %resources_dir.display()
                    )
                    .entered();
                    reset_cache_directory(&context.plan.cache_dir, &resources_dir)?;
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
                context.bail_if_cancelled()?;
                let output = {
                    let _span = debug_span!(target: ENGINE_TRACE_TARGET,
                        "project_compile_run_javac_main",
                        sources = sources.len(),
                        argfile = %argfile.display()
                    )
                    .entered();
                    context.plan.recheck_named_inputs()?;
                    context.plan.recheck_named_sdk()?;
                    context.recheck_compiler_image()?;
                    run_command_capture_output(
                        &context.cancellation_token,
                        &mut command,
                        "javac-main",
                    )
                    .wrap_err("Failed to run javac")?
                };
                JavaTrust::recheck_optional(java_trust.as_deref())?;
                {
                    let _span = debug_span!(
                        target: ENGINE_TRACE_TARGET,
                        "project_compile_trace_javac_main_output"
                    )
                    .entered();
                    trace_subprocess_bytes(
                        context.plan,
                        "java-tool",
                        "javac-main",
                        "stdout",
                        &output.stdout,
                    );
                };
                context.bail_if_cancelled()?;
                {
                    let _span = debug_span!(
                        target: ENGINE_TRACE_TARGET,
                        "project_compile_trace_javac_main_error"
                    )
                    .entered();
                    trace_subprocess_bytes(
                        context.plan,
                        "java-tool",
                        "javac-main",
                        "stderr",
                        &output.stderr,
                    );
                };
                let log_path = project_root.join("javac-main.log");
                {
                    let _span = debug_span!(target: ENGINE_TRACE_TARGET,
                        "project_compile_write_javac_main_log",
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
                    eyre::bail!("javac was cancelled by Ctrl+C. See {}", log_path.display());
                }
                if !output.status.success() {
                    eyre::bail!(
                        "javac failed with {}. See {}",
                        output.status,
                        log_path.display()
                    );
                }
                record_clean_incremental_manifest(context, &inc_request)?;
                {
                    let _span = debug_span!(target: ENGINE_TRACE_TARGET,
                        "project_compile_write_main_cache_state",
                        state = %main_state_path.display()
                    )
                    .entered();
                    if !context.verify_compilation_outputs {
                        write_cache_state(&main_state_path, &main_fingerprint)?;
                    }
                };
                context.bail_if_cancelled()?;
                info!(target: ENGINE_TRACE_TARGET, "javac main: done in {} ms", started.elapsed().as_millis());
            }
        }
    }

    context.bail_if_cancelled()?;
    if context.verify_compilation_outputs {
        let patches = if context.plan.loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev
        {
            let _span =
                debug_span!(target: ENGINE_TRACE_TARGET, "project_compile_patch_neogradle_debug_names").entered();
            patch_neogradle_anonymous_constructor_debug_names(context, &classes_dir)?
        } else {
            0
        };
        if !main_cache_hit || patches > 0 {
            let ap_mapping = project_root.join("compileJava-mappings.tsrg");
            let explicit = main_explicit_output_files(context, &ap_mapping);
            if explicit.is_empty() {
                write_project_java_cache(
                    context,
                    &main_state_path,
                    &main_fingerprint,
                    &[("classes", &classes_dir), ("resources", &resources_dir)],
                )?;
            } else if project_java_cache_reuse_allowed(context)? {
                context.recheck_compiler_image()?;
                project_compilation_cache::record_admitted(
                    &context.plan.cache_dir,
                    &main_state_path,
                    &main_fingerprint,
                    &[("classes", &classes_dir), ("resources", &resources_dir)],
                    &explicit,
                    || context.bail_if_cancelled(),
                    || context.recheck_compiler_image(),
                )?;
            } else {
                project_compilation_cache::invalidate(
                    &context.plan.cache_dir,
                    &main_state_path,
                    || context.bail_if_cancelled(),
                )?;
            }
        }
    }
    if target != BuildTarget::UnitTest {
        let classes_dir = classes_dir.as_path();
        let gametest_classes_dir = gametest_classes_dir.as_path();
        let gametest_resources_dir = gametest_resources_dir.as_path();
        let datagen_classes_dir = datagen_classes_dir.as_path();
        let datagen_resources_dir = datagen_resources_dir.as_path();
        let main_fingerprint = main_fingerprint.as_str();
        let (gametest_result, datagen_result) = rayon::join(
            || -> eyre::Result<()> {
                let (gametest_compile, gametest_resources) = rayon::join(
                    || {
                        let _span = debug_span!(
                            target: ENGINE_TRACE_TARGET,
                            "project_compile_gametest_javac"
                        )
                        .entered();
                        compile_optional_java_source_set(
                            context,
                            "gametest",
                            &classpath,
                            classes_dir,
                            gametest_classes_dir,
                            main_fingerprint,
                            None,
                        )
                        .wrap_err("Failed to compile gametest source set")
                    },
                    || {
                        let _span = debug_span!(
                            target: ENGINE_TRACE_TARGET,
                            "project_compile_gametest_resources"
                        )
                        .entered();
                        stage_optional_resource_source_set(
                            context,
                            "gametest",
                            gametest_resources_dir,
                            &["README.md"],
                        )
                        .wrap_err("Failed to stage gametest resources")
                    },
                );
                gametest_compile?;
                gametest_resources
            },
            || -> eyre::Result<()> {
                let (datagen_compile, datagen_resources) = rayon::join(
                    || {
                        let _span = debug_span!(
                            target: ENGINE_TRACE_TARGET,
                            "project_compile_datagen_javac"
                        )
                        .entered();
                        compile_optional_java_source_set(
                            context,
                            "datagen",
                            &classpath,
                            classes_dir,
                            datagen_classes_dir,
                            main_fingerprint,
                            None,
                        )
                        .wrap_err("Failed to compile datagen source set")
                    },
                    || {
                        let _span = debug_span!(
                            target: ENGINE_TRACE_TARGET,
                            "project_compile_datagen_resources"
                        )
                        .entered();
                        stage_optional_resource_source_set(
                            context,
                            "datagen",
                            datagen_resources_dir,
                            &[],
                        )
                        .wrap_err("Failed to stage datagen resources")
                    },
                );
                datagen_compile?;
                datagen_resources
            },
        );
        gametest_result?;
        datagen_result?;
    }
    context.bail_if_cancelled()?;
    if context.plan.loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
        if !context.verify_compilation_outputs {
            let _span =
                debug_span!(target: ENGINE_TRACE_TARGET, "project_compile_patch_neogradle_debug_names").entered();
            patch_neogradle_anonymous_constructor_debug_names(context, &classes_dir)?;
        }
    } else {
        let _span =
            debug_span!(target: ENGINE_TRACE_TARGET, "project_compile_ensure_run_refmap_remap")
                .entered();
        ensure_run_refmap_remapping_file(context)?;
    }
    context.bail_if_cancelled()?;
    {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "project_compile_stage_main_resources",
            output = %staged_resources_dir.display()
        )
        .entered();
        stage_project_resources(context, &staged_resources_dir, &resources_dir)?;
    };
    context.bail_if_cancelled()?;

    {
        let _span =
            debug_span!(target: ENGINE_TRACE_TARGET, "project_compile_write_node_state").entered();
        context.write_node_state(
            "compile-project",
            &[
                "src/main/java",
                "src/main/antlr",
                "src/gametest/java",
                "src/datagen/java",
                "src/datagen/resources",
                "mapped Forge/Minecraft jar",
            ],
            &[
                classes_dir,
                resources_dir,
                staged_resources_dir,
                gametest_classes_dir,
                gametest_resources_dir,
                datagen_classes_dir,
                datagen_resources_dir,
                project_root.join("run-refmap-remap.srg"),
            ],
            "complete",
        )?;
    };
    Ok(())
}

pub(in crate::jar_build::engine) fn requires_forge_dependency_deobf(
    dependency: &DependencyPlan,
) -> bool {
    dependency.artifact_treatment == ArtifactTreatmentV3::LoaderManagedMod
}
