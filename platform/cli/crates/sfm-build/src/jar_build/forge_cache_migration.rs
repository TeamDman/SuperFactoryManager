//! Explicit adoption of completed Windows entries from one retained producer plan.
#[cfg(test)]
#[path = "forge_cache_migration_tests.rs"]
mod tests;
use super::ArtifactLock;
use super::NodeState;
use super::forge_preparation_cache::make_held_directory;
use super::forge_preparation_cache::managed_remap_receipt;
use super::project_compilation_cache;
use crate::cancellation::CancellationToken;
use crate::jar_build::forge_cache_recipe::ForgeCacheRecipePlan;
use crate::jar_build::forge_cache_recipe::forge_slot;
use crate::jar_build::forge_cache_recipe::remap_fingerprint;
use crate::source_projection::checked_path::checked_directory;
use crate::source_projection::sfm_repo_path::SfmRepoPath;
use eyre::OptionExt as _;
use eyre::Result;
use eyre::WrapErr as _;
use eyre::ensure;
use facet::Facet;
use sfm_core::hash::ContentHash;
use sfm_core::hash::ContentHashAlgorithm;
use sha2::Digest as _;
use sha2::Sha256;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use zip::ZipArchive;

#[derive(Facet)]
struct RetainedPlan {
    #[facet(flatten)]
    recipe: ForgeCacheRecipePlan,
    minecraft_dir: String,
    cache_dir: String,
    maven_cache_dir: PathBuf,
    dependencies: Vec<Dependency>,
}
#[derive(Facet)]
struct Dependency {
    artifact_treatment: String,
    resolved_notation: String,
    cache_path: String,
}
#[derive(Facet)]
struct Pins {
    artifacts: Vec<Pin>,
}
#[derive(Facet)]
struct Pin {
    #[facet(default)]
    coordinate: Option<String>,
    #[facet(alias = "sha1")]
    hash: String,
}
#[derive(Facet)]
struct Inventory {
    input_fingerprint: String,
    outputs: Vec<Output>,
}

#[derive(Facet)]
struct SuccessfulSnapshot {
    files: BTreeMap<String, String>,
}
#[derive(Facet)]
struct Output {
    relative_path: String,
    sha256: String,
}

const AT: &str = "META-INF/accesstransformer.cfg";
const MCP: &[(&str, &str)] = &[
    ("patched_sources.jar", "patch/joined-patched-sources.jar"),
    ("merged_mappings.tsrg", "mergeMappings/output.tsrg"),
    ("renamed.jar", "rename/output.jar"),
];
const FORGE: &[(&str, &str)] = &[
    ("official_sources.jar", "sources/combined-official.jar"),
    (
        "deobfuscated_sources.jar",
        "sources/combined-deobfuscated.jar",
    ),
    ("srg_to_official.tsrg", "mappings/srg_to_official.tsrg"),
    ("official_to_srg.tsrg", "mappings/official_to_srg.tsrg"),
    ("dev_compile.jar", "classes/dev-compile.jar"),
];

fn sha256_file(path: &Path) -> Result<String> {
    let mut file = project_compilation_cache::open_read(path)?;
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}
fn state(generation: &Path, node: &str) -> Result<NodeState> {
    let data = fs::read(generation.join("state").join(format!("{node}.json")))?;
    let result: NodeState = facet_json::from_slice(&data)?;
    ensure!(
        result.id == node && matches!(result.status.as_str(), "complete" | "cached"),
        "Missing successful node {node}"
    );
    Ok(result)
}
fn verify_node_output(path: &Path, expected: ContentHash) -> Result<()> {
    ensure!(
        ContentHash::from_path(path, expected.algorithm)? == expected,
        "Historical output changed: {}",
        path.display()
    );
    Ok(())
}
fn find_entry(store: &Path, node: &NodeState, roles: &[(&str, &str)]) -> Result<PathBuf> {
    let mut expected = Vec::new();
    for (role, suffix) in roles {
        if let Some(output) = node.outputs.iter().find(|output| {
            output.path.ends_with(Path::new("payload").join(role))
                || output.path.ends_with(Path::new(suffix))
        }) {
            ensure!(output.exists, "Recorded {role} was absent");
            expected.push((
                *role,
                output
                    .content_hash
                    .ok_or_eyre("Missing historical output digest")?,
            ));
        }
    }
    ensure!(
        !expected.is_empty(),
        "No {} outputs bind the retained plan",
        node.id
    );
    let mut selected: Option<(PathBuf, BTreeMap<String, String>)> = None;
    for dir in fs::read_dir(store)? {
        let dir = dir?;
        if !dir.file_type()?.is_dir() {
            continue;
        }
        let key = dir.file_name();
        let key = key.to_string_lossy();
        if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        checked_directory(&dir.path())?;
        for entry in fs::read_dir(dir.path())? {
            let entry = checked_directory(&entry?.path())?;
            if entry
                .file_name()
                .is_some_and(|leaf| leaf.to_string_lossy().starts_with("entry-adopted-"))
            {
                continue;
            }
            let path = entry.join("inputs.outputs.json");
            if !path.try_exists()? {
                continue;
            }
            let manifest: Inventory = facet_json::from_slice(&fs::read(path)?)?;
            if manifest.input_fingerprint != format!("sha256:{key}") {
                continue;
            }
            let inventory: BTreeMap<_, _> = manifest
                .outputs
                .into_iter()
                .map(|o| (o.relative_path, o.sha256))
                .collect();
            if inventory.len() != roles.len()
                || !roles
                    .iter()
                    .all(|(r, _)| inventory.contains_key(&format!("payload/{r}")))
            {
                continue;
            }
            let mut matched = true;
            for (role, hash) in &expected {
                if ContentHash::from_path(entry.join("payload").join(role), hash.algorithm)?
                    != *hash
                {
                    matched = false;
                    break;
                }
            }
            if matched {
                if let Some((_, selected_inventory)) = &selected {
                    ensure!(
                        *selected_inventory == inventory,
                        "Ambiguous legacy payloads match {}: {}",
                        node.id,
                        store.display()
                    );
                } else {
                    selected = Some((entry, inventory));
                }
            }
        }
    }
    selected.map(|(path, _)| path).ok_or_else(|| {
        eyre::eyre!(
            "No completed legacy entry matches {} under {}",
            node.id,
            store.display()
        )
    })
}

fn archive_members(path: &Path) -> Result<BTreeMap<String, [u8; 32]>> {
    let mut archive = ZipArchive::new(project_compilation_cache::open_read(path)?)?;
    let mut files = BTreeMap::new();
    for index in 0..archive.len() {
        let mut member = archive.by_index(index)?;
        let mut hash = Sha256::new();
        io::copy(&mut member, &mut hash)?;
        ensure!(
            files
                .insert(member.name().to_owned(), hash.finalize().into())
                .is_none(),
            "Ambiguous duplicate JAR member in {}",
            path.display()
        );
    }
    Ok(files)
}

fn require_equivalent_outputs(previous: &Path, current: &Path) -> Result<()> {
    let inventory = |entry: &Path| -> Result<BTreeMap<String, String>> {
        let manifest: Inventory =
            facet_json::from_slice(&fs::read(entry.join("inputs.outputs.json"))?)?;
        Ok(manifest
            .outputs
            .into_iter()
            .map(|output| (output.relative_path, output.sha256))
            .collect())
    };
    let previous_inventory = inventory(previous)?;
    let current_inventory = inventory(current)?;
    ensure!(
        previous_inventory.keys().eq(current_inventory.keys()),
        "Same Forge recipe produced different payload roles"
    );
    for (role, digest) in previous_inventory {
        if current_inventory.get(&role) == Some(&digest) {
            continue;
        }
        ensure!(
            role.strip_suffix(".jar").is_some()
                && archive_members(&previous.join(&role))?
                    == archive_members(&current.join(&role))?,
            "Same Forge recipe produced different contents for {role} at {} and {}",
            previous.display(),
            current.display()
        );
        tracing::info!(
            role,
            "Forge migration matched JAR member bytes across differing ZIP metadata"
        );
    }
    Ok(())
}

struct AdoptionTarget<'a> {
    key: &'a str,
    dir: &'a Path,
    moved: &'a Path,
    origin: &'a str,
    proof: &'a str,
}

fn adopt_legacy_entry(
    store: &Path,
    key_id: &str,
    entry: &Path,
    &AdoptionTarget {
        key,
        dir,
        moved,
        origin,
        proof,
    }: &AdoptionTarget<'_>,
    cancel: &CancellationToken,
) -> Result<Option<PathBuf>> {
    let parent = entry.parent().ok_or_eyre("Missing source recipe")?;
    ensure!(
        parent.parent() == Some(store)
            || dunce::canonicalize(parent.parent().ok_or_eyre("Missing store")?)?
                == dunce::canonicalize(store)?,
        "Legacy entry belongs to a different store"
    );
    let old = parent
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_eyre("Invalid source recipe")?;
    ensure!(
        old != key_id && old.len() == 64 && old.bytes().all(|b| b.is_ascii_hexdigit()),
        "Expected a legacy recipe"
    );
    let _source_lock = ArtifactLock::acquire_with_cancellation(
        store.join(format!("{old}.lock")),
        format!("adopt legacy Forge recipe {old}"),
        cancel.clone(),
    )?;
    let old = format!("sha256:{old}");
    ensure!(
        project_compilation_cache::matches(
            entry,
            &entry.join("inputs.sha256"),
            &old,
            &[("payload", &entry.join("payload"))],
            || cancel.bail_if_cancelled()
        )?,
        "Legacy payload failed its inventory at {}",
        entry.display()
    );
    for existing in fs::read_dir(dir)? {
        let existing = checked_directory(&existing?.path())?;
        if project_compilation_cache::completed_payload(&existing, key)? {
            ensure!(
                project_compilation_cache::matches(
                    &existing,
                    &existing.join("inputs.sha256"),
                    key,
                    &[("payload", &existing.join("payload"))],
                    || cancel.bail_if_cancelled()
                )?,
                "Existing adopted payload is damaged"
            );
            require_equivalent_outputs(entry, &existing)?;
            project_compilation_cache::write_record(
                &existing,
                &existing.join(origin),
                proof.as_bytes(),
            )?;
            return Ok(Some(existing));
        }
    }
    project_compilation_cache::write_record(
        entry,
        &entry.join("legacy.outputs.json"),
        &fs::read(entry.join("inputs.outputs.json"))?,
    )?;
    project_compilation_cache::write_record(entry, &entry.join("legacy.sha256"), old.as_bytes())?;
    cancel.bail_if_cancelled()?;
    fs::rename(entry, moved).wrap_err_with(|| {
        format!(
            "Moving {} to {} on the cache volume",
            entry.display(),
            moved.display()
        )
    })?;
    Ok(None)
}

/// Moves the completed entry on its existing volume. A copy of its original inventory
/// travels with it, so an interruption during receipt publication can be retried.
fn import(
    store: &Path,
    destination: &Path,
    generation: &str,
    slot: &str,
    key: &str,
    select_legacy: impl FnOnce() -> Result<PathBuf>,
    cancel: &CancellationToken,
) -> Result<(bool, PathBuf)> {
    checked_directory(store)?;
    let key_id = key
        .strip_prefix("sha256:")
        .ok_or_eyre("Invalid destination recipe")?;
    ensure!(
        generation.len() == 64 && generation.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid generation ID"
    );
    super::forge_preparation_cache::adopt_legacy_directory(destination, slot, key, cancel)?;
    let (destination, guard) =
        make_held_directory(destination)?.ok_or_eyre("Cannot open destination store")?;
    drop(guard);
    let _lock = ArtifactLock::acquire_with_cancellation(
        destination.join(format!("{slot}.lock")),
        format!("migrate Forge recipe {key_id}"),
        cancel.clone(),
    )?;
    let (dest, guard) = make_held_directory(&destination.join(slot))?
        .ok_or_eyre("Cannot hold destination recipe")?;
    drop(guard);
    let moved = dest.join(format!("entry-adopted-{generation}"));
    let is_remap = store.ends_with("dependency-remap-v1");
    let origin = format!("adopted-{generation}.recipe");
    let proof = format!("sfm:forge-adoption@2\n{key}");
    for entry in fs::read_dir(&dest)? {
        let entry = checked_directory(&entry?.path())?;
        let origin_file = entry.join(&origin);
        let bound = entry.file_name() == moved.file_name()
            || (origin_file.try_exists()? && fs::read(&origin_file)? == proof.as_bytes());
        if bound && project_compilation_cache::completed_payload(&entry, key)? {
            if is_remap {
                ensure!(
                    managed_remap_receipt::matches_or_seals(&entry, key, &|| cancel
                        .bail_if_cancelled())?,
                    "Final remap seal failed at {}",
                    entry.display()
                );
            }
            return Ok((false, entry));
        }
    }
    let state = moved.join("inputs.sha256");
    let backup = "legacy.sha256";
    if moved.try_exists()? {
        let previous = fs::read_to_string(moved.join(backup))?;
        ensure!(
            project_compilation_cache::matches(
                &moved,
                &moved.join(backup),
                &previous,
                &[("payload", &moved.join("payload"))],
                || cancel.bail_if_cancelled()
            )?,
            "Interrupted migration lost original payload integrity at {}",
            moved.display()
        );
    } else {
        let target = AdoptionTarget {
            key,
            dir: &dest,
            moved: &moved,
            origin: &origin,
            proof: &proof,
        };
        if let Some(existing) =
            adopt_legacy_entry(store, key_id, &select_legacy()?, &target, cancel)?
        {
            return Ok((false, existing));
        }
    }
    let previous = fs::read_to_string(moved.join(backup))?;
    let manifest = project_compilation_cache::rekey_inventory(
        &fs::read(moved.join("legacy.outputs.json"))?,
        &previous,
        key,
    )?;
    project_compilation_cache::write_record(&moved, &moved.join("inputs.outputs.json"), &manifest)?;
    if is_remap {
        let seal = managed_remap_receipt::seal_bytes(key, &manifest);
        project_compilation_cache::write_record(
            &moved,
            &moved.join("managed-remap.sealed"),
            seal.as_bytes(),
        )?;
    }
    cancel.bail_if_cancelled()?;
    project_compilation_cache::write_record(&moved, &state, key.as_bytes())?;
    Ok((true, moved))
}

fn verify_historical_access_transformer(project: &Path, generation: &Path) -> Result<Vec<u8>> {
    let old_at = fs::read(generation.join("project/staged-resources").join(AT))?;
    let snapshot: SuccessfulSnapshot = facet_json::from_slice(&fs::read(
        generation.join("state/latest-successful-build.json"),
    )?)?;
    let at_digest = blake3::hash(&old_at).to_hex().to_string();
    ensure!(
        snapshot
            .files
            .get(&format!("project/staged-resources/{AT}"))
            == Some(&at_digest),
        "Historical access transformer differs from its successful build receipt"
    );
    ensure!(
        old_at == fs::read(project.join("src/main/resources").join(AT))?,
        "The projection's access transformer differs from this generation"
    );
    Ok(old_at)
}

struct RemapMigration<'a> {
    project: &'a Path,
    generation_id: &'a str,
    maven_cache: Option<&'a Path>,
    cancel: &'a CancellationToken,
}

fn find_recorded_remap(
    store: &Path,
    old_key: &str,
    expected: Option<ContentHash>,
    notation: &str,
) -> Result<PathBuf> {
    let legacy = checked_directory(&store.join(old_key))?;
    let expected = expected.ok_or_eyre("Missing historical remap output hash")?;
    for item in fs::read_dir(legacy)? {
        let candidate = checked_directory(&item?.path())?;
        let jar = candidate.join("payload/remapped.jar");
        if jar.is_file() && ContentHash::from_path(&jar, expected.algorithm)? == expected {
            return Ok(candidate);
        }
    }
    eyre::bail!(
        "Recorded remap for {notation} is absent from {}",
        store.display()
    );
}

fn migrate_dependency_remaps(
    paths: &RetainedPlan,
    root: &Path,
    generation: &Path,
    destination: &Path,
    forge: &Path,
    RemapMigration {
        project,
        generation_id,
        maven_cache,
        cancel,
    }: RemapMigration<'_>,
    counted: &mut impl FnMut(bool),
) -> Result<()> {
    let recipe = &paths.recipe;

    let lock: Pins = facet_json::from_slice(&fs::read(project.join("sfm-toolchain.lock.json"))?)?;
    let remaps = state(generation, "deobfuscate-mod-dependencies")?;
    let dependencies = paths
        .dependencies
        .iter()
        .filter(|r| r.artifact_treatment == "loader-managed-mod")
        .collect::<Vec<_>>();
    ensure!(
        dependencies.len() == remaps.outputs.len(),
        "Remap node binding count differs from the retained plan"
    );
    let store = checked_directory(&root.join("dependency-remap-v1"))?;
    let mapping = generation
        .join("forge")
        .join(&recipe.minecraft_version)
        .join("mappings/srg_to_official.tsrg");
    let mapping = dunce::canonicalize(mapping)?;
    let digest = ContentHash::from_path(&mapping, ContentHashAlgorithm::Blake3)?;
    let published_mapping = forge.join("payload/srg_to_official.tsrg");
    verify_node_output(&published_mapping, digest)?;
    let common = recipe.remap_recipe(&digest)?;
    let mut completed = BTreeSet::new();
    let attempts = remap_attempts(generation, &mapping)?;
    for (dep, output) in dependencies.into_iter().zip(&remaps.outputs) {
        cancel.bail_if_cancelled()?;
        if !completed.insert(&dep.resolved_notation) {
            continue;
        }
        let pin = lock
            .artifacts
            .iter()
            .find(|p| p.coordinate.as_deref() == Some(&dep.resolved_notation))
            .ok_or_else(|| eyre::eyre!("Missing dependency pin for {}", dep.resolved_notation))?;
        let source = Path::new(&dep.cache_path);
        let actual = ContentHash::parse(&pin.hash).map_err(eyre::Report::msg)?;
        let installed = maven_cache
            .map(|root| {
                source
                    .strip_prefix(&paths.maven_cache_dir)
                    .map(|relative| root.join(relative))
            })
            .transpose()?;
        verify_node_output(installed.as_deref().unwrap_or(source), actual)?;
        let old_key = attempts.get(source).ok_or_else(|| {
            eyre::eyre!(
                "No historical SpecialSource invocation for {}",
                source.display()
            )
        })?;
        let name = output
            .path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        ensure!(
            name.starts_with(&format!(
                "{}-{}-named-mixin-",
                &actual.hex()[..12],
                &digest.hex()[..12]
            )),
            "Select a generation with retained source and mapping pins for {}",
            dep.resolved_notation
        );
        let key = remap_fingerprint(&common, &dep.resolved_notation, &actual.to_string());
        let (changed, _) = import(
            &store,
            &destination.join("dependency-remap-v1"),
            generation_id,
            &forge_slot(&recipe.minecraft_version, &dep.resolved_notation),
            &key,
            || find_recorded_remap(&store, old_key, output.content_hash, &dep.resolved_notation),
            cancel,
        )?;
        counted(changed);
    }
    Ok(())
}

/// # Errors
/// Returns an error if the source or destination cache cannot be admitted or migration fails.
pub fn migrate_forge_cache(
    project: &Path,
    plan_path: &Path,
    pinned_jdk: Option<&Path>,
    maven_cache: Option<&Path>,
    destination_root: Option<&Path>,
    cancel: &CancellationToken,
) -> Result<(usize, usize)> {
    let (repo, _) = SfmRepoPath::for_projection(project)?;
    let destination =
        checked_directory(&super::catalog_native_cache_path(&repo, destination_root))?;
    let project = checked_directory(project)?;
    let root = checked_directory(&project.join("build/sfm-toolchain"))?;
    let generation = checked_directory(
        plan_path
            .parent()
            .and_then(Path::parent)
            .ok_or_eyre("Missing generation")?,
    )?;
    ensure!(
        generation.parent() == Some(checked_directory(&root.join("native-project"))?.as_path())
            && dunce::canonicalize(plan_path)?
                == dunce::canonicalize(generation.join("state/last-plan.json"))?,
        "Select this projection's native-project generation plan"
    );
    let generation_id = generation
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_eyre("Invalid generation ID")?;
    let raw = fs::read(plan_path)?;
    let mut paths: RetainedPlan = facet_json::from_slice(&raw)?;
    let recipe = &mut paths.recipe;
    ensure!(
        checked_directory(Path::new(&paths.minecraft_dir))? == project
            && checked_directory(Path::new(&paths.cache_dir))? == generation,
        "Retained plan belongs to a different projection or generation"
    );
    if let Some(jdk) = pinned_jdk {
        verify_equivalent_sdk(recipe, jdk, cancel)?;
    }
    let old_at = verify_historical_access_transformer(&project, &generation)?;
    let mut added = 0;
    let mut existing = 0;
    let mut counted = |changed: bool| {
        if changed { added += 1 } else { existing += 1 }
    };
    let mut selected_forge = None;
    for (kind, node, roles) in [
        ("mcp", "execute-mcp-config-joined", MCP),
        ("forge", "execute-forge-userdev", FORGE),
    ] {
        let store = root.join("forge-preparation-v1").join(kind);
        cancel.bail_if_cancelled()?;
        let outputs = state(&generation, node)?;
        let key = recipe.fingerprint(kind, Some(&old_at))?;
        let (changed, entry) = import(
            &store,
            &destination.join("forge-preparation-v1").join(kind),
            generation_id,
            &forge_slot(
                &recipe.minecraft_version,
                &recipe.loader_toolchain.base_coordinate,
            ),
            &key,
            || find_entry(&store, &outputs, roles),
            cancel,
        )?;
        counted(changed);
        if kind == "forge" {
            selected_forge = Some(entry);
        }
    }
    migrate_dependency_remaps(
        &paths,
        &root,
        &generation,
        &destination,
        selected_forge
            .as_deref()
            .ok_or_eyre("Missing migrated Forge mapping")?,
        RemapMigration {
            project: &project,
            generation_id,
            maven_cache,
            cancel,
        },
        &mut counted,
    )?;
    Ok((added, existing))
}

fn remap_attempts(generation: &Path, mapping: &Path) -> Result<BTreeMap<PathBuf, String>> {
    let mut result = BTreeMap::new();
    for item in fs::read_dir(generation.join("dependencies/remap-work"))? {
        let dir = checked_directory(&item?.path())?;
        let key = dir
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_eyre("Non-UTF8 old remap key")?;
        ensure!(
            key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit()),
            "Malformed old remap key"
        );
        let args = fs::read_to_string(dir.join("tool-specialsource.java.args"))?;
        let lines = args
            .lines()
            .map(|line| line.trim_matches('"'))
            .collect::<Vec<_>>();
        let value = |flag: &str| {
            lines
                .windows(2)
                .find(|p| p[0] == flag)
                .map(|p| p[1])
                .ok_or_else(|| eyre::eyre!("Missing {flag} in retained SpecialSource arguments"))
        };
        let output = value("--out-jar")?;
        ensure!(
            lines.iter().filter(|arg| **arg == "--srg-in").count() == 1
                && dunce::canonicalize(value("--srg-in")?)? == mapping,
            "Historical SpecialSource invocation {key} used a different mapping"
        );
        ensure!(
            output.contains(&format!("remap-{key}-")),
            "Old remap attempt output differs from key"
        );
        let input = PathBuf::from(value("--in-jar")?);
        ensure!(
            result.insert(input, key.to_owned()).is_none(),
            "Ambiguous historical remap input"
        );
    }
    Ok(result)
}

fn verify_equivalent_sdk(
    recipe: &mut ForgeCacheRecipePlan,
    pinned: &Path,
    cancel: &CancellationToken,
) -> Result<()> {
    use crate::jar_build::local_dependency_image::LocalDependencyImage;
    let pinned = checked_directory(pinned)?;
    let digest = pinned
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| s.len() == 128 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_eyre("Select an archive-keyed installed JDK")?;
    let original = checked_directory(Path::new(
        recipe
            .java
            .home
            .as_deref()
            .ok_or_eyre("Missing archived JDK home")?,
    ))?;
    if original != pinned {
        let left = LocalDependencyImage::capture_home(&original, digest, cancel)?;
        let right = LocalDependencyImage::capture_home(&pinned, digest, cancel)?;
        ensure!(
            left.identity() == right.identity(),
            "Historical JDK image differs from the pinned JDK"
        );
        for file in ["bin/java.exe", "bin/javac.exe", "release", "lib/modules"] {
            ensure!(
                sha256_file(&original.join(file))? == sha256_file(&pinned.join(file))?,
                "Historical JDK differs at {file}"
            );
        }
    }
    recipe.java.pin_sha512 = Some(digest.to_owned());
    Ok(())
}
