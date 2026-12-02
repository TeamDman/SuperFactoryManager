use super::super::compile::requires_forge_dependency_deobf;
use super::super::graph::reset_cache_directory;
use super::neogradle_dependency_jars::copy_neogradle_dependency_jars;
use super::pending_dependency_jar::PendingDependencyJar;
use super::pending_dependency_jar::verify_complete_dependency_jar;
use super::srg_constant_rewrite::rewrite_srg_member_constants_in_jar;
use super::srg_member_mappings::parse_unique_srg_member_mappings;
use crate::jar_build::ArtifactId;
use crate::jar_build::ArtifactPurpose;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::SpecialSourceOutput;
use crate::jar_build::engine::dependency_deobf_producer::DependencyDeobfProducer;
#[cfg(windows)]
use crate::jar_build::engine::dependency_remap_cache;
use crate::jar_build::engine::engine_mappings_compare_artifacts::acquire_artifact_path_lock_cancellable;
use crate::jar_build::engine::engine_mappings_compare_artifacts::acquire_artifact_path_read_lock_cancellable;
use crate::jar_build::engine::engine_run::DependencyRemapHold;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::engine_run::SelectedDependencyRemap;
#[cfg(windows)]
use crate::jar_build::engine::forge_preparation_cache;
#[cfg(target_os = "linux")]
use crate::jar_build::engine::linux_forge_cache;
use crate::jar_build::engine::resolve::Resolver;
use crate::jar_build::engine::safe_path_segment;
use crate::jar_build::engine::zip_entry_has_extension;
use crate::jar_build::hash::ContentHash;
use crate::jar_build::hash::ContentHashAlgorithm;
use crate::jar_build::nfrt_preparation_phase::NfrtPreparationPhase;
use eyre::Context as _;
use rayon::prelude::IntoParallelRefIterator as _;
use rayon::prelude::ParallelIterator as _;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::str::from_utf8;
use tracing::debug;
use tracing::debug_span;
use tracing::info;
use tracing::info_span;
use tracing::instrument;

#[expect(
    clippy::too_many_lines,
    reason = "dependency deobf orchestration keeps per-dependency cache and remap behavior visible."
)]
#[instrument(
    target = ENGINE_TRACE_TARGET,
    level = "info",
    skip_all,
    fields(
        mc = %context.plan.minecraft_version,
        dependencies = context.plan.dependencies.len(),
    )
)]
pub(in crate::jar_build::engine) fn execute_dependency_deobf(
    context: &ExecutionContext<'_>,
) -> eyre::Result<Vec<DependencyRemapHold>> {
    #[cfg(target_os = "linux")]
    if linux_forge_cache::eligible(context.plan) {
        linux_forge_cache::dependencies(context, false)?;
        return Ok(Vec::new());
    }
    let output = context.plan.cache_dir.join("dependencies");
    {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "dependency_deobf_prepare_output_dir",
            refresh = context.plan.refresh,
            output = %output.display(),
        )
        .entered();
        if context.plan.refresh {
            reset_cache_directory(&context.plan.cache_dir, &output)?;
        } else {
            fs::create_dir_all(&output)?;
            remove_stale_dependency_outputs(&output)?;
        }
    }
    let resolver = {
        let _span =
            debug_span!(target: ENGINE_TRACE_TARGET, "dependency_deobf_create_resolver").entered();
        context.plan.resolver(&context.cancellation_token)?
    };
    if context.plan.loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
        let _span =
            debug_span!(target: ENGINE_TRACE_TARGET, "dependency_deobf_copy_neogradle_jars")
                .entered();
        copy_neogradle_dependency_jars(context, &resolver, &output)?;
        return Ok(Vec::new());
    }

    let mapping_path = context.forge_mapping_path("srg_to_official.tsrg")?;
    if !mapping_path.is_file() {
        eyre::bail!(
            "Dependency deobf requires generated mapping first: {}",
            mapping_path.display()
        );
    }
    #[cfg(windows)]
    let remap_authority = if forge_preparation_cache::eligible(context) {
        NfrtPreparationPhase::run("dependency_remap.shared_admission", || {
            forge_preparation_cache::ForgePreparationInputs::prepare_remap(context, &mapping_path)
        })?
    } else {
        None
    };
    #[cfg(windows)]
    let remap_key = remap_authority
        .as_ref()
        .map(|owner| owner.fingerprint().to_owned());
    #[cfg(windows)]
    let remap_check = remap_authority
        .as_ref()
        .map(forge_preparation_cache::ForgePreparationInputs::remap_recheck);
    use std::borrow::Cow;
    use std::sync::LazyLock;

    #[cfg(windows)]
    let captured = remap_authority
        .as_ref()
        .map(|owner| Ok::<_, eyre::Report>((owner.mapping_hash()?, owner.mapping_bytes()?)))
        .transpose()?;
    #[cfg(windows)]
    if forge_preparation_cache::eligible(context) {
        let outcome = if captured.is_some() {
            "admitted"
        } else {
            "declined"
        };
        info!(target: ENGINE_TRACE_TARGET, outcome, "dependency_remap_shared_authority");
    }
    #[cfg(not(windows))]
    let captured: Option<(ContentHash, &[u8])> = None;
    let (mapping_hash, mapping_bytes) = if let Some((digest, bytes)) = captured {
        (digest, Cow::Borrowed(bytes))
    } else {
        let raw = fs::read(&mapping_path)?;
        (
            ContentHash::from_bytes(&raw, ContentHashAlgorithm::Blake3),
            Cow::Owned(raw),
        )
    };
    let text = from_utf8(&mapping_bytes).wrap_err("Dependency remap mapping is not UTF-8")?;
    let member_mappings = LazyLock::new(|| parse_unique_srg_member_mappings(text));
    let (outputs, held_remaps): (Vec<PathBuf>, Vec<_>) = {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "dependency_deobf_process_dependencies",
            dependency_count = context.plan.dependencies.len(),
            workers = rayon::current_num_threads()
        )
        .entered();
        // Resolve every original row through the strict resolver before grouping.
        // Duplicate configurations share a physical producer, never a second lock
        // acquisition nested in another producer's cross-pool source recheck.
        let mut rows = Vec::new();
        for (index, dependency) in context.plan.dependencies.iter().enumerate() {
            if !requires_forge_dependency_deobf(dependency) {
                continue;
            }
            context.bail_if_cancelled()?;
            let coordinate = MavenCoordinate::parse(&dependency.resolved_notation)?;
            let artifact = resolver.resolve_artifact(
                ArtifactId::from(format!("dependency-{index}")),
                &coordinate,
                ArtifactPurpose::from(format!("{} dependency", dependency.configuration)),
            )?;
            context.assert_allowed_input(&artifact.cache_path)?;
            rows.push(DependencyDeobfProducer::new(
                index,
                coordinate,
                artifact,
                &output,
                mapping_hash,
            )?);
        }
        let original_rows = rows.len();
        let producers = DependencyDeobfProducer::select(rows)?;
        info!(target: ENGINE_TRACE_TARGET,
            dependency_rows = original_rows,
            physical_producers = producers.len(),
            "Selected distinct dependency deobf producers; all configuration bindings retained"
        );
        let producer_results = producers
            .par_iter()
            .map(
                |producer| -> eyre::Result<Option<SelectedDependencyRemap>> {
                    context.bail_if_cancelled()?;
                    #[cfg(windows)]
                    if let (Some(key), Some(check)) = (&remap_key, &remap_check) {
                        return dependency_remap_cache::execute(
                            context,
                            key,
                            producer,
                            &mapping_path,
                            || &*member_mappings,
                            &|| check(context),
                            || {
                                execute_dependency_deobf_dependency(
                                    context,
                                    &resolver,
                                    producer,
                                    &mapping_path,
                                    &member_mappings,
                                )
                            },
                        );
                    }
                    execute_dependency_deobf_dependency(
                        context,
                        &resolver,
                        producer,
                        &mapping_path,
                        &member_mappings,
                    )?;
                    Ok(None)
                },
            )
            .collect::<Vec<eyre::Result<_>>>();
        let selected = producer_results
            .into_iter()
            .collect::<eyre::Result<Vec<_>>>()
            .wrap_err("Failed to deobfuscate dependency")?;
        #[cfg(windows)]
        if let Some(owner) = &remap_authority {
            owner.recheck(context)?;
        }
        let mut paths = Vec::with_capacity(producers.len());
        #[cfg(windows)]
        let mut held = Vec::new();
        #[cfg(not(windows))]
        let held = Vec::new();
        for (producer, chosen) in producers.iter().zip(&selected) {
            #[cfg(windows)]
            if let Some(chosen) = chosen {
                let key = remap_key
                    .as_ref()
                    .ok_or_else(|| eyre::eyre!("Selected remap lost its shared authority"))?;
                let reader =
                    dependency_remap_cache::rehold_for_build(context, producer, key, chosen)?;
                paths.push(reader.path().to_path_buf());
                held.push(reader);
                continue;
            }
            #[cfg(not(windows))]
            let _ = chosen;
            paths.push(producer.remapped.clone());
        }
        #[cfg(windows)]
        if let Some(owner) = &remap_authority {
            owner.recheck(context)?;
        }
        let bindings = DependencyDeobfProducer::output_bindings_for(&producers, &paths);
        (bindings, held)
    };

    *context
        .selected_dependency_remaps
        .lock()
        .map_err(|_poisoned| eyre::eyre!("selected remap paths poisoned"))? = Some(outputs.clone());

    {
        let _span =
            debug_span!(target: ENGINE_TRACE_TARGET, "dependency_deobf_write_node_state", outputs = outputs.len())
                .entered();
        context.write_node_state(
            "deobfuscate-mod-dependencies",
            &["active fg.deobf dependency jars"],
            &outputs,
            "complete",
        )?;
    };
    Ok(held_remaps)
}

#[expect(
    clippy::too_many_lines,
    reason = "Dependency deobfuscation is orchestration-heavy and kept linear for cache/debug tracing."
)]
fn execute_dependency_deobf_dependency(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
    producer: &DependencyDeobfProducer,
    mapping_path: &Path,
    member_mappings: &BTreeMap<String, String>,
) -> eyre::Result<()> {
    let dependency_index = producer.dependency_indexes[0];
    let dependency = &context.plan.dependencies[dependency_index];
    let coordinate = &producer.coordinate;
    let artifact = &producer.artifact;
    let remapped = &producer.remapped;
    let specialsource_output = &producer.specialsource_output;
    let _dependency_span = debug_span!(target: ENGINE_TRACE_TARGET,
        "dependency_deobf_dependency",
        index = dependency_index,
        configuration = %dependency.configuration,
        coordinate = %coordinate,
        source = ?dependency.source,
    )
    .entered();
    let cache_hit = {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "dependency_deobf_check_remapped_cache",
            output = %remapped.display()
        )
        .entered();
        remapped.is_file()
    };
    if cache_hit {
        let _read_lock = acquire_artifact_path_read_lock_cancellable(
            context.plan.cache_owner.as_deref(),
            remapped,
            &resolver.cancellation_token,
        )?;
        verify_complete_dependency_jar(remapped)?;
        debug!(target: ENGINE_TRACE_TARGET,
            coordinate = %coordinate,
            output = %remapped.display(),
            "dependency_deobf cache hit"
        );
    } else {
        let _output_lock = {
            let _span = debug_span!(target: ENGINE_TRACE_TARGET,
                "dependency_deobf_acquire_output_lock",
                output = %remapped.display()
            )
            .entered();
            acquire_artifact_path_lock_cancellable(
                context.plan.cache_owner.as_deref(),
                remapped,
                &resolver.cancellation_token,
            )?
        };
        if remapped.is_file() {
            verify_complete_dependency_jar(remapped)?;
            debug!(target: ENGINE_TRACE_TARGET,
                coordinate = %coordinate,
                output = %remapped.display(),
                "dependency_deobf cache hit"
            );
        } else {
            let _span = info_span!(target: ENGINE_TRACE_TARGET,
                "dependency_deobf cache miss",
                %coordinate,
                output = %remapped.display(),
            )
            .entered();
            if let Some(parent) = specialsource_output.parent() {
                fs::create_dir_all(parent)?;
            }
            let _specialsource_lock = acquire_artifact_path_lock_cancellable(
                context.plan.cache_owner.as_deref(),
                specialsource_output,
                &resolver.cancellation_token,
            )?;
            let specialsource_cache_hit = {
                let _span = debug_span!(target: ENGINE_TRACE_TARGET,
                    "dependency_deobf_check_specialsource_cache",
                    output = %specialsource_output.display()
                )
                .entered();
                specialsource_output.is_file()
            };
            if specialsource_cache_hit {
                verify_complete_dependency_jar(specialsource_output)?;
                debug!(target: ENGINE_TRACE_TARGET,
                    coordinate = %coordinate,
                    output = %specialsource_output.display(),
                    "dependency_deobf specialsource cache hit"
                );
            } else {
                {
                    let _span = debug_span!(target: ENGINE_TRACE_TARGET,
                        "dependency_deobf_run_specialsource",
                        input = %artifact.cache_path.display(),
                        output = %specialsource_output.display(),
                    )
                    .entered();
                    PendingDependencyJar::produce(
                        specialsource_output,
                        &resolver.cancellation_token,
                        |pending| {
                            context.run_dependency_specialsource(
                                artifact,
                                SpecialSourceOutput::Pending(pending),
                                mapping_path,
                                producer.mapping_hash(),
                                coordinate,
                                &context
                                    .plan
                                    .cache_dir
                                    .join("dependencies")
                                    .join("remap-work")
                                    .join(safe_path_segment(&coordinate.file_name())),
                            )
                        },
                    )?;
                }
            }
            {
                let _span = debug_span!(target: ENGINE_TRACE_TARGET,
                    "dependency_deobf_rewrite_member_constants",
                    input = %specialsource_output.display(),
                    output = %remapped.display(),
                )
                .entered();
                PendingDependencyJar::produce(remapped, &resolver.cancellation_token, |pending| {
                    rewrite_srg_member_constants_in_jar(
                        specialsource_output,
                        pending.path(),
                        member_mappings,
                    )
                })?;
            }
        }
    }
    Ok(())
}

fn remove_stale_dependency_outputs(output: &Path) -> eyre::Result<()> {
    for entry in
        fs::read_dir(output).wrap_err_with(|| format!("Failed to read {}", output.display()))?
    {
        let entry = entry.wrap_err_with(|| format!("Failed to read {}", output.display()))?;
        let path = entry.path();
        if !path.is_file() || !zip_entry_has_extension(&path.to_string_lossy(), "jar") {
            continue;
        }
        let file_name = path
            .file_name()
            .and_then(OsStr::to_str)
            .map_or("", |name| name);
        if !file_name.contains("-named-mixin-") {
            fs::remove_file(&path).wrap_err_with(|| {
                format!(
                    "Failed to remove stale dependency output {}",
                    path.display()
                )
            })?;
        }
    }
    Ok(())
}
