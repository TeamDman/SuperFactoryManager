use super::super::graph::input_fingerprint;
use super::package_cache::package_cache_matches;
use super::package_cache::package_fingerprint_extras;
use super::package_cache::write_package_cache_state;
use super::project_development_jar::write_project_development_jar;
use super::project_resources::stage_project_resources;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::ProjectPackageInputPaths;
use crate::jar_build::engine::copy_named_neoform_package;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::existing_named_candidate;
use crate::jar_build::engine::named_package_previous_output_removal_allowed;
use crate::jar_build::engine::prepare_fresh_jar_output;
use crate::jar_build::engine::project_package_writer_output;
use crate::jar_build::engine::publish_catalog_release_receipt;
use crate::jar_build::engine::verify_existing_catalog_release_jar;
use eyre::Context as _;
use flate2::Compression;
use sfm_bytecode::BytecodeRemapper;
use sfm_bytecode::ClassHierarchy;
use sfm_bytecode::JarArchive;
use sfm_bytecode::MappingFile;
use sfm_bytecode::RemapperOptions;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::slice::from_ref;
use std::time::Instant;
use tracing::info;
use tracing::info_span;
use tracing::instrument;

#[expect(
    clippy::too_many_lines,
    reason = "packaging executor keeps orchestration visible while toolchain is incomplete"
)]
#[instrument(
    target = ENGINE_TRACE_TARGET,
    level = "info",
    skip_all,
    fields(
        mc = %context.plan.minecraft_version,
        output = %context.plan.rust_output_jar.display(),
    )
)]
pub(in crate::jar_build::engine) fn execute_package_and_reobfuscate(
    context: &ExecutionContext<'_>,
) -> eyre::Result<()> {
    let existing_candidate = context.plan.reuse_named_candidate
        && context.plan.output_name.is_some()
        && existing_named_candidate(&context.plan.minecraft_dir, &context.plan.rust_output_jar)?;
    let (mut fresh_output, named_admission) = if existing_candidate {
        context.require_named_package_paths()?;
        (None, None)
    } else {
        let fresh_output = prepare_fresh_jar_output(context.plan)?;
        let named_admission = context.prepare_named_package_admission()?;
        (fresh_output, named_admission)
    };
    if context.plan.rust_output_jar == context.plan.gradle_output_jar {
        eyre::bail!(
            "Refusing to write Rust jar over Gradle jar: {}",
            context.plan.rust_output_jar.display()
        );
    }

    let project_root = context.plan.cache_dir.join("project");
    let classes_dir = project_root.join("classes");
    let javac_resources_dir = project_root.join("resources");
    let staged_resources_dir = project_root.join("staged-resources");
    let ProjectPackageInputPaths {
        development_jar,
        reobf_mapping,
        mixin_reobf_mapping,
    } = context.selected_package_input_paths()?;
    info!(target: ENGINE_TRACE_TARGET,
        development_jar = %development_jar.display(),
        staged_resources_dir = %staged_resources_dir.display(),
        reobf_mapping = %reobf_mapping.display(),
        "package_inputs_resolved"
    );

    if !classes_dir.is_dir() {
        eyre::bail!(
            "Project classes directory is missing: {}",
            classes_dir.display()
        );
    }
    if context.plan.loader_toolchain.kind != LoaderToolchainKind::NeoGradleUserdev
        && !javac_resources_dir.join("sfm.refmap.json").is_file()
    {
        eyre::bail!(
            "Mixin annotation processor did not produce {}",
            javac_resources_dir.join("sfm.refmap.json").display()
        );
    }
    stage_project_resources(context, &staged_resources_dir, &javac_resources_dir)?;
    let mut package_fingerprint_paths = vec![classes_dir.clone(), staged_resources_dir.clone()];
    package_fingerprint_paths.extend(
        context
            .plan
            .dependencies
            .iter()
            .filter(|dependency| dependency.configuration == "jarJar")
            .map(|dependency| dependency.cache_path.clone()),
    );
    if context.plan.loader_toolchain.kind != LoaderToolchainKind::NeoGradleUserdev {
        package_fingerprint_paths.push(mixin_reobf_mapping.clone());
        package_fingerprint_paths.push(reobf_mapping.clone());
    }
    let package_fingerprint = input_fingerprint(
        context,
        "package-and-reobfuscate-jar",
        &package_fingerprint_paths,
        &package_fingerprint_extras(context),
    )?;
    let package_state_path = project_root.join("package-and-reobfuscate.inputs.sha1");
    if existing_candidate {
        verify_existing_catalog_release_jar(context, &package_fingerprint)?;
        info!(target: ENGINE_TRACE_TARGET, output = %context.plan.rust_output_jar.display(), "Reused verified release candidate JAR");
        return Ok(());
    }
    let started = Instant::now();
    info!(target: ENGINE_TRACE_TARGET,
        "package-and-reobfuscate-jar: start output={}",
        context.plan.rust_output_jar.display()
    );
    if package_cache_matches(context, &package_state_path, &package_fingerprint)? {
        info!(target: ENGINE_TRACE_TARGET,
            "package-and-reobfuscate-jar: reused cached Rust jar in {} ms",
            started.elapsed().as_millis()
        );
        context.write_node_state(
            "package-and-reobfuscate-jar",
            &[
                "compiled classes",
                "expanded resources",
                "reobfuscation mappings",
            ],
            from_ref(&context.plan.rust_output_jar),
            "cached",
        )?;
        publish_catalog_release_receipt(context, named_admission.as_ref(), &package_fingerprint)?;
        return Ok(());
    }

    context.recheck_named_package_admission(named_admission.as_ref())?;
    write_project_development_jar(
        context,
        &classes_dir,
        &staged_resources_dir,
        &development_jar,
    )?;

    if let Some(parent) = context.plan.rust_output_jar.parent() {
        fs::create_dir_all(parent)?;
    }
    if named_package_previous_output_removal_allowed(context.plan.is_catalog_release())
        && fresh_output.is_none()
        && context.plan.rust_output_jar.exists()
    {
        fs::remove_file(&context.plan.rust_output_jar).wrap_err_with(|| {
            format!(
                "Failed to remove previous Rust jar {}",
                context.plan.rust_output_jar.display()
            )
        })?;
    }
    if context.plan.loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
        if let Some(output) = &mut fresh_output {
            context.recheck_named_package_admission(named_admission.as_ref())?;
            output.publish_copy(&development_jar, &context.cancellation_token)?;
        } else if context.plan.is_catalog_release() {
            context.recheck_named_package_admission(named_admission.as_ref())?;
            copy_named_neoform_package(&development_jar, &context.plan.rust_output_jar)?;
        } else {
            fs::copy(&development_jar, &context.plan.rust_output_jar).wrap_err_with(|| {
                format!(
                    "Failed to copy {} to {}",
                    development_jar.display(),
                    context.plan.rust_output_jar.display()
                )
            })?;
        }
        context.write_node_state(
            "package-and-reobfuscate-jar",
            &["compiled classes", "expanded resources"],
            &[
                staged_resources_dir,
                development_jar,
                context.plan.rust_output_jar.clone(),
            ],
            "complete",
        )?;
        write_package_cache_state(context, &package_state_path, &package_fingerprint)?;
        publish_catalog_release_receipt(context, named_admission.as_ref(), &package_fingerprint)?;
        info!(target: ENGINE_TRACE_TARGET,
            "package-and-reobfuscate-jar: done in {} ms",
            started.elapsed().as_millis()
        );
        return Ok(());
    }

    if !reobf_mapping.is_file() {
        eyre::bail!(
            "Reobfuscation mapping is missing: {}",
            reobf_mapping.display()
        );
    }
    if !mixin_reobf_mapping.is_file() {
        eyre::bail!(
            "Mixin reobfuscation mapping is missing: {}",
            mixin_reobf_mapping.display()
        );
    }

    let resolver = context.plan.resolver(&context.cancellation_token)?;
    context.recheck_named_package_admission(named_admission.as_ref())?;
    let reobf_classpath = context.package_reobfuscation_classpath(&resolver)?;
    let private_output_directory = fresh_output
        .as_mut()
        .map(|output| output.private_output_directory(&context.plan.cache_dir))
        .transpose()?;
    let writer_output =
        project_package_writer_output(context.plan, fresh_output.as_ref())?.to_path_buf();
    if context.plan.is_catalog_release() {
        // Keep SpecialSource for catalog release builds to preserve bit-exact ASM constant-pool
        // parity and minimal jar-distance against prior SpecialSource-published releases.
        context.run_project_package_specialsource(
            &reobf_classpath,
            &[
                "--in-jar".to_string(),
                development_jar.display().to_string(),
                "--out-jar".to_string(),
                writer_output.display().to_string(),
                "--srg-in".to_string(),
                reobf_mapping.display().to_string(),
                "--srg-in".to_string(),
                mixin_reobf_mapping.display().to_string(),
                "--live".to_string(),
            ],
            &project_root.join("reobf"),
            fresh_output.as_ref(),
        )?;
    } else {
        reobfuscate_project_jar_in_memory(
            &development_jar,
            &writer_output,
            &reobf_mapping,
            &mixin_reobf_mapping,
            &reobf_classpath,
        )?;
    }
    if !writer_output.is_file() {
        eyre::bail!(
            "Project reobfuscation completed without producing Rust jar {}",
            writer_output.display()
        );
    }
    if let Some(output) = &mut fresh_output {
        output.publish_copy(&writer_output, &context.cancellation_token)?;
    }
    drop(private_output_directory);

    write_package_cache_state(context, &package_state_path, &package_fingerprint)?;
    info!(target: ENGINE_TRACE_TARGET,
        "package-and-reobfuscate-jar: done in {} ms",
        started.elapsed().as_millis()
    );
    context.write_node_state(
        "package-and-reobfuscate-jar",
        &[
            "compiled classes",
            "expanded resources",
            "reobfuscation mappings",
        ],
        &[
            staged_resources_dir,
            development_jar,
            context.plan.rust_output_jar.clone(),
        ],
        "complete",
    )?;
    publish_catalog_release_receipt(context, named_admission.as_ref(), &package_fingerprint)
}

fn reobfuscate_project_jar_in_memory(
    development_jar: &Path,
    output_jar: &Path,
    reobf_mapping: &Path,
    mixin_reobf_mapping: &Path,
    reobf_classpath: &[PathBuf],
) -> eyre::Result<()> {
    let _span = info_span!(
        target: ENGINE_TRACE_TARGET,
        "rust_reobfuscate_project_jar",
        input = %development_jar.display(),
        output = %output_jar.display(),
    )
    .entered();
    let dev_archive = JarArchive::read_from_path(development_jar)
        .wrap_err_with(|| format!("Failed to read {}", development_jar.display()))?;
    let mut mapping = MappingFile::parse_tsrg(
        &fs::read_to_string(reobf_mapping)
            .wrap_err_with(|| format!("Failed to read {}", reobf_mapping.display()))?,
    )
    .wrap_err("Failed to parse official_to_srg.tsrg")?;
    let mixin_text = fs::read_to_string(mixin_reobf_mapping)
        .wrap_err_with(|| format!("Failed to read {}", mixin_reobf_mapping.display()))?;
    if !mixin_text.trim().is_empty() {
        let mixin_map = MappingFile::parse_tsrg(&mixin_text)
            .wrap_err("Failed to parse compileJava-mappings.tsrg")?;
        mapping.merge_additive(&mixin_map);
    }

    let mut hierarchy = ClassHierarchy::new();
    let cp_refs: Vec<&Path> = reobf_classpath
        .iter()
        .map(PathBuf::as_path)
        .filter(|path| path.is_file())
        .collect();
    hierarchy
        .resolve_from_jar_paths_for_archive(&dev_archive, &cp_refs)
        .wrap_err("Failed to resolve reobfuscation classpath hierarchy")?;

    let remapper = BytecodeRemapper::new(&mapping, &hierarchy, RemapperOptions::default());
    let reobf = remapper
        .remap_archive(&dev_archive)
        .wrap_err("Failed to reobfuscate project JAR in Rust")?;
    reobf
        .write_to_path(output_jar, Compression::fast())
        .wrap_err_with(|| format!("Failed to write {}", output_jar.display()))
}
