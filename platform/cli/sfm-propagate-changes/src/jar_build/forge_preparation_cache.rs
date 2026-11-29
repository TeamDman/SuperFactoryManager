//! Trusted-local reuse of completed Forge dependency transformations.
//! Project namespaces, source checks and runtime/JAR consumers remain unchanged.
//! Entries are immutable once recorded. Incomplete/damaged entries are retained;
//! a later successful production gets another bounded entry, never an overwrite.

use crate::cancellation::CancellationToken;
use crate::jar_build::forge_cache_recipe::forge_slot;
use std::fmt;
use std::io::Error as IoError;
use std::io::ErrorKind;
use std::path::Component;
#[path = "held_forge_at_transport.rs"]
mod at_transport;
#[path = "held_forge_preparation_outputs.rs"]
mod held_outputs;
#[path = "forge_preparation_inputs.rs"]
mod inputs;
#[path = "managed_remap_receipt.rs"]
pub(super) mod managed_remap_receipt;
#[path = "remap_cache_audit.rs"]
mod remap_cache_audit;
pub(super) use remap_cache_audit::RemapAuditSummary;
pub(crate) use remap_cache_audit::audit_forge_cache;
pub(super) use remap_cache_audit::audit_managed_remaps;
pub(crate) use remap_cache_audit::invalidate_forge_cache;
#[cfg(test)]
#[path = "dependency_remap_cache_tests.rs"]
mod remap_tests;
#[cfg(test)]
#[path = "forge_preparation_cache_tests.rs"]
mod tests;

use super::super::nfrt_preparation_phase::NfrtPreparationPhase;
use super::ArtifactLock;
use super::BuildPlan;
use super::ExecutionContext;
use super::LoaderToolchainKind;
use super::project_compilation_cache;
use crate::source_projection::checked_path::checked_directory;
use crate::source_projection::core_input_leases::DirectoryLeases;
use crate::source_projection::core_input_leases::MAX_DIRECTORY_LEASES;
use at_transport::HeldForgeAtTransport;
use held_outputs::HeldForgePreparationOutputs;
#[cfg(windows)]
pub(super) use inputs::AT_OUTPUT;
pub(super) use inputs::DependencyRemapArtifactInputs;
pub(super) use inputs::ForgePreparationInputs;
#[cfg(windows)]
pub(super) use inputs::clean_environment;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

const MAX_COMPLETED_ENTRIES: usize = 32;
// Interrupted old publishers can leave entry-shaped directories without a
// receipt. They must not permanently exhaust the completed-entry allowance,
// but scanning an unbounded number of foreign/partial directories is unsafe.
const MAX_ENTRY_DIRECTORIES: usize = 256;

// A validated immutable Forge export held throughout all build consumers.
pub(super) struct HeldForgeDevJar {
    path: PathBuf,
    _outputs: HeldForgePreparationOutputs,
}

/// A validated preparation entry whose immutable payload is consumed directly.
/// Keep the open files and their ancestor leases until the build context exits.
pub(super) struct HeldSharedPreparation {
    kind: &'static str,
    paths: Vec<(&'static str, PathBuf)>,
    _outputs: HeldForgePreparationOutputs,
}

impl HeldSharedPreparation {
    pub(super) fn path(&self, kind: &str, name: &str) -> Option<&Path> {
        (self.kind == kind)
            .then(|| self.paths.iter().find(|(candidate, _)| *candidate == name))
            .flatten()
            .map(|(_, path)| dunce::simplified(path))
    }
}

fn record_shared_paths(
    context: &ExecutionContext<'_>,
    held: &HeldSharedPreparation,
) -> eyre::Result<()> {
    context
        .held_shared_preparation
        .lock()
        .map_err(|_poisoned| eyre::eyre!("Shared preparation hold poisoned"))?
        .extend(held.paths.iter().map(|(name, path)| {
            (
                held.kind.to_owned(),
                (*name).to_owned(),
                held.path(held.kind, name).unwrap_or(path).to_path_buf(),
            )
        }));
    Ok(())
}

/// A completed two-output remap entry held while its JAR is read directly.
/// A complete receipt is checked before the selected payload and ancestors are held.
pub(super) struct HeldDependencyRemapJar {
    path: PathBuf,
    _outputs: HeldForgePreparationOutputs,
}

impl HeldDependencyRemapJar {
    pub(super) fn path(&self) -> &Path {
        dunce::simplified(&self.path)
    }
}

impl fmt::Debug for HeldDependencyRemapJar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HeldDependencyRemapJar")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

pub(super) fn hold_dependency_remap_entry(
    entry: &Path,
    fingerprint: &str,
    check: &impl Fn() -> eyre::Result<()>,
    seal: managed_remap_receipt::MissingSeal,
) -> eyre::Result<Option<HeldDependencyRemapJar>> {
    check()?;
    let payload = entry.join("payload");
    let path = payload.join("remapped.jar");
    // The first full check publishes a seal in this entry. Do it before
    // opening the directory reader leases, which correctly deny that write.
    if !managed_remap_receipt::matches_receipt(entry, fingerprint, check, seal)? {
        return Ok(None);
    }
    let held =
        match HeldForgePreparationOutputs::open_paths(&[("remapped.jar", path.clone())], check) {
            Ok(Some(held)) => held,
            Ok(None) => return Ok(None),
            Err(error) => {
                check()?;
                tracing::debug!(%error, "Dependency remap reader admission miss");
                return Ok(None);
            }
        };
    check()?;
    Ok(Some(HeldDependencyRemapJar {
        path,
        _outputs: held,
    }))
}

pub(super) fn held_dependency_remap_entry(
    key_root: &Path,
    fingerprint: &str,
    check: &impl Fn() -> eyre::Result<()>,
    seal: managed_remap_receipt::MissingSeal,
) -> eyre::Result<Option<(PathBuf, HeldDependencyRemapJar)>> {
    let Some(entries) = entry_directories(key_root)? else {
        return Ok(None);
    };
    for entry in entries {
        if let Some(held) = hold_dependency_remap_entry(&entry, fingerprint, check, seal)? {
            return Ok(Some((entry, held)));
        }
    }
    Ok(None)
}

pub(super) fn hold_shared_preparation(
    key_root: &Path,
    fingerprint: &str,
    kind: &'static str,
    names: &[&'static str],
    check: &impl Fn() -> eyre::Result<()>,
) -> eyre::Result<Option<HeldSharedPreparation>> {
    let Some(entries) = entry_directories(key_root)? else {
        return Ok(None);
    };
    for entry in entries {
        check()?;
        let payload = entry.join("payload");
        let paths = names
            .iter()
            .map(|name| (*name, payload.join(name)))
            .collect::<Vec<_>>();
        let outputs = match HeldForgePreparationOutputs::open_paths(&paths, check) {
            Ok(Some(outputs)) => outputs,
            Ok(None) => continue,
            Err(error) => {
                check()?;
                tracing::debug!(%error, "Shared preparation reader admission miss");
                continue;
            }
        };
        if project_compilation_cache::completed_payload(&entry, fingerprint)? {
            return Ok(Some(HeldSharedPreparation {
                kind,
                paths,
                _outputs: outputs,
            }));
        }
    }
    Ok(None)
}

impl fmt::Debug for HeldForgeDevJar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HeldForgeDevJar")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl HeldForgeDevJar {
    pub(super) fn path(&self) -> &Path {
        // The held handle and ancestry may use Win32's extended spelling,
        // which Java 17 does not accept as a classpath entry. Keep the hold
        // on the same file while exposing its ordinary path to javac and run.
        dunce::simplified(&self.path)
    }
}

/// Runtime has a separate execution context from the preceding compile. Reopen
/// the same complete entry under a fresh reader hold before deriving its run
/// JAR; that derivative is private and outlives this short source read.
pub(super) fn hold_dev_jar_for_run(
    context: &ExecutionContext<'_>,
) -> eyre::Result<Option<HeldForgeDevJar>> {
    if !eligible(context) || context.plan.refresh {
        return Ok(None);
    }
    let Some(inputs) = ForgePreparationInputs::prepare(context, "forge")? else {
        return Ok(None);
    };
    let base = store_base_path(context, "forge")?;
    let fingerprint = inputs.fingerprint();
    let key = forge_slot(
        context.plan.minecraft_version.as_str(),
        &context.plan.loader_toolchain.base_coordinate,
    );
    adopt_legacy_directory(&base, &key, fingerprint, &context.cancellation_token)?;
    let Some((base, _base_ancestry)) = hold_existing_directory(&base)? else {
        return Ok(None);
    };
    let outputs = output_paths(context, "forge")?;
    let mappings = selected_restore_outputs("forge", false, &outputs)
        .into_iter()
        .filter(|(name, _)| *name != "dev_compile.jar")
        .collect::<Vec<_>>();
    let direct_mappings = context.forge_mapping_path("srg_to_official.tsrg")?
        != outputs
            .iter()
            .find(|(name, _)| *name == "srg_to_official.tsrg")
            .ok_or_else(|| {
                eyre::eyre!("Forge preparation has no srg_to_official mapping output role")
            })?
            .1;
    let mappings = if direct_mappings {
        &[][..]
    } else {
        mappings.as_slice()
    };
    let held = restore_held_dev_jar(
        &base.join(&key),
        fingerprint,
        &context.plan.cache_dir,
        mappings,
        &|| context.bail_if_cancelled(),
    )?;
    inputs.recheck(context)?;
    Ok(held)
}

/// Runtime uses a new context. Re-admit both immutable entries and retain the
/// thread-bound leases through the entire launch, including remap consumers.
pub(super) fn hold_preparation_for_run(
    context: &ExecutionContext<'_>,
) -> eyre::Result<(Option<HeldSharedPreparation>, Option<HeldSharedPreparation>)> {
    if !eligible(context) || context.plan.refresh {
        return Ok((None, None));
    }
    let mut holds = Vec::new();
    for (kind, names) in [
        (
            "mcp",
            &["patched_sources.jar", "merged_mappings.tsrg", "renamed.jar"][..],
        ),
        (
            "forge",
            &["srg_to_official.tsrg", "official_to_srg.tsrg"][..],
        ),
    ] {
        let Some(inputs) = ForgePreparationInputs::prepare(context, kind)? else {
            break;
        };
        let base = store_base_path(context, kind)?;
        let key = forge_slot(
            context.plan.minecraft_version.as_str(),
            &context.plan.loader_toolchain.base_coordinate,
        );
        adopt_legacy_directory(
            &base,
            &key,
            inputs.fingerprint(),
            &context.cancellation_token,
        )?;
        let Some((base, _ancestry)) = hold_existing_directory(&base)? else {
            break;
        };
        let held =
            hold_shared_preparation(&base.join(&key), inputs.fingerprint(), kind, names, &|| {
                context.bail_if_cancelled()
            })?;
        inputs.recheck(context)?;
        let Some(held) = held else { break };
        record_shared_paths(context, &held)?;
        holds.push(held);
    }
    let mut holds = holds.into_iter();
    Ok((holds.next(), holds.next()))
}

pub(super) fn eligible(context: &ExecutionContext<'_>) -> bool {
    context.plan.identity.is_catalog_owned()
        && context.plan.loader_toolchain.kind != LoaderToolchainKind::NeoGradleUserdev
}

fn force_fresh_preparation(refresh: bool, rebuild_shared_mcp: bool, kind: &str) -> bool {
    refresh || (rebuild_shared_mcp && kind == "mcp")
}

fn restore_preparation(
    context: &ExecutionContext<'_>,
    kind: &str,
    materialize_sources: bool,
    key_root: &Path,
    fingerprint: &str,
    materialized_outputs: &[(&'static str, PathBuf)],
) -> eyre::Result<(bool, Option<HeldForgeDevJar>, Option<HeldSharedPreparation>)> {
    let retain_dev_jar = kind == "forge" && !materialize_sources;
    let mut shared = None;
    let force_fresh =
        force_fresh_preparation(context.plan.refresh, context.plan.rebuild_shared_mcp, kind);
    let (reused, held_dev_jar) = if force_fresh {
        (false, None)
    } else if kind == "mcp" && !materialize_sources {
        shared = hold_shared_preparation(
            key_root,
            fingerprint,
            "mcp",
            &["patched_sources.jar", "merged_mappings.tsrg", "renamed.jar"],
            &|| context.bail_if_cancelled(),
        )?;
        (shared.is_some(), None)
    } else if retain_dev_jar {
        shared = hold_shared_preparation(
            key_root,
            fingerprint,
            "forge",
            &["srg_to_official.tsrg", "official_to_srg.tsrg"],
            &|| context.bail_if_cancelled(),
        )?;
        let held = if shared.is_some() {
            NfrtPreparationPhase::run("forge_preparation.reuse", || {
                restore_held_dev_jar(key_root, fingerprint, &context.plan.cache_dir, &[], &|| {
                    context.bail_if_cancelled()
                })
            })?
        } else {
            None
        };
        if held.is_none() {
            shared = None;
        }
        (held.is_some(), held)
    } else {
        let reused = NfrtPreparationPhase::run("forge_preparation.reuse", || {
            restore(
                key_root,
                fingerprint,
                &context.plan.cache_dir,
                materialized_outputs,
                || context.bail_if_cancelled(),
            )
        })?;
        (reused, None)
    };
    Ok((reused, held_dev_jar, shared))
}

fn record_reused_preparation(
    context: &ExecutionContext<'_>,
    kind: &str,
    key: &str,
    retain_dev_jar: bool,
    materialized_outputs: Vec<(&'static str, PathBuf)>,
    held_dev_jar: Option<&HeldForgeDevJar>,
    shared: Option<&HeldSharedPreparation>,
) -> eyre::Result<()> {
    tracing::info!(
        kind,
        key,
        outcome = "reused",
        held_dev_jar = retain_dev_jar,
        "forge_dependency_preparation"
    );
    let mut node_outputs = if let Some(held) = shared {
        held.paths.clone()
    } else {
        materialized_outputs
    };
    if let Some(held) = shared {
        record_shared_paths(context, held)?;
    }
    if let Some(held) = held_dev_jar {
        let path = held.path().to_path_buf();
        *context
            .held_forge_dev_jar_path
            .lock()
            .map_err(|_poisoned| eyre::eyre!("Forge dev JAR path poisoned"))? = Some(path.clone());
        node_outputs.push(("dev_compile.jar", path));
    }
    write_cached_node(context, kind, &node_outputs)?;
    Ok(())
}

pub(super) fn execute(
    context: &ExecutionContext<'_>,
    kind: &str,
    materialize_sources: bool,
    legacy: impl FnOnce() -> eyre::Result<()>,
    fresh: impl FnOnce(Option<&Path>) -> eyre::Result<()>,
) -> eyre::Result<(
    Option<HeldForgeDevJar>,
    Option<HeldSharedPreparation>,
    Option<ForgePreparationInputs>,
)> {
    let forced_mcp = context.plan.rebuild_shared_mcp && kind == "mcp";
    let inputs = NfrtPreparationPhase::run("forge_preparation.input_admission", || {
        ForgePreparationInputs::prepare(context, kind)
    })?;
    let Some(inputs) = inputs else {
        eyre::ensure!(
            !forced_mcp,
            "forced MCP rebuild requires checked input admission"
        );
        tracing::info!(
            kind,
            reason = "input_capability",
            "forge_preparation_cache_declined"
        );
        legacy()?;
        return Ok((None, None, None));
    };
    let base = store_base_path(context, kind)?;
    let fingerprint = inputs.fingerprint();
    let key = forge_slot(
        context.plan.minecraft_version.as_str(),
        &context.plan.loader_toolchain.base_coordinate,
    );
    adopt_legacy_directory(&base, &key, fingerprint, &context.cancellation_token)?;
    let Some((base, _base_ancestry)) = make_held_directory(&base)? else {
        eyre::ensure!(!forced_mcp, "forced MCP rebuild requires held shared store");
        tracing::info!(
            kind,
            reason = "store_ancestry",
            "forge_preparation_cache_declined"
        );
        legacy()?;
        return Ok((None, None, None));
    };
    let _lock = ArtifactLock::acquire_with_cancellation(
        base.join(format!("{key}.lock")),
        format!("{kind} dependency preparation {key}"),
        context.cancellation_token.clone(),
    )?;
    inputs.recheck(context)?;
    let Some((key_root, _key_ancestry)) = make_held_directory(&base.join(&key))? else {
        eyre::ensure!(
            !forced_mcp,
            "forced MCP rebuild requires held key directory"
        );
        tracing::info!(
            kind,
            reason = "key_ancestry",
            "forge_preparation_cache_declined"
        );
        legacy()?;
        return Ok((None, None, None));
    };
    let outputs = output_paths(context, kind)?;
    let retain_dev_jar = kind == "forge" && !materialize_sources;
    let restore_outputs = selected_restore_outputs(kind, materialize_sources, &outputs);
    let materialized_outputs = if retain_dev_jar {
        restore_outputs
            .iter()
            .filter(|(name, _)| *name != "dev_compile.jar")
            .cloned()
            .collect::<Vec<_>>()
    } else {
        restore_outputs.clone()
    };
    let (reused, held_dev_jar, shared) = restore_preparation(
        context,
        kind,
        materialize_sources,
        &key_root,
        fingerprint,
        &materialized_outputs,
    )?;
    inputs.recheck(context)?;
    if reused {
        record_reused_preparation(
            context,
            kind,
            &key,
            retain_dev_jar,
            materialized_outputs,
            held_dev_jar.as_ref(),
            shared.as_ref(),
        )?;
        return Ok((held_dev_jar, shared, Some(inputs)));
    }
    let inputs = ForgePreparationInputs::capture_for_producer(context, kind, fingerprint)?
        .ok_or_else(|| eyre::eyre!("Forge producer inputs unavailable for {kind}"))?;
    produce_preparation(context, kind, &key_root, &inputs, &outputs, legacy, fresh)?;
    Ok((None, None, None))
}

fn produce_preparation(
    context: &ExecutionContext<'_>,
    kind: &str,
    key_root: &Path,
    inputs: &ForgePreparationInputs,
    outputs: &[(&'static str, PathBuf)],
    legacy: impl FnOnce() -> eyre::Result<()>,
    fresh: impl FnOnce(Option<&Path>) -> eyre::Result<()>,
) -> eyre::Result<()> {
    let forced_mcp = context.plan.rebuild_shared_mcp && kind == "mcp";
    let fingerprint = inputs.fingerprint();
    let key = key_root
        .file_name()
        .and_then(|leaf| leaf.to_str())
        .unwrap_or(kind);
    // Never turn an old existence-only project hit into a new validated entry.
    // This route deliberately invokes the original producer with that hit disabled.
    let at = if let Some(bytes) = inputs.at_bytes() {
        let Some(at) = HeldForgeAtTransport::capture(bytes)? else {
            tracing::info!(
                kind,
                reason = "at_transport",
                "forge_preparation_cache_declined"
            );
            legacy()?;
            return Ok(());
        };
        Some(at)
    } else {
        None
    };
    inputs.recheck(context)?;
    NfrtPreparationPhase::run("forge_preparation.fresh", || {
        fresh(at.as_ref().map(HeldForgeAtTransport::path))
    })?;
    inputs.recheck(context)?;
    let stored = NfrtPreparationPhase::run("forge_preparation.publish", || {
        publish(key_root, fingerprint, outputs, || {
            context.bail_if_cancelled()
        })
    })?;
    inputs.recheck(context)?;
    eyre::ensure!(
        !forced_mcp || stored,
        "forced MCP rebuild did not publish a checked shared entry"
    );
    tracing::info!(
        kind,
        key,
        outcome = "fresh",
        stored,
        "forge_dependency_preparation"
    );
    Ok(())
}

fn restore_held_dev_jar(
    key_root: &Path,
    fingerprint: &str,
    project: &Path,
    mappings: &[(&str, PathBuf)],
    check: &impl Fn() -> eyre::Result<()>,
) -> eyre::Result<Option<HeldForgeDevJar>> {
    eyre::ensure!(
        mappings.iter().all(|(name, _)| *name != "dev_compile.jar"),
        "Held Forge dev JAR must not be copied into a project"
    );
    let Some(entries) = entry_directories(key_root)? else {
        return Ok(None);
    };
    for entry in entries {
        check()?;
        let path = entry.join("payload").join("dev_compile.jar");
        let held = match HeldForgePreparationOutputs::open_paths(
            &[("dev_compile.jar", path.clone())],
            check,
        ) {
            Ok(Some(held)) => held,
            Ok(None) => continue,
            Err(error) => {
                check()?;
                tracing::debug!(%error, "Forge dev JAR admission miss");
                continue;
            }
        };
        // Retain the selected file through compile, package and run.
        let valid = if mappings.is_empty() {
            project_compilation_cache::completed_payload(&entry, fingerprint)?
        } else {
            restore_completed(
                &entry,
                fingerprint,
                project,
                mappings,
                check,
                "forge_preparation.materialize",
            )?
            .is_some()
        };
        if valid {
            return Ok(Some(HeldForgeDevJar {
                path,
                _outputs: held,
            }));
        }
    }
    Ok(None)
}

fn store_base_path(context: &ExecutionContext<'_>, kind: &str) -> eyre::Result<PathBuf> {
    eyre::ensure!(
        matches!(kind, "mcp" | "forge"),
        "Unsupported preparation kind"
    );
    let root = preparation_root_for_plan(context.plan);
    Ok(root.join("forge-preparation-v1").join(kind))
}

fn output_paths(
    context: &ExecutionContext<'_>,
    kind: &str,
) -> eyre::Result<Vec<(&'static str, PathBuf)>> {
    let mc = context.plan.minecraft_version.as_str();
    let root = &context.plan.cache_dir;
    Ok(match kind {
        "mcp" => {
            let root = root.join("mcp").join(mc).join("joined");
            vec![
                (
                    "patched_sources.jar",
                    root.join("patch/joined-patched-sources.jar"),
                ),
                (
                    "merged_mappings.tsrg",
                    root.join("mergeMappings/output.tsrg"),
                ),
                ("renamed.jar", root.join("rename/output.jar")),
            ]
        }
        "forge" => {
            let root = root.join("forge").join(mc);
            vec![
                (
                    "official_sources.jar",
                    root.join("sources/combined-official.jar"),
                ),
                (
                    "deobfuscated_sources.jar",
                    root.join("sources/combined-deobfuscated.jar"),
                ),
                (
                    "srg_to_official.tsrg",
                    root.join("mappings/srg_to_official.tsrg"),
                ),
                (
                    "official_to_srg.tsrg",
                    root.join("mappings/official_to_srg.tsrg"),
                ),
                ("dev_compile.jar", root.join("classes/dev-compile.jar")),
            ]
        }
        _ => { eyre::bail!("Unsupported preparation kind"); },
    })
}

fn selected_restore_outputs(
    kind: &str,
    materialize_sources: bool,
    outputs: &[(&'static str, PathBuf)],
) -> Vec<(&'static str, PathBuf)> {
    // A completed store entry and its full receipt are still checked. These
    // two leaves are only consumed by explicit source-output requests; the
    // ordinary compile, package and run paths read the mappings and dev JAR.
    outputs
        .iter()
        .filter(|(name, _)| {
            kind != "forge"
                || materialize_sources
                || !matches!(*name, "official_sources.jar" | "deobfuscated_sources.jar")
        })
        .cloned()
        .collect()
}

fn write_cached_node(
    context: &ExecutionContext<'_>,
    kind: &str,
    outputs: &[(&str, PathBuf)],
) -> eyre::Result<()> {
    let id = if kind == "mcp" {
        "execute-mcp-config-joined"
    } else {
        "execute-forge-userdev"
    };
    context.write_node_state(
        id,
        &["verified local dependency production"],
        &outputs
            .iter()
            .map(|(_, path)| path.clone())
            .collect::<Vec<_>>(),
        "cached",
    )
}

fn entry_directories(key_root: &Path) -> eyre::Result<Option<Vec<PathBuf>>> {
    if !key_root.try_exists()? {
        return Ok(None);
    }
    checked_directory(key_root)?;
    let mut entries = Vec::new();
    for item in fs::read_dir(key_root)? {
        let item = item?;
        let name = item.file_name();
        let Some(name) = name.to_str() else {
            return Ok(None);
        };
        if !name.starts_with("entry-")
            || name.len() > 96
            || name.len() <= 6
            || !name[6..]
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Ok(None);
        }
        let path = item.path();
        checked_directory(&path)?;
        entries.push(path);
        if entries.len() > MAX_ENTRY_DIRECTORIES {
            return Ok(None);
        }
    }
    entries.sort();
    Ok(Some(entries))
}

pub(super) fn restore(
    key_root: &Path,
    fingerprint: &str,
    project: &Path,
    outputs: &[(&str, PathBuf)],
    check: impl Fn() -> eyre::Result<()>,
) -> eyre::Result<bool> {
    Ok(restore_entry(
        key_root,
        fingerprint,
        project,
        outputs,
        check,
        "forge_preparation.materialize",
    )?
    .is_some())
}

pub(super) fn restore_entry(
    key_root: &Path,
    fingerprint: &str,
    project: &Path,
    outputs: &[(&str, PathBuf)],
    check: impl Fn() -> eyre::Result<()>,
    phase: &'static str,
) -> eyre::Result<Option<(PathBuf, bool)>> {
    check()?;
    let Some(entries) = entry_directories(key_root)? else {
        return Ok(None);
    };
    for entry in entries {
        if let Some(current) =
            restore_completed(&entry, fingerprint, project, outputs, &check, phase)?
        {
            return Ok(Some((entry, current)));
        }
    }
    Ok(None)
}

// A fresh producer materializes its exact completed entry, rather than selecting
// a prior same-key history entry. Both payload leaves are admitted before verify.
pub(super) fn restore_completed(
    entry: &Path,
    fingerprint: &str,
    project: &Path,
    outputs: &[(&str, PathBuf)],
    check: &impl Fn() -> eyre::Result<()>,
    phase: &'static str,
) -> eyre::Result<Option<bool>> {
    check()?;
    let payload = entry.join("payload");
    let held = match HeldForgePreparationOutputs::open(
        &payload,
        outputs.iter().map(|(name, _)| *name),
        check,
    ) {
        Ok(Some(held)) => held,
        Ok(None) => return Ok(None),
        Err(error) => {
            check()?;
            tracing::debug!(%error, "Dependency preparation export admission miss");
            return Ok(None);
        }
    };
    if !project_compilation_cache::completed_payload(entry, fingerprint)? {
        return Ok(None);
    }
    NfrtPreparationPhase::run(phase, || copy_or_compare(&held, project, outputs, check))
}

pub(super) fn publish(
    key_root: &Path,
    fingerprint: &str,
    outputs: &[(&str, PathBuf)],
    check: impl Fn() -> eyre::Result<()>,
) -> eyre::Result<bool> {
    Ok(publish_entry(key_root, fingerprint, outputs, check)?.is_some())
}

pub(super) fn publish_entry(
    key_root: &Path,
    fingerprint: &str,
    outputs: &[(&str, PathBuf)],
    check: impl Fn() -> eyre::Result<()>,
) -> eyre::Result<Option<PathBuf>> {
    check()?;
    // Retained history is bounded; no old evidence is removed to make room.
    let Some(entries) = entry_directories(key_root)? else {
        return Ok(None);
    };
    let completed =
        entries.iter().try_fold(0_usize, |count, entry| {
            match fs::symlink_metadata(entry.join("inputs.sha256")) {
                Ok(_) => Ok(count + 1),
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(count),
                Err(error) => Err(error),
            }
        })?;
    if entries.len() >= MAX_ENTRY_DIRECTORIES || completed >= MAX_COMPLETED_ENTRIES {
        return Ok(None);
    }
    let Some(held) = HeldForgePreparationOutputs::open_paths(outputs, &check)? else {
        return Ok(None);
    };
    check()?;
    // A failed or cancelled publication owns only this new staging directory.
    // Keep it as durable history only after the receipt is complete.
    let staging = tempfile::Builder::new()
        .prefix("entry-")
        .tempdir_in(key_root)?;
    let entry = staging.path().to_path_buf();
    let Some((entry, _entry_ancestry)) = make_held_directory(&entry)? else {
        return Ok(None);
    };
    let payload = make_directory(&entry.join("payload"))?;
    let destinations = outputs
        .iter()
        .map(|(name, _)| (*name, payload.join(name)))
        .collect::<Vec<_>>();
    if !held.copy_to(&entry, &destinations, &check)? {
        return Ok(None);
    }
    let copied = HeldForgePreparationOutputs::open_paths(&destinations, &check)?
        .ok_or_else(|| eyre::eyre!("Cannot hold recorded dependency outputs"))?;
    eyre::ensure!(
        held.content_matches(&copied, &check)?,
        "Recorded dependency bytes differ"
    );
    project_compilation_cache::record(
        &entry,
        &entry.join("inputs.sha256"),
        fingerprint,
        &[("payload", &payload)],
        &check,
    )?;
    check()?;
    let retained = staging.keep();
    eyre::ensure!(retained == entry, "Publication staging path changed");
    Ok(Some(entry))
}

fn make_directory(path: &Path) -> eyre::Result<PathBuf> {
    make_held_directory(path)?
        .map(|(path, _guard)| path)
        .ok_or_else(|| eyre::eyre!("Preparation directory lease unavailable"))
}

/// Older stores named a directory with its producer fingerprint. The original entry
/// manifests keep that fingerprint, so multiple generations can share this named slot.
pub(super) fn adopt_legacy_directory(
    base: &Path,
    slot: &str,
    fingerprint: &str,
    cancel: &CancellationToken,
) -> eyre::Result<()> {
    use crate::jar_build::forge_cache_recipe::valid_store_directory;
    use crate::jar_build::local_dependency_cache::lease_artifact_ancestors;
    let digest = fingerprint
        .strip_prefix("sha256:")
        .ok_or_else(|| eyre::eyre!("Missing Forge producer digest"))?;
    eyre::ensure!(
        valid_store_directory(slot)
            && digest.len() == 64
            && digest.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid Forge cache directory"
    );
    let old = base.join(digest);
    if !old.try_exists()? || digest == slot {
        return Ok(());
    }
    let _ancestry = lease_artifact_ancestors(base)?;
    let _legacy = ArtifactLock::acquire_with_cancellation(
        base.join(format!("{digest}.lock")),
        format!("migrate {digest}"),
        cancel.clone(),
    )?;
    let _named = ArtifactLock::acquire_with_cancellation(
        base.join(format!("{slot}.lock")),
        format!("migrate {slot}"),
        cancel.clone(),
    )?;
    if !old.try_exists()? {
        return Ok(());
    }
    checked_directory(&old)?;
    let destination = base.join(slot);
    // Windows allows creating a sibling while the store is leased read-only. Renaming
    // the whole legacy directory would request write access to that same store.
    match fs::create_dir(&destination) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error.into()),
    }
    checked_directory(&destination)?;
    for item in fs::read_dir(&old)? {
        cancel.bail_if_cancelled()?;
        let item = item?;
        let source = checked_directory(&item.path())?;
        let name = item.file_name();
        eyre::ensure!(
            name.to_str().is_some_and(|s| s.starts_with("entry-")
                && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')),
            "Unexpected legacy Forge cache member"
        );
        let mut selected = destination.join(&name);
        if selected.try_exists()? {
            selected =
                destination.join(format!("entry-migrated-{:032x}", rand::random::<u128>()));
        }
        fs::rename(&source, &selected)?;
    }
    fs::remove_dir(&old)?;
    tracing::info!(old = digest, new = slot, "Migrated Forge dependency cache");
    Ok(())
}

pub(super) fn make_held_directory(path: &Path) -> eyre::Result<Option<(PathBuf, DirectoryLeases)>> {
    hold_directory(path, true)
}

pub(super) fn hold_existing_directory(
    path: &Path,
) -> eyre::Result<Option<(PathBuf, DirectoryLeases)>> {
    hold_directory(path, false)
}

fn hold_directory(path: &Path, create: bool) -> eyre::Result<Option<(PathBuf, DirectoryLeases)>> {
    eyre::ensure!(
        path.is_absolute()
            && !path
                .components()
                .any(|c| matches!(c, Component::CurDir | Component::ParentDir)),
        "Unsafe preparation directory"
    );
    if path.ancestors().count() > MAX_DIRECTORY_LEASES {
        return Ok(None);
    }
    let mut missing = Vec::new();
    let mut existing = path;
    while !existing.try_exists()? {
        if !create {
            return Ok(None);
        }
        missing.push(existing.to_path_buf());
        existing = existing
            .parent()
            .ok_or_else(|| eyre::eyre!("No existing preparation ancestor"))?;
    }
    checked_directory(existing)?;
    let mut ancestry = DirectoryLeases::default();
    if ancestry
        .prepare_if_available(existing, "preparation-reserved-leaf")?
        .is_none()
    {
        return Ok(None);
    }
    for directory in missing.into_iter().rev() {
        match fs::create_dir(&directory) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
        if ancestry
            .prepare_if_available(&directory, "preparation-reserved-leaf")?
            .is_none()
        {
            return Ok(None);
        }
    }
    Ok(Some((checked_directory(path)?, ancestry)))
}

pub(super) fn preparation_root(minecraft: &Path, derived: Option<&Path>) -> PathBuf {
    derived.map_or_else(|| minecraft.join("build/sfm-toolchain"), Path::to_path_buf)
}

pub(super) fn preparation_root_for_plan(plan: &BuildPlan) -> PathBuf {
    if let Some(derived) = plan.derived_cache_root.as_deref() {
        return derived.to_path_buf();
    }
    if let Some(shared_root) = plan.common_cache_dir.parent() {
        return shared_root.to_path_buf();
    }
    preparation_root(&plan.minecraft_dir, None)
}

// Fresh workspace transport uses the same held-byte comparison as a store hit.
pub(super) fn materialize_outputs(
    project: &Path,
    produced: &[(&str, PathBuf)],
    destinations: &[(&str, PathBuf)],
    check: &impl Fn() -> eyre::Result<()>,
    phase: &'static str,
) -> eyre::Result<Option<bool>> {
    check()?;
    let Some(held) = HeldForgePreparationOutputs::open_paths(produced, check)? else {
        return Ok(None);
    };
    NfrtPreparationPhase::run(phase, || {
        copy_or_compare(&held, project, destinations, check)
    })
}

fn copy_or_compare(
    held: &HeldForgePreparationOutputs,
    project: &Path,
    destinations: &[(&str, PathBuf)],
    check: &impl Fn() -> eyre::Result<()>,
) -> eyre::Result<Option<bool>> {
    check()?;
    // Even an equal pair must be inside the selected project namespace.
    let project = checked_directory(project)?;
    for (_, path) in destinations {
        let relative = dunce::simplified(path).strip_prefix(dunce::simplified(&project))?;
        eyre::ensure!(
            !relative.as_os_str().is_empty()
                && relative
                    .components()
                    .all(|part| matches!(part, Component::Normal(_))),
            "Unsafe materialization destination"
        );
    }
    if outputs_current(held, destinations, check)? {
        return Ok(Some(true));
    }
    // outputs_current's readers are gone before the first possible writer.
    if !held.copy_to(&project, destinations, check)? {
        return Ok(None);
    }
    let copied = HeldForgePreparationOutputs::open_paths(destinations, check)?
        .ok_or_else(|| eyre::eyre!("Cannot hold materialized dependency outputs"))?;
    eyre::ensure!(
        held.content_matches(&copied, check)?,
        "Materialized dependency bytes differ"
    );
    check()?;
    Ok(Some(false))
}

fn outputs_current(
    held: &HeldForgePreparationOutputs,
    destinations: &[(&str, PathBuf)],
    check: &impl Fn() -> eyre::Result<()>,
) -> eyre::Result<bool> {
    let other = match HeldForgePreparationOutputs::open_paths(destinations, check) {
        Ok(Some(other)) => other,
        Ok(None) => return Ok(false),
        Err(error)
            if error
                .downcast_ref::<IoError>()
                .is_some_and(|error| error.kind() == ErrorKind::NotFound) =>
        {
            return Ok(false);
        }
        Err(error) => return Err(error),
    };
    held.content_matches(&other, check)
}
