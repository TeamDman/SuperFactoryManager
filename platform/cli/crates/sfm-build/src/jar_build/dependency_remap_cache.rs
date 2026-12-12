//! Windows development 1.19.2 two-output dependency producer reuse.
//! Versioned receipts trust complete tool-owned entries on warm reuse. They do
//! not authenticate a store against a writer replacing both receipt and bytes.
#[path = "dependency_remap_attempt.rs"]
mod attempt;

use super::ArtifactLock;
use super::DependencyDeobfProducer;
use super::ExecutionContext;
use super::forge_preparation_cache;
use super::forge_preparation_cache::DependencyRemapArtifactInputs;
use super::forge_preparation_cache::HeldDependencyRemapJar;
use super::forge_preparation_cache::managed_remap_receipt::MissingSeal;
use super::rewrite_srg_member_constants_in_jar;
use crate::artifact_lock::ArtifactReadLock;
use crate::cancellation::CancellationToken;
use crate::jar_build::forge_cache_recipe::forge_slot;
use crate::jar_build::nfrt_preparation_phase::NfrtPreparationPhase;
use attempt::DependencyRemapAttempt;
use sfm_core::hash::ContentHash;
use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;

// Sendable worker result. Win32 directory leases are deliberately reacquired
// on the coordinator thread; they cannot cross Rayon's thread boundary.
pub(super) struct SelectedDependencyRemapEntry {
    entry: PathBuf,
    fingerprint: String,
}

#[tracing::instrument(level = "info", name = "execute_shared_dependency_remap", skip_all)]
pub(super) fn execute<'a>(
    context: &ExecutionContext<'_>,
    shared_key: &str,
    producer: &DependencyDeobfProducer,
    mapping: &Path,
    members: impl FnOnce() -> &'a BTreeMap<String, String>,
    shared_check: &impl Fn() -> eyre::Result<()>,
    legacy: impl FnOnce() -> eyre::Result<()>,
) -> eyre::Result<Option<SelectedDependencyRemapEntry>> {
    let coordinate = producer
        .artifact
        .coordinate
        .as_deref()
        .ok_or_else(|| eyre::eyre!("Resolved dependency remap has no coordinate"))?;
    let inputs = NfrtPreparationPhase::run("dependency_remap.input_admission", || {
        DependencyRemapArtifactInputs::capture(context, &producer.artifact, coordinate, shared_key)
    })?;
    let Some(inputs) = inputs else {
        return decline(coordinate, "input_capability", legacy);
    };
    let fingerprint = inputs.fingerprint();
    let slot = forge_slot(context.plan.minecraft_version.as_str(), coordinate);
    let key = slot.as_str();
    let base = forge_preparation_cache::preparation_root_for_plan(context.plan)
        .join("dependency-remap-v1");
    forge_preparation_cache::adopt_legacy_directory(
        &base,
        key,
        fingerprint,
        &context.cancellation_token,
    )?;
    let Some((_verified_base, _base_ancestry)) =
        forge_preparation_cache::make_held_directory(&base)?
    else {
        return decline(coordinate, "store_ancestry", legacy);
    };
    let _lock = ArtifactLock::acquire_with_cancellation(
        base.join(format!("{key}.lock")),
        format!("dependency remap {key}"),
        context.cancellation_token.clone(),
    )?;
    let Some((key_root, _key_ancestry)) =
        forge_preparation_cache::make_held_directory(&base.join(key))?
    else {
        return decline(coordinate, "key_ancestry", legacy);
    };
    let check = || {
        shared_check()?;
        inputs.recheck(context)
    };
    let outputs = output_paths(producer);
    let consumer_outputs = selected_consumer_outputs(&outputs);
    if let Some(selected) =
        try_reuse_held_entry(context, producer, key, &key_root, &inputs, shared_check)?
    {
        return Ok(Some(selected));
    }
    check()?;
    if restore_reused_entry(
        context,
        producer,
        key,
        &key_root,
        fingerprint,
        &consumer_outputs,
        &check,
    )? {
        return Ok(None);
    }
    let Some(attempt) = DependencyRemapAttempt::create(&base, key)? else {
        return decline(coordinate, "workspace_ancestry", legacy);
    };
    let admitted = DependencyRemapArtifactInputs::admit_fresh(
        context,
        &producer.artifact,
        coordinate,
        shared_key,
    )?;
    check()?;
    NfrtPreparationPhase::run("dependency_remap.fresh", || {
        produce(context, producer, mapping, members(), key, &attempt.outputs)
    })?;
    admitted.recheck(context)?;
    let (entry, current, direct) = finish(
        context,
        &key_root,
        fingerprint,
        &attempt.outputs,
        &consumer_outputs,
        &check,
    )?;
    observe_fresh_remap(producer, key, &key_root, entry.as_deref(), current, direct);
    Ok(if direct {
        entry.map(|entry| SelectedDependencyRemapEntry {
            entry,
            fingerprint: fingerprint.to_owned(),
        })
    } else {
        None
    })
}

fn observe_fresh_remap(
    producer: &DependencyDeobfProducer,
    key: &str,
    key_root: &Path,
    entry: Option<&Path>,
    current: bool,
    direct: bool,
) {
    observe(
        producer,
        key,
        key_root,
        entry,
        "fresh",
        entry.is_some(),
        if direct {
            "held_shared"
        } else if current {
            "already_current"
        } else {
            "copied"
        },
    );
}

// The caller retains store/key directory leases and the producer lock through
// this lookup, any subsequent materialization and fresh publication.
fn try_reuse_held_entry(
    context: &ExecutionContext<'_>,
    producer: &DependencyDeobfProducer,
    key: &str,
    key_root: &Path,
    inputs: &DependencyRemapArtifactInputs,
    shared_check: &impl Fn() -> eyre::Result<()>,
) -> eyre::Result<Option<SelectedDependencyRemapEntry>> {
    let dev_warm_lookup = !context.plan.is_catalog_release() && !context.plan.refresh;
    if dev_warm_lookup {
        // The coordinator holds the shared remap authority across this batch and
        // runs `owner.recheck(context)` immediately after all workers return.
        inputs.recheck(context)?;
    } else {
        shared_check()?;
        inputs.recheck(context)?;
    }
    let lookup_shared_check = || {
        if dev_warm_lookup {
            context.bail_if_cancelled()
        } else {
            shared_check()
        }
    };
    reuse_held_entry(
        context,
        producer,
        key,
        key_root,
        inputs,
        &lookup_shared_check,
    )
}

fn reuse_held_entry(
    context: &ExecutionContext<'_>,
    producer: &DependencyDeobfProducer,
    key: &str,
    key_root: &Path,
    inputs: &DependencyRemapArtifactInputs,
    shared_check: &impl Fn() -> eyre::Result<()>,
) -> eyre::Result<Option<SelectedDependencyRemapEntry>> {
    let fingerprint = inputs.fingerprint();
    let held_reuse = if context.plan.refresh {
        None
    } else {
        NfrtPreparationPhase::run("dependency_remap.lookup", || {
            // Unsealed entries can scan every archive chunk on first admission.
            // The original artifact is checked there, while the held
            // common mapping/tool/SDK authority is checked at both ends of the
            // lookup, before any result may reach a compiler or launch.
            held_lookup_with_common_authority(key_root, fingerprint, shared_check, &|| {
                inputs.recheck(context)
            })
        })?
    };
    shared_check()?;
    inputs.recheck(context)?;
    if let Some((entry, held)) = held_reuse {
        observe(
            producer,
            key,
            key_root,
            Some(&entry),
            "reused",
            true,
            "held_shared",
        );
        // Rayon may return only Send data. The coordinator opens this exact
        // entry again before any compile/package classpath can consume it.
        drop(held);
        return Ok(Some(SelectedDependencyRemapEntry {
            entry,
            fingerprint: fingerprint.to_owned(),
        }));
    }
    Ok(None)
}

fn restore_reused_entry(
    context: &ExecutionContext<'_>,
    producer: &DependencyDeobfProducer,
    key: &str,
    key_root: &Path,
    fingerprint: &str,
    consumer_outputs: &[(&str, PathBuf)],
    check: &impl Fn() -> eyre::Result<()>,
) -> eyre::Result<bool> {
    let cancellation = || context.bail_if_cancelled();
    let reused = if context.plan.refresh {
        None
    } else {
        NfrtPreparationPhase::run("dependency_remap.lookup", || {
            forge_preparation_cache::restore_entry(
                key_root,
                fingerprint,
                &context.plan.cache_dir,
                consumer_outputs,
                cancellation,
                "dependency_remap.materialize",
            )
        })?
    };
    check()?;
    if let Some((entry, current)) = reused {
        observe(
            producer,
            key,
            key_root,
            Some(&entry),
            "reused",
            true,
            if current { "already_current" } else { "copied" },
        );
        return Ok(true);
    }
    Ok(false)
}

pub(super) fn rehold_for_build(
    context: &ExecutionContext<'_>,
    producer: &DependencyDeobfProducer,
    shared_key: &str,
    selected: &SelectedDependencyRemapEntry,
) -> eyre::Result<HeldDependencyRemapJar> {
    let coordinate = producer
        .artifact
        .coordinate
        .as_deref()
        .ok_or_else(|| eyre::eyre!("Selected remap lost its coordinate"))?;
    let inputs = DependencyRemapArtifactInputs::capture(
        context,
        &producer.artifact,
        coordinate,
        shared_key,
    )?
    .ok_or_else(|| eyre::eyre!("Selected remap lost its pinned input lease"))?;
    eyre::ensure!(
        inputs.fingerprint() == selected.fingerprint,
        "Selected remap inputs changed before compile admission"
    );
    // The common owner stays held and is checked at both ends of the
    // coordinator batch. Each entry retains its own cancellation/input check.
    let check = || inputs.recheck(context);
    check()?;
    let held = forge_preparation_cache::hold_dependency_remap_entry(
        &selected.entry,
        &selected.fingerprint,
        &check,
        MissingSeal::VerifyAndPublish,
    )?
    .ok_or_else(|| eyre::eyre!("Selected remap entry changed before compile admission"))?;
    check()?;
    Ok(held)
}

/// A later run has a new execution context, so it reacquires the exact
/// two-output entry from today's pinned original, mapping, SDK and tool.
/// The caller must keep the returned hold alive until the launch input has
/// been copied into its private session.
pub(super) fn hold_for_runtime(
    context: &ExecutionContext<'_>,
    source_path: &Path,
    coordinate: &str,
    pin: ContentHash,
    shared_key: &str,
    missing_seal: MissingSeal,
) -> eyre::Result<Option<HeldDependencyRemapJar>> {
    let Some(inputs) = DependencyRemapArtifactInputs::capture_pinned(
        context,
        source_path,
        coordinate,
        pin,
        shared_key,
    )?
    else {
        return Ok(None);
    };
    let cache_root = forge_preparation_cache::preparation_root_for_plan(context.plan);
    hold_cached_remap(
        &cache_root,
        &forge_slot(context.plan.minecraft_version.as_str(), coordinate),
        inputs.fingerprint(),
        &context.cancellation_token,
        missing_seal,
        &|| inputs.recheck(context),
    )
}

pub(super) fn hold_published_remap(
    cache_root: &Path,
    slot: &str,
    fingerprint: &str,
    cancellation: &CancellationToken,
) -> eyre::Result<Option<HeldDependencyRemapJar>> {
    hold_cached_remap(
        cache_root,
        slot,
        fingerprint,
        cancellation,
        MissingSeal::Decline,
        &|| cancellation.bail_if_cancelled(),
    )
}

fn hold_cached_remap(
    cache_root: &Path,
    key: &str,
    fingerprint: &str,
    cancellation: &CancellationToken,
    missing_seal: MissingSeal,
    check: &impl Fn() -> eyre::Result<()>,
) -> eyre::Result<Option<HeldDependencyRemapJar>> {
    check()?;
    let base = cache_root.join("dependency-remap-v1");
    forge_preparation_cache::adopt_legacy_directory(&base, key, fingerprint, cancellation)?;
    let Some((base, _base_ancestry)) = forge_preparation_cache::hold_existing_directory(&base)?
    else {
        return Ok(None);
    };
    let key_path = base.join(key);
    if !key_path.try_exists()? {
        return Ok(None);
    }
    let lock = base.join(format!("{key}.lock"));
    let read = || -> eyre::Result<Option<HeldDependencyRemapJar>> {
        let Some((key_root, _key_ancestry)) =
            forge_preparation_cache::hold_existing_directory(&key_path)?
        else {
            return Ok(None);
        };
        let held = forge_preparation_cache::held_dependency_remap_entry(
            &key_root,
            fingerprint,
            check,
            missing_seal,
        )?
        .map(|(_, held)| held);
        check()?;
        Ok(held)
    };
    if missing_seal == MissingSeal::Decline {
        let Some(_lock) = ArtifactReadLock::acquire_existing(
            &lock,
            format!("read published remap {key}"),
            cancellation,
        )?
        else {
            return Ok(None);
        };
        return read();
    }
    let _lock = ArtifactLock::acquire_with_cancellation(
        lock,
        format!("runtime dependency remap {key}"),
        cancellation.clone(),
    )?;
    read()
}

fn finish(
    context: &ExecutionContext<'_>,
    key_root: &Path,
    fingerprint: &str,
    produced: &[(&str, PathBuf)],
    consumer_outputs: &[(&str, PathBuf)],
    check: &impl Fn() -> eyre::Result<()>,
) -> eyre::Result<(Option<PathBuf>, bool, bool)> {
    check()?;
    let cancellation = || context.bail_if_cancelled();
    let entry = NfrtPreparationPhase::run("dependency_remap.publish", || {
        forge_preparation_cache::publish_entry(key_root, fingerprint, produced, cancellation)
    })?;
    check()?;
    if let Some(entry) = &entry
        && let Some(held) = forge_preparation_cache::hold_dependency_remap_entry(
            entry,
            fingerprint,
            check,
            MissingSeal::VerifyAndPublish,
        )?
    {
        check()?;
        drop(held);
        return Ok((Some(entry.clone()), true, true));
    }
    let current = if let Some(entry) = &entry {
        forge_preparation_cache::restore_completed(
            entry,
            fingerprint,
            &context.plan.cache_dir,
            consumer_outputs,
            &cancellation,
            "dependency_remap.materialize",
        )?
    } else {
        let consumer_produced = selected_consumer_outputs(produced);
        forge_preparation_cache::materialize_outputs(
            &context.plan.cache_dir,
            &consumer_produced,
            consumer_outputs,
            &cancellation,
            "dependency_remap.materialize",
        )?
    }
    .ok_or_else(|| eyre::eyre!("Cannot materialize complete dependency remap outputs"))?;
    check()?;
    Ok((entry, current, false))
}

fn output_paths(producer: &DependencyDeobfProducer) -> Vec<(&'static str, PathBuf)> {
    vec![
        ("specialsource.jar", producer.specialsource_output.clone()),
        ("remapped.jar", producer.remapped.clone()),
    ]
}

fn selected_consumer_outputs<'a>(outputs: &[(&'a str, PathBuf)]) -> Vec<(&'a str, PathBuf)> {
    // The SpecialSource JAR is an input to the member-constant rewrite in the
    // fresh attempt. Later compile/package consumers read only remapped.jar.
    // A completed store still records and verifies both outputs before a hit.
    outputs
        .iter()
        .filter(|(name, _)| *name == "remapped.jar")
        .cloned()
        .collect()
}

fn held_lookup_with_common_authority(
    key_root: &Path,
    fingerprint: &str,
    common_check: &impl Fn() -> eyre::Result<()>,
    artifact_check: &impl Fn() -> eyre::Result<()>,
) -> eyre::Result<Option<(PathBuf, HeldDependencyRemapJar)>> {
    common_check()?;
    let held = forge_preparation_cache::held_dependency_remap_entry(
        key_root,
        fingerprint,
        artifact_check,
        MissingSeal::VerifyAndPublish,
    )?;
    common_check()?;
    Ok(held)
}

fn decline(
    coordinate: &str,
    reason: &str,
    legacy: impl FnOnce() -> eyre::Result<()>,
) -> eyre::Result<Option<SelectedDependencyRemapEntry>> {
    tracing::info!(
        coordinate,
        reason,
        outcome = "declined",
        "dependency_remap_cache"
    );
    legacy()?;
    Ok(None)
}

fn produce(
    context: &ExecutionContext<'_>,
    producer: &DependencyDeobfProducer,
    mapping: &Path,
    members: &BTreeMap<String, String>,
    key: &str,
    outputs: &[(&str, PathBuf)],
) -> eyre::Result<()> {
    context.bail_if_cancelled()?;
    let diagnostic = context
        .plan
        .cache_dir
        .join("dependencies/remap-work")
        .join(key);
    context.run_dependency_specialsource(
        &producer.artifact,
        super::SpecialSourceOutput::Direct(&outputs[0].1),
        mapping,
        producer.mapping_hash(),
        &producer.coordinate,
        &diagnostic,
    )?;
    context.bail_if_cancelled()?;
    rewrite_srg_member_constants_in_jar(&outputs[0].1, &outputs[1].1, members)?;
    eyre::ensure!(
        outputs.iter().all(|(_, path)| path.is_file()),
        "Incomplete fresh dependency remap"
    );
    Ok(())
}

fn observe(
    producer: &DependencyDeobfProducer,
    key: &str,
    key_root: &Path,
    entry: Option<&Path>,
    outcome: &str,
    stored: bool,
    materialization: &str,
) {
    let materialized_outputs = i32::from(materialization != "held_shared");
    let coordinate = &producer.coordinate;
    let selected_output = if materialization == "held_shared" {
        entry.map_or_else(
            || producer.remapped.clone(),
            |entry| entry.join("payload/remapped.jar"),
        )
    } else {
        producer.remapped.clone()
    };
    // These are already-validated metadata paths. No payload digest/log reread.
    if let Some(entry) = entry.filter(|_| outcome == "reused") {
        tracing::info!(%coordinate, key, outcome, stored_outputs = 2, materialized_outputs,
            store_key_root = %key_root.display(), entry = %entry.display(),
            inputs_receipt = %entry.join("inputs.sha256").display(),
            outputs_manifest = %entry.join("inputs.outputs.json").display(),
            specialsource_project_path = %producer.specialsource_output.display(),
            remapped_output = %selected_output.display(),
            remapped_project_path = %producer.remapped.display(), materialization,
            "dependency_remap_cache");
    } else if let Some(entry) = entry {
        tracing::info!(%coordinate, key, outcome, stored, stored_outputs = 2, materialized_outputs,
            store_key_root = %key_root.display(), entry = %entry.display(),
            inputs_receipt = %entry.join("inputs.sha256").display(),
            outputs_manifest = %entry.join("inputs.outputs.json").display(),
            specialsource_project_path = %producer.specialsource_output.display(),
            remapped_output = %selected_output.display(),
            remapped_project_path = %producer.remapped.display(), materialization,
            "dependency_remap_cache");
    } else {
        tracing::info!(%coordinate, key, outcome, stored, stored_outputs = 2, materialized_outputs,
            store_key_root = %key_root.display(),
            specialsource_project_path = %producer.specialsource_output.display(),
            remapped_output = %selected_output.display(),
            remapped_project_path = %producer.remapped.display(), materialization,
            "dependency_remap_cache");
    }
}

#[cfg(test)]
mod selective_tests {
    use super::*;
    use eyre::Result;
    use std::cell::Cell;
    use std::fs::read;
    use std::fs::write;
    #[test]
    fn held_lookup_checks_common_authority_at_boundaries_and_artifact_inside() -> Result<()> {
        let root = tempfile::tempdir()?;
        let producer = fixture_dir(&root.path().join("producer"))?;
        let outputs = vec![
            ("specialsource.jar", producer.join("specialsource.jar")),
            ("remapped.jar", producer.join("remapped.jar")),
        ];
        write(&outputs[0].1, b"intermediate-only")?;
        write(&outputs[1].1, b"compiled-consumer")?;
        let key = fixture_dir(&root.path().join("key"))?;
        forge_preparation_cache::publish_entry(&key, "pair-fixture", &outputs, || Ok(()))?
            .ok_or_else(|| eyre::eyre!("fixture publication unavailable"))?;
        let common = Cell::new(0);
        let artifact = Cell::new(0);
        let held = held_lookup_with_common_authority(
            &key,
            "pair-fixture",
            &|| {
                common.set(common.get() + 1);
                Ok(())
            },
            &|| {
                artifact.set(artifact.get() + 1);
                Ok(())
            },
        )?;
        assert!(held.is_some());
        assert_eq!(common.get(), 2);
        assert!(artifact.get() >= 2);
        drop(held);

        let calls = Cell::new(0);
        let rejected = held_lookup_with_common_authority(
            &key,
            "pair-fixture",
            &|| {
                calls.set(calls.get() + 1);
                eyre::ensure!(calls.get() == 1, "common authority changed after lookup");
                Ok(())
            },
            &|| Ok(()),
        );
        drop(rejected.unwrap_err());
        assert_eq!(calls.get(), 2);
        Ok(())
    }

    fn fixture_dir(path: &Path) -> Result<PathBuf> {
        let (path, _lease) = forge_preparation_cache::make_held_directory(path)?
            .ok_or_else(|| eyre::eyre!("fixture directory unavailable"))?;
        Ok(path)
    }

    #[test]
    fn verified_pair_materializes_only_the_consumed_remap() -> Result<()> {
        let root = tempfile::tempdir()?;
        let producer = fixture_dir(&root.path().join("producer"))?;
        let output_payloads = vec![
            ("specialsource.jar", producer.join("specialsource.jar")),
            ("remapped.jar", producer.join("remapped.jar")),
        ];
        write(&output_payloads[0].1, b"intermediate-only")?;
        write(&output_payloads[1].1, b"compiled-consumer")?;
        let key = fixture_dir(&root.path().join("key"))?;
        let entry =
            forge_preparation_cache::publish_entry(&key, "pair-fixture", &output_payloads, || {
                Ok(())
            })?
            .ok_or_else(|| eyre::eyre!("fixture pair publication unavailable"))?;
        let project = fixture_dir(&root.path().join("project"))?;
        let destinations = vec![
            ("specialsource.jar", project.join("specialsource.jar")),
            ("remapped.jar", project.join("remapped.jar")),
        ];
        let consumed = selected_consumer_outputs(&destinations);
        assert_eq!(consumed.len(), 1);
        assert_eq!(consumed[0].0, "remapped.jar");
        assert_eq!(
            forge_preparation_cache::restore_completed(
                &entry,
                "pair-fixture",
                &project,
                &consumed,
                &|| Ok(()),
                "dependency_remap.fixture_selective",
            )?,
            Some(false)
        );
        assert!(!destinations[0].1.exists());
        assert_eq!(read(&destinations[1].1)?, b"compiled-consumer");

        // A partial selection must still reject corruption in the omitted
        // stored intermediate, before trusting the remapped output.
        write(entry.join("payload/specialsource.jar"), b"corrupt")?;
        let second = fixture_dir(&root.path().join("second"))?;
        let second_outputs = vec![
            ("specialsource.jar", second.join("specialsource.jar")),
            ("remapped.jar", second.join("remapped.jar")),
        ];
        assert!(
            forge_preparation_cache::restore_completed(
                &entry,
                "pair-fixture",
                &second,
                &selected_consumer_outputs(&second_outputs),
                &|| Ok(()),
                "dependency_remap.fixture_selective",
            )?
            .is_none()
        );
        assert!(second_outputs.iter().all(|(_, path)| !path.exists()));
        Ok(())
    }

    #[test]
    fn declined_publication_still_materializes_the_consumed_remap() -> Result<()> {
        let root = tempfile::tempdir()?;
        let producer = fixture_dir(&root.path().join("producer"))?;
        let project = fixture_dir(&root.path().join("project"))?;
        let output_payloads = vec![
            ("specialsource.jar", producer.join("specialsource.jar")),
            ("remapped.jar", producer.join("remapped.jar")),
        ];
        write(&output_payloads[0].1, b"intermediate-only")?;
        write(&output_payloads[1].1, b"compiled-consumer")?;
        let destinations = vec![
            ("specialsource.jar", project.join("specialsource.jar")),
            ("remapped.jar", project.join("remapped.jar")),
        ];
        assert_eq!(
            forge_preparation_cache::materialize_outputs(
                &project,
                &selected_consumer_outputs(&output_payloads),
                &selected_consumer_outputs(&destinations),
                &|| Ok(()),
                "dependency_remap.fixture_selective",
            )?,
            Some(false)
        );
        assert!(!destinations[0].1.exists());
        assert_eq!(read(&destinations[1].1)?, b"compiled-consumer");
        Ok(())
    }
}
