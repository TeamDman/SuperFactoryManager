use super::incremental_javac_manifest::INCREMENTAL_MANIFEST_SCHEMA_VERSION;
use super::incremental_javac_manifest::IncrementalJavacManifest;
use super::incremental_javac_outcome::IncrementalJavacOutcome;
use super::incremental_source_entry::IncrementalSourceEntry;
use crate::jar_build::dev_stat_hash_cache::DevStatHashCache;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::engine_mappings_compare_artifacts::javac_executable;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::engine_run::run_command_capture_output;
use crate::jar_build::engine::engine_run::trace_subprocess_bytes;
use crate::jar_build::engine::junit_inputs;
use crate::jar_build::engine::write_javac_no_ap_argfile;
use crate::jar_build::java_trust::JavaTrust;
use eyre::Context as _;
use eyre::Result;
use rayon::prelude::IntoParallelRefIterator as _;
use rayon::prelude::ParallelIterator as _;
use sfm_bytecode::ClassAbi;
use sfm_bytecode::ClassFile;
use sfm_core::hash::ContentHash;
use sfm_core::hash::ContentHashAlgorithm;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use tracing::debug;
use tracing::info;
use walkdir::WalkDir;

const MAX_INCREMENTAL_ROUNDS: usize = 3;

pub(super) struct IncrementalJavacRequest<'a> {
    pub(super) source_set: &'a str,
    pub(super) source_roots: &'a [&'a Path],
    pub(super) sources: &'a [PathBuf],
    pub(super) classpath: &'a [PathBuf],
    pub(super) classes_dir: &'a Path,
    pub(super) manifest_path: &'a Path,
    pub(super) upstream_manifest_path: Option<&'a Path>,
    pub(super) environment_fingerprint: &'a str,
    pub(super) require_clean_on_mixin: bool,
    pub(super) prepared_junit: Option<&'a junit_inputs::PreparedJunitInputs>,
}

/// Attempts an incremental `javac` build using the on-disk classfile-ABI manifest.
///
/// Always returns `NeedsCleanBuild` for release builds, `--refresh` builds,
/// missing/mismatched manifests, Mixin/`package-info` edits (when required),
/// or when more than half of the source set would require recompilation.
pub(super) fn try_incremental_javac(
    context: &ExecutionContext<'_>,
    request: &IncrementalJavacRequest<'_>,
) -> Result<IncrementalJavacOutcome> {
    if context.plan.refresh || context.plan.is_catalog_release() {
        return Ok(IncrementalJavacOutcome::NeedsCleanBuild(
            "release or refresh build",
        ));
    }
    let stat_cache = context.plan.dev_stat_hash_cache();
    let mut runner =
        |incremental_classpath: &[PathBuf], batch_paths: &[PathBuf], round: usize| -> Result<()> {
            run_incremental_javac_round(
                context,
                request.source_set,
                incremental_classpath,
                batch_paths,
                request.classes_dir,
                request.prepared_junit,
                round,
            )
        };
    try_incremental_javac_with_runner(request, stat_cache.as_deref(), &mut runner)
}

#[expect(
    clippy::too_many_lines,
    reason = "Incremental compile round loop keeps deletion, javac invocation, ABI diff, and fallback clear."
)]
fn try_incremental_javac_with_runner<F>(
    request: &IncrementalJavacRequest<'_>,
    stat_cache: Option<&DevStatHashCache>,
    run_javac_round: &mut F,
) -> Result<IncrementalJavacOutcome>
where
    F: FnMut(&[PathBuf], &[PathBuf], usize) -> Result<()>,
{
    if !request.classes_dir.is_dir() {
        return Ok(IncrementalJavacOutcome::NeedsCleanBuild(
            "classes directory absent",
        ));
    }
    let Some(mut manifest) = IncrementalJavacManifest::load(request.manifest_path) else {
        return Ok(IncrementalJavacOutcome::NeedsCleanBuild(
            "no incremental manifest",
        ));
    };
    if manifest.environment_fingerprint != request.environment_fingerprint {
        return Ok(IncrementalJavacOutcome::NeedsCleanBuild(
            "environment fingerprint changed",
        ));
    }

    let current_sources = map_sources_by_relative_key(request.sources, request.source_roots)?;
    let current_hashes = hash_sources_parallel(&current_sources, stat_cache)?;

    let (mut changed_keys, deleted_keys) = diff_source_hashes(&manifest.sources, &current_hashes);

    let (upstream_abis, upstream_const_hashes, upstream_changed_classes, upstream_changed_consts) =
        match request.upstream_manifest_path {
            Some(path) => {
                let Some(upstream) = IncrementalJavacManifest::load(path) else {
                    return Ok(IncrementalJavacOutcome::NeedsCleanBuild(
                        "upstream incremental manifest absent",
                    ));
                };
                let current_upstream_abis = upstream.all_class_abis();
                let current_upstream_consts = upstream.all_class_constant_hashes();
                let raw_changed =
                    diff_class_abis(&manifest.upstream_class_abis, &current_upstream_abis);
                let raw_const_changed =
                    diff_class_abis(&manifest.upstream_constant_hashes, &current_upstream_consts);
                let upstream_supertypes = upstream.all_class_supertypes();
                let expanded =
                    manifest.expand_changed_subtypes(&raw_changed, Some(&upstream_supertypes));
                let expanded_consts = manifest
                    .expand_changed_subtypes(&raw_const_changed, Some(&upstream_supertypes));
                (
                    current_upstream_abis,
                    current_upstream_consts,
                    expanded,
                    expanded_consts,
                )
            }
            None => (
                BTreeMap::new(),
                BTreeMap::new(),
                BTreeSet::new(),
                BTreeSet::new(),
            ),
        };

    if !upstream_changed_classes.is_empty() {
        let upstream_dependents =
            manifest.dependent_sources(&upstream_changed_classes, &BTreeSet::new());
        for dependent in upstream_dependents {
            if current_sources.contains_key(&dependent) {
                changed_keys.insert(dependent);
            }
        }
    }
    if !upstream_changed_consts.is_empty() {
        for dependent in
            sources_mentioning_classes(&current_sources, &changed_keys, &upstream_changed_consts)?
        {
            changed_keys.insert(dependent);
        }
    }

    if changed_keys.is_empty() && deleted_keys.is_empty() {
        if !all_emitted_classes_exist(request.classes_dir, &manifest) {
            return Ok(IncrementalJavacOutcome::NeedsCleanBuild(
                "missing emitted class file",
            ));
        }
        manifest.upstream_class_abis = upstream_abis;
        manifest.upstream_constant_hashes = upstream_const_hashes;
        let _ = manifest.save_atomic(request.manifest_path);
        return Ok(IncrementalJavacOutcome::NoOpAbiUnchanged);
    }

    if request.require_clean_on_mixin {
        if deleted_keys.iter().any(|key| {
            manifest
                .sources
                .get(key)
                .is_some_and(|entry| entry.is_mixin_or_package_info)
        }) {
            return Ok(IncrementalJavacOutcome::NeedsCleanBuild(
                "deleted mixin or package-info",
            ));
        }
        if any_source_is_mixin_or_package_info(&changed_keys, &current_sources, &manifest)? {
            return Ok(IncrementalJavacOutcome::NeedsCleanBuild(
                "edited mixin or package-info",
            ));
        }
    }

    // If over half the source set is already dirty, a clean build is faster and simpler.
    if changed_keys.len() * 2 >= current_sources.len().max(1) {
        return Ok(IncrementalJavacOutcome::NeedsCleanBuild(
            "large edit set exceeds incremental threshold",
        ));
    }

    // Remove classes belonging to deleted sources and record their internal names as changed ABIs.
    let mut pending_deleted_abis = BTreeSet::new();
    let mut pending_deleted_consts = BTreeSet::new();
    let mut deleted_packages = BTreeSet::new();
    for deleted in &deleted_keys {
        if let Some(removed) = manifest.sources.remove(deleted) {
            delete_emitted_classes(request.classes_dir, &removed.emitted_classes)?;
            pending_deleted_abis.extend(removed.class_abis.into_keys());
            pending_deleted_consts.extend(removed.class_constant_hashes.into_keys());
            if let Some(pkg) = package_dir_of_source(deleted) {
                deleted_packages.insert(pkg.to_owned());
            }
        }
    }

    if !pending_deleted_abis.is_empty() {
        let expanded = manifest.expand_changed_subtypes(&pending_deleted_abis, None);
        for dependent in manifest.dependent_sources(&expanded, &changed_keys) {
            if current_sources.contains_key(&dependent) {
                changed_keys.insert(dependent);
            }
        }
    }
    if !pending_deleted_consts.is_empty() {
        let expanded = manifest.expand_changed_subtypes(&pending_deleted_consts, None);
        for dependent in sources_mentioning_classes(&current_sources, &changed_keys, &expanded)? {
            changed_keys.insert(dependent);
        }
    }
    if !deleted_packages.is_empty() {
        for key in current_sources.keys() {
            if package_dir_of_source(key).is_some_and(|pkg| deleted_packages.contains(pkg)) {
                changed_keys.insert(key.clone());
            }
        }
    }

    if request.require_clean_on_mixin
        && any_source_is_mixin_or_package_info(&changed_keys, &current_sources, &manifest)?
    {
        return Ok(IncrementalJavacOutcome::NeedsCleanBuild(
            "mixin affected by deletion",
        ));
    }

    let mut compiled_so_far: BTreeSet<String> = BTreeSet::new();
    let mut current_batch: BTreeSet<String> = changed_keys;
    let mut total_compiled = 0_usize;
    let mut rounds = 0_usize;

    let mut incremental_classpath = Vec::with_capacity(request.classpath.len() + 1);
    incremental_classpath.push(request.classes_dir.to_path_buf());
    for entry in request.classpath {
        if entry != request.classes_dir {
            incremental_classpath.push(entry.clone());
        }
    }

    while !current_batch.is_empty() {
        rounds += 1;
        if rounds > MAX_INCREMENTAL_ROUNDS {
            return Ok(IncrementalJavacOutcome::NeedsCleanBuild(
                "exceeded incremental ABI rounds",
            ));
        }
        if (total_compiled + current_batch.len()) * 2 >= current_sources.len().max(1)
            && current_sources.len() > 20
        {
            return Ok(IncrementalJavacOutcome::NeedsCleanBuild(
                "dependent cascade exceeds incremental threshold",
            ));
        }

        // Snapshot previous ABIs and delete stale `.class` outputs for this batch before javac.
        let mut previous_abis_for_batch: BTreeMap<String, String> = BTreeMap::new();
        let mut previous_consts_for_batch: BTreeMap<String, String> = BTreeMap::new();
        let mut batch_paths = Vec::with_capacity(current_batch.len());
        let mut touched_packages: BTreeSet<String> = BTreeSet::new();
        for key in &current_batch {
            if let Some(prev) = manifest.sources.get(key) {
                delete_emitted_classes(request.classes_dir, &prev.emitted_classes)?;
                for (cls, abi) in &prev.class_abis {
                    previous_abis_for_batch.insert(cls.clone(), abi.clone());
                }
                for (cls, const_hash) in &prev.class_constant_hashes {
                    previous_consts_for_batch.insert(cls.clone(), const_hash.clone());
                }
            }
            if let Some(path) = current_sources.get(key) {
                batch_paths.push(path.clone());
            }
            touched_packages.insert(package_dir_of_source(key).unwrap_or("").to_owned());
        }
        DevStatHashCache::invalidate_prefix_global(request.classes_dir);

        if batch_paths.is_empty() {
            break;
        }

        if let Err(error) = run_javac_round(&incremental_classpath, &batch_paths, rounds) {
            // Invalidate only the failed batch's manifest entries so fixing the error stays incremental.
            for key in &current_batch {
                if let Some(entry) = manifest.sources.get_mut(key) {
                    entry.content_hash.clear();
                    entry.emitted_classes.clear();
                }
            }
            let _ = manifest.save_atomic(request.manifest_path);
            return Err(error);
        }

        DevStatHashCache::invalidate_prefix_global(request.classes_dir);
        total_compiled += batch_paths.len();
        compiled_so_far.extend(current_batch.iter().cloned());

        let mut newly_emitted = scan_emitted_classes_for_sources(
            request.classes_dir,
            &touched_packages,
            &current_batch,
        )?;
        let mut known_internal_classes: BTreeSet<String> = upstream_abis.keys().cloned().collect();
        for (source_key, entry) in &manifest.sources {
            if !current_batch.contains(source_key) {
                known_internal_classes.extend(entry.class_abis.keys().cloned());
            }
        }
        for data in newly_emitted.values() {
            known_internal_classes.extend(data.class_abis.keys().cloned());
        }
        for data in newly_emitted.values_mut() {
            data.finalize_sorted(&known_internal_classes);
        }
        let mut new_abis_for_batch: BTreeMap<String, String> = BTreeMap::new();
        let mut new_consts_for_batch: BTreeMap<String, String> = BTreeMap::new();
        let mut added_or_removed_in_pkg: BTreeSet<String> = BTreeSet::new();
        for key in &current_batch {
            let emitted = newly_emitted.get(key).cloned().unwrap_or_default();
            let prev_classes: BTreeSet<String> = manifest
                .sources
                .get(key)
                .map_or_default(|entry| entry.class_abis.keys().cloned().collect());
            let new_classes: BTreeSet<String> = emitted.class_abis.keys().cloned().collect();
            if prev_classes != new_classes
                && let Some(pkg) = package_dir_of_source(key)
            {
                added_or_removed_in_pkg.insert(pkg.to_owned());
            }
            for (cls, abi) in &emitted.class_abis {
                new_abis_for_batch.insert(cls.clone(), abi.clone());
            }
            for (cls, const_hash) in &emitted.class_constant_hashes {
                new_consts_for_batch.insert(cls.clone(), const_hash.clone());
            }
            let is_mixin = source_is_mixin_or_package_info(
                key,
                current_sources
                    .get(key)
                    .map_or_else(|| Path::new(""), PathBuf::as_path),
            )?;
            manifest.sources.insert(
                key.clone(),
                IncrementalSourceEntry {
                    content_hash: current_hashes.get(key).cloned().unwrap_or_default(),
                    is_mixin_or_package_info: is_mixin,
                    emitted_classes: emitted.emitted_classes,
                    class_abis: emitted.class_abis,
                    class_constant_hashes: emitted.class_constant_hashes,
                    class_supertypes: emitted.class_supertypes,
                    referenced_classes: emitted.referenced_classes,
                },
            );
        }

        let changed_abis = diff_class_abis(&previous_abis_for_batch, &new_abis_for_batch);
        let changed_consts = diff_class_abis(&previous_consts_for_batch, &new_consts_for_batch);
        if changed_abis.is_empty()
            && changed_consts.is_empty()
            && added_or_removed_in_pkg.is_empty()
        {
            debug!(
                target: ENGINE_TRACE_TARGET,
                source_set = request.source_set,
                round = rounds,
                "Incremental javac round produced identical classfile ABIs; stopping cascade"
            );
            break;
        }

        let expanded = manifest.expand_changed_subtypes(&changed_abis, None);
        let mut next_batch: BTreeSet<String> = manifest
            .dependent_sources(&expanded, &compiled_so_far)
            .into_iter()
            .filter(|key| current_sources.contains_key(key))
            .collect();
        if !changed_consts.is_empty() {
            let expanded_consts = manifest.expand_changed_subtypes(&changed_consts, None);
            for dependent in
                sources_mentioning_classes(&current_sources, &compiled_so_far, &expanded_consts)?
            {
                next_batch.insert(dependent);
            }
        }
        if !added_or_removed_in_pkg.is_empty() {
            for key in current_sources.keys() {
                if !compiled_so_far.contains(key)
                    && package_dir_of_source(key)
                        .is_some_and(|pkg| added_or_removed_in_pkg.contains(pkg))
                {
                    next_batch.insert(key.clone());
                }
            }
        }
        if request.require_clean_on_mixin
            && any_source_is_mixin_or_package_info(&next_batch, &current_sources, &manifest)?
        {
            return Ok(IncrementalJavacOutcome::NeedsCleanBuild(
                "mixin dependent requires annotation processor",
            ));
        }
        current_batch = next_batch;
    }

    manifest.upstream_class_abis = upstream_abis;
    manifest.upstream_constant_hashes = upstream_const_hashes;
    manifest.save_atomic(request.manifest_path)?;

    Ok(IncrementalJavacOutcome::Compiled {
        compiled_files: total_compiled,
        rounds,
    })
}

/// Scans `classes_dir` in parallel after a clean full compile and persists the
/// initial [`IncrementalJavacManifest`] for future incremental edits.
pub(super) fn record_clean_incremental_manifest(
    context: &ExecutionContext<'_>,
    request: &IncrementalJavacRequest<'_>,
) -> Result<()> {
    if context.plan.is_catalog_release() {
        return Ok(());
    }
    let stat_cache = context.plan.dev_stat_hash_cache();
    record_clean_incremental_manifest_with_cache(request, stat_cache.as_deref())
}

fn record_clean_incremental_manifest_with_cache(
    request: &IncrementalJavacRequest<'_>,
    stat_cache: Option<&DevStatHashCache>,
) -> Result<()> {
    let current_sources = map_sources_by_relative_key(request.sources, request.source_roots)?;
    let current_hashes = hash_sources_parallel(&current_sources, stat_cache)?;

    let class_files: Vec<PathBuf> = WalkDir::new(request.classes_dir)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry.file_type().is_file()
                && entry
                    .path()
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("class"))
        })
        .map(walkdir::DirEntry::into_path)
        .collect();

    let analyzed: Vec<Result<AnalyzedClassFile>> = class_files
        .par_iter()
        .map(|class_path| analyze_class_file(request.classes_dir, class_path))
        .collect();

    let mut per_source: BTreeMap<String, EmittedSourceData> = BTreeMap::new();
    for item in analyzed {
        let item = item?;
        let Some(source_key) = resolve_source_key_for_class(&item, &current_sources) else {
            // If an emitted class cannot be attributed cleanly (e.g. synthetic AP class),
            // remove any stale manifest so future builds fall back safely to clean compile.
            let _ = fs::remove_file(request.manifest_path);
            return Ok(());
        };
        let entry = per_source.entry(source_key).or_default();
        entry.merge(item);
    }

    let (upstream_class_abis, upstream_constant_hashes) = request
        .upstream_manifest_path
        .and_then(IncrementalJavacManifest::load)
        .map_or_else(
            || (BTreeMap::new(), BTreeMap::new()),
            |upstream| {
                (
                    upstream.all_class_abis(),
                    upstream.all_class_constant_hashes(),
                )
            },
        );

    let mut known_internal_classes: BTreeSet<String> =
        upstream_class_abis.keys().cloned().collect();
    for data in per_source.values() {
        known_internal_classes.extend(data.class_abis.keys().cloned());
    }

    let mixin_flags: Vec<Result<(String, bool)>> = current_sources
        .iter()
        .collect::<Vec<_>>()
        .par_iter()
        .map(|(key, path)| Ok(((*key).clone(), source_is_mixin_or_package_info(key, path)?)))
        .collect();
    let mut is_mixin_map = BTreeMap::new();
    for item in mixin_flags {
        let (key, flag) = item?;
        is_mixin_map.insert(key, flag);
    }

    let mut manifest_sources = BTreeMap::new();
    for (source_key, content_hash) in current_hashes {
        let mut emitted = per_source.remove(&source_key).unwrap_or_default();
        emitted.finalize_sorted(&known_internal_classes);
        manifest_sources.insert(
            source_key.clone(),
            IncrementalSourceEntry {
                content_hash,
                is_mixin_or_package_info: is_mixin_map.get(&source_key).copied().unwrap_or(false),
                emitted_classes: emitted.emitted_classes,
                class_abis: emitted.class_abis,
                class_constant_hashes: emitted.class_constant_hashes,
                class_supertypes: emitted.class_supertypes,
                referenced_classes: emitted.referenced_classes,
            },
        );
    }

    let manifest = IncrementalJavacManifest {
        schema_version: INCREMENTAL_MANIFEST_SCHEMA_VERSION,
        environment_fingerprint: request.environment_fingerprint.to_owned(),
        upstream_class_abis,
        upstream_constant_hashes,
        sources: manifest_sources,
    };
    manifest.save_atomic(request.manifest_path)?;
    if let Some(cache) = stat_cache {
        cache.flush();
    }
    Ok(())
}

#[derive(Default, Clone)]
struct EmittedSourceData {
    emitted_classes: Vec<String>,
    class_abis: BTreeMap<String, String>,
    class_constant_hashes: BTreeMap<String, String>,
    class_supertypes: BTreeMap<String, Vec<String>>,
    referenced_set: BTreeSet<String>,
    referenced_classes: Vec<String>,
}

impl EmittedSourceData {
    fn merge(&mut self, item: AnalyzedClassFile) {
        self.emitted_classes.push(item.relative_class_path);
        self.class_abis
            .insert(item.abi.internal_name.clone(), item.abi.abi_hash);
        if let Some(const_hash) = item.abi.constant_values_hash {
            self.class_constant_hashes
                .insert(item.abi.internal_name.clone(), const_hash);
        }
        if !item.supertypes.is_empty() {
            self.class_supertypes
                .insert(item.abi.internal_name, item.supertypes);
        }
        self.referenced_set.extend(item.abi.referenced_classes);
    }

    fn finalize_sorted(&mut self, known_internal_classes: &BTreeSet<String>) {
        self.emitted_classes.sort();
        self.class_supertypes.retain(|_, parents| {
            parents.retain(|parent| known_internal_classes.contains(parent));
            !parents.is_empty()
        });
        self.referenced_classes = self
            .referenced_set
            .iter()
            .filter(|name| known_internal_classes.contains(*name))
            .cloned()
            .collect();
    }
}

struct AnalyzedClassFile {
    relative_class_path: String,
    package_dir: String,
    source_file_attr: Option<String>,
    abi: ClassAbi,
    supertypes: Vec<String>,
}

fn analyze_class_file(classes_dir: &Path, class_path: &Path) -> Result<AnalyzedClassFile> {
    let bytes = fs::read(class_path)
        .wrap_err_with(|| format!("Failed to read {}", class_path.display()))?;
    let class_file = ClassFile::parse(&bytes)
        .wrap_err_with(|| format!("Failed to parse classfile {}", class_path.display()))?;
    let relative = class_path
        .strip_prefix(classes_dir)
        .wrap_err("Classfile outside classes_dir")?
        .to_string_lossy()
        .replace('\\', "/");
    let package_dir = relative
        .rsplit_once('/')
        .map_or_else(String::new, |(dir, _)| dir.to_owned());
    let source_file_attr = class_file.source_file().map(str::to_owned);
    let mut supertypes = Vec::new();
    if let Some(super_name) = class_file.super_class_name()
        && super_name != "java/lang/Object"
    {
        supertypes.push(super_name.to_owned());
    }
    for iface in class_file.interface_names() {
        supertypes.push(iface.to_owned());
    }
    supertypes.sort();
    supertypes.dedup();
    let abi = ClassAbi::from_class_file(&class_file);
    Ok(AnalyzedClassFile {
        relative_class_path: relative,
        package_dir,
        source_file_attr,
        abi,
        supertypes,
    })
}

fn resolve_source_key_for_class(
    item: &AnalyzedClassFile,
    known_sources: &BTreeMap<String, PathBuf>,
) -> Option<String> {
    if let Some(source_file) = &item.source_file_attr {
        let candidate = if item.package_dir.is_empty() {
            source_file.clone()
        } else {
            format!("{}/{source_file}", item.package_dir)
        };
        if known_sources.contains_key(&candidate) {
            return Some(candidate);
        }
    }
    // Fallback: strip `$Inner` from class filename and append `.java`.
    let without_ext = item
        .relative_class_path
        .strip_suffix(".class")
        .unwrap_or(&item.relative_class_path);
    let top_level = without_ext
        .split_once('$')
        .map_or(without_ext, |(prefix, _)| prefix);
    let fallback = format!("{top_level}.java");
    known_sources.contains_key(&fallback).then_some(fallback)
}

fn scan_emitted_classes_for_sources(
    classes_dir: &Path,
    touched_packages: &BTreeSet<String>,
    batch_keys: &BTreeSet<String>,
) -> Result<BTreeMap<String, EmittedSourceData>> {
    let mut candidate_files = Vec::new();
    for pkg in touched_packages {
        let dir = if pkg.is_empty() {
            classes_dir.to_path_buf()
        } else {
            classes_dir.join(pkg)
        };
        if !dir.is_dir() {
            continue;
        }
        for entry in fs::read_dir(&dir)? {
            let path = entry?.path();
            if path.is_file()
                && path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("class"))
            {
                candidate_files.push(path);
            }
        }
    }

    let known_batch: BTreeMap<String, PathBuf> = batch_keys
        .iter()
        .map(|key| (key.clone(), PathBuf::new()))
        .collect();
    let analyzed: Vec<Result<AnalyzedClassFile>> = candidate_files
        .par_iter()
        .map(|path| analyze_class_file(classes_dir, path))
        .collect();

    let mut result: BTreeMap<String, EmittedSourceData> = BTreeMap::new();
    for item in analyzed {
        let item = item?;
        if let Some(source_key) = resolve_source_key_for_class(&item, &known_batch) {
            result.entry(source_key).or_default().merge(item);
        }
    }
    Ok(result)
}

fn run_incremental_javac_round(
    context: &ExecutionContext<'_>,
    source_set: &str,
    classpath: &[PathBuf],
    batch_sources: &[PathBuf],
    classes_dir: &Path,
    prepared_junit: Option<&junit_inputs::PreparedJunitInputs>,
    round: usize,
) -> Result<()> {
    let project_root = context.plan.cache_dir.join("project");
    let argfile = project_root.join(format!("javac-{source_set}-incremental.args"));
    write_javac_no_ap_argfile(context, &argfile, classpath, batch_sources, classes_dir)?;

    let mut command = Command::new(javac_executable(&context.plan.java));
    context.plan.host.configure_java_process(&mut command);
    let java_trust = context.plan.java_trust.configure_java(
        &mut command,
        true,
        context.plan.java.major_version,
    )?;
    command.arg(format!("@{}", argfile.display()));

    let tool_label = format!("javac-{source_set}-inc-{round}");
    context.plan.recheck_named_inputs()?;
    context.plan.recheck_named_sdk()?;
    if prepared_junit.is_some() {
        junit_inputs::PreparedJunitInputs::recheck(context.plan, &context.cancellation_token)?;
    }
    context.recheck_compiler_image()?;
    info!(
        target: ENGINE_TRACE_TARGET,
        source_set,
        round,
        sources = batch_sources.len(),
        "javac {source_set}: incremental round {round} compiling {} file(s)",
        batch_sources.len()
    );
    let output = run_command_capture_output(&context.cancellation_token, &mut command, &tool_label)
        .wrap_err_with(|| format!("Failed to run incremental javac for {source_set}"))?;
    JavaTrust::recheck_optional(java_trust.as_deref())?;
    trace_subprocess_bytes(
        context.plan,
        "java-tool",
        &tool_label,
        "stdout",
        &output.stdout,
    );
    trace_subprocess_bytes(
        context.plan,
        "java-tool",
        &tool_label,
        "stderr",
        &output.stderr,
    );

    let log_path = project_root.join(format!("javac-{source_set}.log"));
    let mut log = Vec::new();
    log.extend_from_slice(b"--- stdout ---\n");
    log.extend_from_slice(&output.stdout);
    log.extend_from_slice(b"\n--- stderr ---\n");
    log.extend_from_slice(&output.stderr);
    fs::write(&log_path, log)
        .wrap_err_with(|| format!("Failed to write {}", log_path.display()))?;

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
    Ok(())
}

fn map_sources_by_relative_key(
    sources: &[PathBuf],
    source_roots: &[&Path],
) -> Result<BTreeMap<String, PathBuf>> {
    let mut mapped = BTreeMap::new();
    for source in sources {
        let relative = source_roots
            .iter()
            .find_map(|root| source.strip_prefix(root).ok())
            .ok_or_else(|| {
                eyre::eyre!(
                    "Java source {} is outside expected source roots",
                    source.display()
                )
            })?;
        let key = relative.to_string_lossy().replace('\\', "/");
        mapped.insert(key, source.clone());
    }
    Ok(mapped)
}

fn hash_sources_parallel(
    sources: &BTreeMap<String, PathBuf>,
    stat_cache: Option<&DevStatHashCache>,
) -> Result<BTreeMap<String, String>> {
    let pairs: Vec<(&String, &PathBuf)> = sources.iter().collect();
    let hashed: Vec<Result<(String, String)>> = pairs
        .par_iter()
        .map(|(key, path)| {
            let hash = if let Some(cache) = stat_cache {
                cache.hash_file(path, ContentHashAlgorithm::Blake3)?
            } else {
                ContentHash::from_path(path, ContentHashAlgorithm::Blake3)?
            };
            Ok(((*key).clone(), hash.to_string()))
        })
        .collect();
    let mut out = BTreeMap::new();
    for item in hashed {
        let (key, hash) = item?;
        out.insert(key, hash);
    }
    Ok(out)
}

fn diff_source_hashes(
    previous: &BTreeMap<String, IncrementalSourceEntry>,
    current: &BTreeMap<String, String>,
) -> (BTreeSet<String>, Vec<String>) {
    let mut changed = BTreeSet::new();
    for (key, hash) in current {
        let unchanged = previous
            .get(key)
            .is_some_and(|entry| entry.content_hash == *hash);
        if !unchanged {
            changed.insert(key.clone());
        }
    }
    let deleted = previous
        .keys()
        .filter(|key| !current.contains_key(*key))
        .cloned()
        .collect();
    (changed, deleted)
}

fn diff_class_abis(
    previous: &BTreeMap<String, String>,
    current: &BTreeMap<String, String>,
) -> BTreeSet<String> {
    let mut changed = BTreeSet::new();
    for (class_name, prev_abi) in previous {
        if current.get(class_name) != Some(prev_abi) {
            changed.insert(class_name.clone());
        }
    }
    for (class_name, curr_abi) in current {
        if previous.get(class_name) != Some(curr_abi) {
            changed.insert(class_name.clone());
        }
    }
    changed
}

fn delete_emitted_classes(classes_dir: &Path, relative_paths: &[String]) -> Result<()> {
    for rel in relative_paths {
        let path = classes_dir.join(rel);
        if path.is_file() {
            fs::remove_file(&path)
                .wrap_err_with(|| format!("Failed to delete stale class {}", path.display()))?;
        }
    }
    Ok(())
}

fn all_emitted_classes_exist(classes_dir: &Path, manifest: &IncrementalJavacManifest) -> bool {
    manifest.sources.values().all(|entry| {
        entry
            .emitted_classes
            .iter()
            .all(|rel| classes_dir.join(rel).is_file())
    })
}

fn package_dir_of_source(source_key: &str) -> Option<&str> {
    source_key.rsplit_once('/').map(|(dir, _)| dir)
}

fn any_source_is_mixin_or_package_info(
    keys: &BTreeSet<String>,
    current_sources: &BTreeMap<String, PathBuf>,
    manifest: &IncrementalJavacManifest,
) -> Result<bool> {
    for key in keys {
        if manifest
            .sources
            .get(key)
            .is_some_and(|entry| entry.is_mixin_or_package_info)
        {
            return Ok(true);
        }
        if let Some(path) = current_sources.get(key)
            && source_is_mixin_or_package_info(key, path)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn source_is_mixin_or_package_info(source_key: &str, path: &Path) -> Result<bool> {
    if source_key.ends_with("package-info.java") || source_key.ends_with("module-info.java") {
        return Ok(true);
    }
    if !path.is_file() {
        return Ok(false);
    }
    let text = fs::read_to_string(path)
        .wrap_err_with(|| format!("Failed to inspect {}", path.display()))?;
    Ok(text.contains("@Mixin") || text.contains("@Pseudo"))
}

/// Finds uncompiled `.java` sources that mention the simple class name of any class whose
/// compile-time `ConstantValue` fields changed (since `javac` inlines primitive/`String` constants
/// directly into caller bytecode without emitting a `CONSTANT_Class` reference).
fn sources_mentioning_classes(
    current_sources: &BTreeMap<String, PathBuf>,
    already_compiled: &BTreeSet<String>,
    changed_constant_classes: &BTreeSet<String>,
) -> Result<Vec<String>> {
    let simple_names: BTreeSet<&str> = changed_constant_classes
        .iter()
        .filter_map(|internal| {
            let after_slash = internal.rsplit('/').next()?;
            let simple = after_slash.rsplit('$').next()?;
            (!simple.is_empty()).then_some(simple)
        })
        .collect();
    if simple_names.is_empty() {
        return Ok(Vec::new());
    }
    let candidates: Vec<(&String, &PathBuf)> = current_sources
        .iter()
        .filter(|(key, _)| !already_compiled.contains(*key))
        .collect();
    let hits: Vec<Result<Option<String>>> = candidates
        .par_iter()
        .map(|(key, path)| {
            let text = fs::read_to_string(path)
                .wrap_err_with(|| format!("Failed to scan {} for constant refs", path.display()))?;
            let matched = simple_names
                .iter()
                .any(|name| text_contains_java_identifier(&text, name));
            Ok(matched.then(|| (*key).clone()))
        })
        .collect();
    let mut result = Vec::new();
    for hit in hits {
        if let Some(key) = hit? {
            result.push(key);
        }
    }
    Ok(result)
}

fn text_contains_java_identifier(text: &str, ident: &str) -> bool {
    let bytes = text.as_bytes();
    let mut search_from = 0_usize;
    while let Some(offset) = text[search_from..].find(ident) {
        let start = search_from + offset;
        let end = start + ident.len();
        let prev_ok = start == 0 || !is_java_ident_byte(bytes[start - 1]);
        let next_ok = end == bytes.len() || !is_java_ident_byte(bytes[end]);
        if prev_ok && next_ok {
            return true;
        }
        search_from = start + 1;
    }
    false
}

fn is_java_ident_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
}

#[cfg(test)]
mod tests {
    use super::*;
    use sfm_bytecode::ConstantEntry;
    use std::env;

    fn find_test_javac() -> Option<PathBuf> {
        let exe_name = if cfg!(windows) { "javac.exe" } else { "javac" };
        if let Some(java_home) = env::var_os("JAVA_HOME") {
            let candidate = PathBuf::from(java_home).join("bin").join(exe_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        if let Some(path_var) = env::var_os("PATH") {
            for dir in env::split_paths(&path_var) {
                let candidate = dir.join(exe_name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let jbrsdk_roots = [
            manifest_dir
                .join("../../../../..")
                .join("sfm-toolchain-data-dir/minecraft-toolchain/jbrsdk/installs"),
            manifest_dir
                .join("../../../../../..")
                .join("sfm-toolchain-data-dir/minecraft-toolchain/jbrsdk/installs"),
        ];
        for root in jbrsdk_roots {
            if !root.is_dir() {
                continue;
            }
            if let Ok(entries) = fs::read_dir(&root) {
                for entry in entries.flatten() {
                    let candidate = entry.path().join("bin").join(exe_name);
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                    if let Ok(nested) = fs::read_dir(entry.path()) {
                        for sub in nested.flatten() {
                            let nested_candidate = sub.path().join("bin").join(exe_name);
                            if nested_candidate.is_file() {
                                return Some(nested_candidate);
                            }
                        }
                    }
                }
            }
        }
        None
    }

    fn run_raw_javac(
        javac: &Path,
        classpath: &[PathBuf],
        sources: &[PathBuf],
        classes_dir: &Path,
    ) -> Result<()> {
        fs::create_dir_all(classes_dir)?;
        let mut command = Command::new(javac);
        command.arg("-d").arg(classes_dir);
        if !classpath.is_empty() {
            let joined = env::join_paths(classpath)?;
            command.arg("-cp").arg(joined);
        }
        for source in sources {
            command.arg(source);
        }
        let output = command.output()?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            eyre::bail!("javac failed ({}): {stderr}", output.status);
        }
        Ok(())
    }

    #[test]
    fn inheritance_expansion_and_dependent_lookup_catches_subtypes_and_callers() {
        let mut sources = BTreeMap::new();
        sources.insert(
            "p/Base.java".to_owned(),
            IncrementalSourceEntry {
                content_hash: "h1".to_owned(),
                is_mixin_or_package_info: false,
                emitted_classes: vec!["p/Base.class".to_owned()],
                class_abis: BTreeMap::from([("p/Base".to_owned(), "abi1".to_owned())]),
                class_constant_hashes: BTreeMap::new(),
                class_supertypes: BTreeMap::new(),
                referenced_classes: Vec::new(),
            },
        );
        sources.insert(
            "p/Sub.java".to_owned(),
            IncrementalSourceEntry {
                content_hash: "h2".to_owned(),
                is_mixin_or_package_info: false,
                emitted_classes: vec!["p/Sub.class".to_owned()],
                class_abis: BTreeMap::from([("p/Sub".to_owned(), "abi2".to_owned())]),
                class_constant_hashes: BTreeMap::new(),
                class_supertypes: BTreeMap::from([("p/Sub".to_owned(), vec!["p/Base".to_owned()])]),
                referenced_classes: vec!["p/Base".to_owned()],
            },
        );
        sources.insert(
            "p/Caller.java".to_owned(),
            IncrementalSourceEntry {
                content_hash: "h3".to_owned(),
                is_mixin_or_package_info: false,
                emitted_classes: vec!["p/Caller.class".to_owned()],
                class_abis: BTreeMap::from([("p/Caller".to_owned(), "abi3".to_owned())]),
                class_constant_hashes: BTreeMap::new(),
                class_supertypes: BTreeMap::new(),
                referenced_classes: vec!["p/Sub".to_owned()],
            },
        );
        sources.insert(
            "p/Unrelated.java".to_owned(),
            IncrementalSourceEntry {
                content_hash: "h4".to_owned(),
                is_mixin_or_package_info: false,
                emitted_classes: vec!["p/Unrelated.class".to_owned()],
                class_abis: BTreeMap::from([("p/Unrelated".to_owned(), "abi4".to_owned())]),
                class_constant_hashes: BTreeMap::new(),
                class_supertypes: BTreeMap::new(),
                referenced_classes: vec!["java/lang/String".to_owned()],
            },
        );

        let manifest = IncrementalJavacManifest {
            schema_version: INCREMENTAL_MANIFEST_SCHEMA_VERSION,
            environment_fingerprint: "env".to_owned(),
            upstream_class_abis: BTreeMap::new(),
            upstream_constant_hashes: BTreeMap::new(),
            sources,
        };

        let initial = BTreeSet::from(["p/Base".to_owned()]);
        let expanded = manifest.expand_changed_subtypes(&initial, None);
        assert!(expanded.contains("p/Base"));
        assert!(expanded.contains("p/Sub"));

        let already = BTreeSet::from(["p/Base.java".to_owned()]);
        let dependents = manifest.dependent_sources(&expanded, &already);
        assert_eq!(
            dependents,
            vec!["p/Caller.java".to_owned(), "p/Sub.java".to_owned()]
        );
    }

    #[test]
    fn manifest_persists_and_reloads_atomically() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("javac-test.incremental.json");
        let manifest = IncrementalJavacManifest {
            schema_version: INCREMENTAL_MANIFEST_SCHEMA_VERSION,
            environment_fingerprint: "env-abc".to_owned(),
            upstream_class_abis: BTreeMap::from([("p/Main".to_owned(), "abi-m".to_owned())]),
            upstream_constant_hashes: BTreeMap::new(),
            sources: BTreeMap::from([(
                "p/Test.java".to_owned(),
                IncrementalSourceEntry {
                    content_hash: "blake3:1234".to_owned(),
                    is_mixin_or_package_info: false,
                    emitted_classes: vec!["p/Test.class".to_owned()],
                    class_abis: BTreeMap::from([("p/Test".to_owned(), "abi-t".to_owned())]),
                    class_constant_hashes: BTreeMap::new(),
                    class_supertypes: BTreeMap::new(),
                    referenced_classes: vec!["p/Main".to_owned()],
                },
            )]),
        };
        manifest.save_atomic(&path)?;
        assert!(IncrementalJavacManifest::has_current_schema(&path));
        assert_eq!(IncrementalJavacManifest::load(&path), Some(manifest));
        let stale_path = dir.path().join("stale-v1.json");
        fs::write(&stale_path, r#"{"schema_version":1,"sources":{}}"#)?;
        assert!(!IncrementalJavacManifest::has_current_schema(&stale_path));
        Ok(())
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "End-to-end incremental javac test verifies all 6 ABI, constant-inline, inner-class, mixin, and upstream scenarios sequentially."
    )]
    fn real_javac_incremental_end_to_end_scenarios() -> Result<()> {
        let Some(javac) = find_test_javac() else {
            return Ok(());
        };
        let dir = tempfile::tempdir()?;
        let main_src = dir.path().join("src/main/java");
        let main_classes = dir.path().join("classes/main");
        let main_manifest = dir.path().join("javac-main.incremental.json");
        let test_src = dir.path().join("src/test/java");
        let test_classes = dir.path().join("classes/test");
        let test_manifest = dir.path().join("javac-test.incremental.json");
        fs::create_dir_all(main_src.join("p"))?;
        fs::create_dir_all(main_src.join("q"))?;
        fs::create_dir_all(test_src.join("t"))?;

        let base_java = main_src.join("p/Base.java");
        let sub_java = main_src.join("p/Sub.java");
        let caller_java = main_src.join("q/Caller.java");
        let consts_java = main_src.join("p/Consts.java");
        let const_user_java = main_src.join("q/ConstUser.java");
        let outer_java = main_src.join("p/Outer.java");
        let mixin_java = main_src.join("p/FakeMixin.java");
        let unrelated_java = main_src.join("q/Unrelated.java");

        fs::write(
            &base_java,
            "package p;\npublic class Base {\n    public int compute() { return 10; }\n}\n",
        )?;
        fs::write(&sub_java, "package p;\npublic class Sub extends Base {}\n")?;
        fs::write(
            &caller_java,
            "package q;\nimport p.Sub;\npublic class Caller {\n    public long invoke(Sub s) { return s.compute(); }\n}\n",
        )?;
        fs::write(
            &consts_java,
            "package p;\npublic class Consts {\n    public static final int MAGIC = 100001;\n}\n",
        )?;
        fs::write(
            &const_user_java,
            "package q;\nimport p.Consts;\npublic class ConstUser {\n    public static int read() { return Consts.MAGIC; }\n}\n",
        )?;
        fs::write(
            &outer_java,
            "package p;\npublic class Outer {\n    public static class Inner {}\n}\n",
        )?;
        fs::write(&mixin_java, "package p;\npublic class FakeMixin {}\n")?;
        fs::write(
            &unrelated_java,
            "package q;\npublic class Unrelated {\n    public String ok() { return \"ok\"; }\n}\n",
        )?;

        let test_caller_java = test_src.join("t/TestCaller.java");
        let test_unrelated_java = test_src.join("t/TestUnrelated.java");
        let test_extra_java = test_src.join("t/TestExtra.java");
        fs::write(
            &test_caller_java,
            "package t;\nimport p.Base;\npublic class TestCaller {\n    public long check() { return new Base().compute(); }\n}\n",
        )?;
        fs::write(
            &test_unrelated_java,
            "package t;\npublic class TestUnrelated {\n    public int id() { return 1; }\n}\n",
        )?;
        fs::write(
            &test_extra_java,
            "package t;\npublic class TestExtra {\n    public int id() { return 2; }\n}\n",
        )?;

        let main_sources = vec![
            base_java.clone(),
            sub_java.clone(),
            caller_java.clone(),
            consts_java.clone(),
            const_user_java.clone(),
            outer_java.clone(),
            mixin_java.clone(),
            unrelated_java.clone(),
        ];
        let test_sources = vec![
            test_caller_java.clone(),
            test_unrelated_java.clone(),
            test_extra_java.clone(),
        ];

        // Initial clean build for main and test.
        run_raw_javac(&javac, &[], &main_sources, &main_classes)?;
        let main_roots = [main_src.as_path()];
        let main_req = IncrementalJavacRequest {
            source_set: "main",
            source_roots: &main_roots,
            sources: &main_sources,
            classpath: &[],
            classes_dir: &main_classes,
            manifest_path: &main_manifest,
            upstream_manifest_path: None,
            environment_fingerprint: "env-1",
            require_clean_on_mixin: true,
            prepared_junit: None,
        };
        record_clean_incremental_manifest_with_cache(&main_req, None)?;

        let test_cp = vec![main_classes.clone()];
        run_raw_javac(&javac, &test_cp, &test_sources, &test_classes)?;
        let test_roots = [test_src.as_path()];
        let test_req = IncrementalJavacRequest {
            source_set: "test",
            source_roots: &test_roots,
            sources: &test_sources,
            classpath: &test_cp,
            classes_dir: &test_classes,
            manifest_path: &test_manifest,
            upstream_manifest_path: Some(&main_manifest),
            environment_fingerprint: "env-test-1",
            require_clean_on_mixin: false,
            prepared_junit: None,
        };
        record_clean_incremental_manifest_with_cache(&test_req, None)?;

        // Verify external java/lang/* classes were pruned from manifest.
        let loaded_main = IncrementalJavacManifest::load(&main_manifest)
            .ok_or_else(|| eyre::eyre!("expected saved main manifest"))?;
        assert!(
            !loaded_main.sources["q/Unrelated.java"]
                .referenced_classes
                .iter()
                .any(|cls| cls.starts_with("java/")),
            "external JDK classes must be pruned from manifest"
        );

        // 1. Method-body edit: compiles only Base.java (1 file, 1 round); test is NoOpAbiUnchanged.
        fs::write(
            &base_java,
            "package p;\npublic class Base {\n    public int compute() { return 42; }\n}\n",
        )?;
        let mut compiled_batches: Vec<Vec<PathBuf>> = Vec::new();
        let outcome = try_incremental_javac_with_runner(&main_req, None, &mut |cp, batch, _| {
            compiled_batches.push(batch.to_vec());
            run_raw_javac(&javac, cp, batch, &main_classes)
        })?;
        assert_eq!(
            outcome,
            IncrementalJavacOutcome::Compiled {
                compiled_files: 1,
                rounds: 1,
            }
        );
        assert_eq!(compiled_batches, vec![vec![base_java.clone()]]);

        let test_outcome =
            try_incremental_javac_with_runner(&test_req, None, &mut |cp, batch, _| {
                run_raw_javac(&javac, cp, batch, &test_classes)
            })?;
        assert_eq!(test_outcome, IncrementalJavacOutcome::NoOpAbiUnchanged);

        // 2. Signature change (int -> long): recompiles Base, then Sub + Caller via inheritance expansion;
        //    and downstream test recompiles ONLY TestCaller (not TestUnrelated/TestExtra).
        fs::write(
            &base_java,
            "package p;\npublic class Base {\n    public long compute() { return 42L; }\n}\n",
        )?;
        compiled_batches.clear();
        let outcome = try_incremental_javac_with_runner(&main_req, None, &mut |cp, batch, _| {
            compiled_batches.push(batch.to_vec());
            run_raw_javac(&javac, cp, batch, &main_classes)
        })?;
        assert_eq!(
            outcome,
            IncrementalJavacOutcome::Compiled {
                compiled_files: 3,
                rounds: 2,
            }
        );
        assert!(compiled_batches[1].contains(&sub_java));
        assert!(compiled_batches[1].contains(&caller_java));
        assert!(!compiled_batches[1].contains(&unrelated_java));

        compiled_batches.clear();
        let test_outcome =
            try_incremental_javac_with_runner(&test_req, None, &mut |cp, batch, _| {
                compiled_batches.push(batch.to_vec());
                run_raw_javac(&javac, cp, batch, &test_classes)
            })?;
        assert_eq!(
            test_outcome,
            IncrementalJavacOutcome::Compiled {
                compiled_files: 1,
                rounds: 1,
            }
        );
        assert_eq!(compiled_batches, vec![vec![test_caller_java]]);

        // 3. `static final` constant change (100001 -> 200002): must recompile ConstUser even though
        //    ConstUser.class had no CONSTANT_Class reference to p/Consts, updating its constant pool!
        fs::write(
            &consts_java,
            "package p;\npublic class Consts {\n    public static final int MAGIC = 200002;\n}\n",
        )?;
        compiled_batches.clear();
        let outcome = try_incremental_javac_with_runner(&main_req, None, &mut |cp, batch, _| {
            compiled_batches.push(batch.to_vec());
            run_raw_javac(&javac, cp, batch, &main_classes)
        })?;
        assert_eq!(
            outcome,
            IncrementalJavacOutcome::Compiled {
                compiled_files: 2,
                rounds: 2,
            }
        );
        assert_eq!(compiled_batches[1], vec![const_user_java]);
        let const_user_bytes = fs::read(main_classes.join("q/ConstUser.class"))?;
        let const_user_class = ClassFile::parse(&const_user_bytes)?;
        let has_new_constant = const_user_class
            .constant_pool
            .entries()
            .iter()
            .any(|entry| matches!(entry, ConstantEntry::Integer(200_002)));
        let has_old_constant = const_user_class
            .constant_pool
            .entries()
            .iter()
            .any(|entry| matches!(entry, ConstantEntry::Integer(100_001)));
        assert!(
            has_new_constant,
            "ConstUser.class must inline new constant 200002"
        );
        assert!(
            !has_old_constant,
            "ConstUser.class must not retain stale 100001"
        );

        // 4. Inner-class deletion: removing Outer$Inner deletes stale Outer$Inner.class.
        assert!(main_classes.join("p/Outer$Inner.class").is_file());
        fs::write(&outer_java, "package p;\npublic class Outer {}\n")?;
        let outcome = try_incremental_javac_with_runner(&main_req, None, &mut |cp, batch, _| {
            run_raw_javac(&javac, cp, batch, &main_classes)
        })?;
        assert!(matches!(outcome, IncrementalJavacOutcome::Compiled { .. }));
        assert!(
            !main_classes.join("p/Outer$Inner.class").exists(),
            "stale inner class must be deleted"
        );

        // 5. `@Mixin` edit triggers NeedsCleanBuild so Mixin AP regenerates refmaps cleanly.
        fs::write(
            &mixin_java,
            "package p;\n// @Mixin\npublic class FakeMixin {}\n",
        )?;
        let outcome = try_incremental_javac_with_runner(&main_req, None, &mut |cp, batch, _| {
            run_raw_javac(&javac, cp, batch, &main_classes)
        })?;
        assert_eq!(
            outcome,
            IncrementalJavacOutcome::NeedsCleanBuild("edited mixin or package-info")
        );

        Ok(())
    }
}
