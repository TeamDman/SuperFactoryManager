//! Core-owned membership and project-file selection for named projections.
//!
//! The public catalog chooses Minecraft version and explicit feature names.
//! This metadata only describes authored inputs and supported build targets;
//! it cannot choose a projection key, output root, historical tree, or preset.
//! Membership is resolved before selected file bytes are read or rendered.

use super::candidate_lock::checked_directory;
use super::candidate_lock::checked_file;
use super::candidate_lock::is_reparse;
use super::context::ProjectionContext;
use super::core_file_inventory::CoreFileInventory;
use super::core_network_layout::NETWORK_REGISTRATION_PATH;
use super::core_network_layout::validate_network_context;
use super::directive_scanner::ScannedSource;
use super::directive_scanner::scan;
use super::project_layout::validate_target_project;
use super::projection_definition::SUPPORTED_TARGETS;
use super::projection_name::ProjectionName;
use super::provenance::sha256;
use super::render_java_source;
use super::sfm_projection_feature_registry::SfmProjectionFeatureRegistry;
use super::sync::MANIFEST_FILE;
use super::sync::ProjectedArtifact;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use rayon::prelude::*;
use sha2::Digest as _;
use sha2::Sha256;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashSet;
use std::fs;
use std::io::Read as _;
use std::iter::once;
#[cfg(target_os = "linux")]
use std::os::unix::fs::OpenOptionsExt as _;
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;
use std::str::from_utf8;
use walkdir::WalkDir;
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;

pub const CORE_ROOT: &str = "platform/minecraft/core-liquid-template";
pub const CORE_METADATA_PATH: &str = "platform/minecraft/project-inputs.json";
pub const MAX_CORE_METADATA_BYTES: u64 = 8 * 1024 * 1024;
pub const MAX_CORE_FILE_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_CORE_PROJECTION_BYTES: u64 = 512 * 1024 * 1024;

const REQUIRED_PROJECT_FILES: &[&str] = &[
    "build.gradle",
    "settings.gradle",
    "gradle.properties",
    "gradlew",
    "gradlew.bat",
    "sfm-toolchain.lock.json",
    "gradle/wrapper/gradle-wrapper.properties",
    "gradle/wrapper/gradle-wrapper.jar",
];

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct CoreProjectInputs {
    pub schema_version: u32,
    pub targets: BTreeMap<String, BuildTargetMetadata>,
    /// Sparse rules for canonical src/... output paths. Unmentioned files in
    /// core/src are shared. A rule replaces that default; no match omits it.
    pub source_rules: BTreeMap<String, Vec<InputVariant>>,
    /// Overrides for outputs still supplied by private variants or aliases.
    pub project_files: BTreeMap<String, Vec<InputVariant>>,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct BuildTargetMetadata {
    pub java_major: u16,
    pub loader: String,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct InputVariant {
    /// Zero-output reference-only companion beside an exact membership/path rule.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub reference_template: Option<String>,
    /// Exact, portable path below core-liquid-template; never repository-root
    /// paths, globs, Git objects, or paths outside the core authoring boundary.
    pub input: String,
    #[facet(default)]
    pub when: InputPredicate,
    /// Opt in to controlled rendering for non-Java text. Every Java output is
    /// rendered regardless of this flag; binary assets remain exact by default.
    #[facet(default)]
    pub template: bool,
}

#[derive(Clone, Debug, Default, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct InputPredicate {
    /// Stable matrix IDs. An empty list does not constrain the target.
    #[facet(default)]
    pub targets: Vec<String>,
    #[facet(default)]
    pub all_features: Vec<String>,
    /// At least one must be enabled when this list is nonempty.
    #[facet(default)]
    pub any_features: Vec<String>,
    #[facet(default)]
    pub none_features: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SelectedCoreInput {
    pub reference_template: Option<String>,
    pub input: String,
    pub template: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CoreSelection {
    pub target_id: String,
    pub build_target: BuildTargetMetadata,
    pub inputs: BTreeMap<String, SelectedCoreInput>,
    pub omitted_paths: BTreeSet<String>,
    minecraft_version: String,
    feature_flags: BTreeMap<String, bool>,
    target_flags: BTreeMap<String, bool>,
}

impl CoreProjectInputs {
    /// Parse bounded, typed authoring metadata without consulting a filesystem.
    ///
    /// # Errors
    ///
    /// Rejects unsupported schemas, duplicate JSON fields/path keys, unknown
    /// fields/flags/targets, unsafe paths, and contradictory membership rules.
    #[tracing::instrument(name = "core_inputs.parse", skip_all)]
    pub fn from_json(input: &str, registry: &SfmProjectionFeatureRegistry) -> Result<Self> {
        ensure!(
            input.len() as u64 <= MAX_CORE_METADATA_BYTES,
            "core project metadata exceeds the {MAX_CORE_METADATA_BYTES}-byte limit"
        );
        reject_duplicate_object_keys(input)?;
        let metadata: Self =
            facet_json::from_str(input).wrap_err("could not parse core project inputs")?;
        metadata.validate(registry)?;
        Ok(metadata)
    }

    /// Validate authoring paths and registered predicate names independently of
    /// which catalog entry will select them. Inactive typoed rules still fail.
    ///
    /// # Errors
    ///
    /// Rejects unsupported versions, loaders or JDK lines, invalid predicates,
    /// nonportable paths, case aliases, and file/directory output collisions.
    #[cfg_attr(
        feature = "tracy",
        tracing::instrument(level = "info", skip_all, name = "oracle_validate_metadata")
    )]
    pub fn validate(&self, registry: &SfmProjectionFeatureRegistry) -> Result<()> {
        self.validate_with(|feature| registry.contains(feature))
    }

    fn validate_with(&self, is_registered: impl Fn(&str) -> bool) -> Result<()> {
        ensure!(
            self.schema_version == 1,
            "unsupported core project-input schema"
        );
        ensure!(
            !self.targets.is_empty(),
            "core project inputs declare no build targets"
        );
        for (id, target) in &self.targets {
            ensure!(supported_target(id), "unsupported core build target `{id}`");
            let (loader, java_major) = expected_build_target(id);
            ensure!(
                target.loader == loader && target.java_major == java_major,
                "core target `{id}` requires loader `{loader}` and Java {java_major}"
            );
        }
        let mut outputs = BTreeSet::new();
        let mut inputs = BTreeSet::new();
        for (output, variants) in &self.source_rules {
            validate_output_path(output)?;
            ensure!(
                output.starts_with("src/"),
                "source rule `{output}` must use a src/... output"
            );
            outputs.insert(output.as_str());
            validate_variants(output, variants, &is_registered, &mut inputs)?;
        }
        for (output, variants) in &self.project_files {
            validate_output_path(output)?;
            ensure!(
                !output.starts_with("src/"),
                "project file `{output}` must not shadow source rules"
            );
            ensure!(
                outputs.insert(output.as_str()),
                "duplicate core output `{output}`"
            );
            validate_variants(output, variants, &is_registered, &mut inputs)?;
        }
        validate_path_collisions(outputs.iter().copied(), "core output")?;
        validate_path_collisions(inputs.iter().copied(), "core input")?;
        Ok(())
    }
}

/// Discover same-path files and read file membership headers once for all contexts.
/// The legacy build and asset variant stores remain private authoring inputs.
///
/// # Errors
///
/// Rejects a wrong core layout, reparse/symlink paths, nonregular source entries,
/// nonportable names, case aliases, or file/directory collisions.
#[tracing::instrument(level = "info", skip_all, name = "oracle_discover_inputs")]
pub fn discover_core_source_files(core_root: &Path) -> Result<CoreFileInventory> {
    let root = checked_core_root(core_root)?;
    let mut inventory = CoreFileInventory::default();
    #[cfg(windows)]
    let mut directories = super::core_input_leases::DirectoryLeases::default();
    for entry in WalkDir::new(&root)
        .follow_links(false)
        .sort_by_file_name()
        .min_depth(1)
        .into_iter()
        .filter_entry(|entry| {
            entry.depth() != 1
                || entry
                    .file_name()
                    .to_str()
                    .is_none_or(super::core_file_inventory::is_discoverable)
        })
    {
        let entry = entry.wrap_err("cannot enumerate core source names")?;
        // WalkDir visits parents before children without following links. Check
        // each node once rather than rechecking its whole ancestry per leaf.
        // Windows enumeration already carries the entry's no-follow metadata;
        // reuse that fresh invocation data, not a second path lookup. Other
        // platforms still query symlink_metadata through WalkDir. Acquisition
        // independently validates the selected path and opens fresh file bytes.
        let metadata = entry.metadata()?;
        ensure!(
            !is_reparse(&metadata),
            "core source traverses a reparse point"
        );
        let relative = portable_path(entry.path().strip_prefix(&root)?)?;
        if metadata.is_dir() {
            validate_output_path(&relative)?;
        } else {
            ensure!(
                metadata.is_file(),
                "core source entry is not a regular file"
            );
            validate_output_path(&relative)?;
            #[cfg(windows)]
            let path = directories.prepare(&root, &relative)?;
            #[cfg(not(windows))]
            let path = checked_file(&root, &relative)?;
            let file = open_core_file(&path, &relative)?;
            inventory
                .discover_file(relative.clone(), file)
                .wrap_err_with(|| format!("cannot inspect project file `{relative}`"))?;
        }
    }
    validate_path_collisions(inventory.paths.iter().map(String::as_str), "core source")?;
    Ok(inventory)
}

/// Resolve source membership and project variants using only Minecraft and
/// explicit flags. This function performs no reads or output writes.
///
/// # Errors
///
/// Rejects inconsistent context booleans, unknown predicate names, multiple
/// matching variants, unsafe inventories, and colliding selected output paths.
pub fn select_core_inputs(
    metadata: &CoreProjectInputs,
    context: &ProjectionContext,
    source_inventory: &CoreFileInventory,
) -> Result<CoreSelection> {
    metadata.validate_with(|feature| context.features.contains_key(feature))?;
    select_validated_core_inputs(metadata, context, source_inventory, None)
}

/// A borrowed proof of structural validation for an exact feature registry.
/// Neither metadata nor registry can mutate while this selector is in use.
pub(super) struct ValidatedCoreInputs<'a> {
    metadata: &'a CoreProjectInputs,
    registry: &'a SfmProjectionFeatureRegistry,
}

impl CoreProjectInputs {
    pub(super) fn validated_selector<'a>(
        &'a self,
        registry: &'a SfmProjectionFeatureRegistry,
    ) -> Result<ValidatedCoreInputs<'a>> {
        self.validate(registry)?;
        Ok(ValidatedCoreInputs {
            metadata: self,
            registry,
        })
    }

    pub(super) fn select_from_validated_metadata(
        &self,
        context: &ProjectionContext,
        source_inventory: &CoreFileInventory,
    ) -> Result<CoreSelection> {
        select_validated_core_inputs(self, context, source_inventory, None)
    }
}

impl ValidatedCoreInputs<'_> {
    pub(super) fn select(
        &self,
        context: &ProjectionContext,
        source_inventory: &CoreFileInventory,
    ) -> Result<CoreSelection> {
        ensure!(
            context
                .features
                .keys()
                .map(String::as_str)
                .eq(self.registry.names()),
            "validated selector feature registry changed"
        );
        select_validated_core_inputs(self.metadata, context, source_inventory, None)
    }

    /// Share only successful path-set checks within this invocation. Context,
    /// predicates and selected membership are still recomputed each time.
    pub(super) fn select_with_snapshot(
        &self,
        context: &ProjectionContext,
        source_inventory: &CoreFileInventory,
        snapshot: &mut CoreInputSnapshot,
    ) -> Result<CoreSelection> {
        ensure!(
            context
                .features
                .keys()
                .map(String::as_str)
                .eq(self.registry.names()),
            "validated selector feature registry changed"
        );
        select_validated_core_inputs(
            self.metadata,
            context,
            source_inventory,
            Some(&mut snapshot.path_checks),
        )
    }
}

fn select_validated_core_inputs(
    metadata: &CoreProjectInputs,
    context: &ProjectionContext,
    source_inventory: &CoreFileInventory,
    mut path_checks: Option<&mut PathCollisionChecks>,
) -> Result<CoreSelection> {
    let target_id = target_id(context)?;
    let build_target = metadata
        .targets
        .get(target_id)
        .ok_or_else(|| eyre::eyre!("core inputs do not declare build target `{target_id}`"))?;
    validate_target_flags(context, target_id, &build_target.loader)?;
    let mut selected = BTreeMap::new();
    let mut omitted_paths = BTreeSet::new();
    for output in &source_inventory.paths {
        validate_output_path(output)?;
        if !metadata.source_rules.contains_key(output)
            && !metadata.project_files.contains_key(output)
        {
            if !source_inventory.includes(output, context)? {
                omitted_paths.insert(output.clone());
                continue;
            }
            selected.insert(
                output.clone(),
                SelectedCoreInput {
                    reference_template: None,
                    input: output.clone(),
                    template: source_inventory.is_template(output),
                },
            );
        }
    }
    for (output, variants) in metadata.source_rules.iter().chain(&metadata.project_files) {
        let mut matches = variants
            .iter()
            .filter(|variant| variant.when.matches(target_id, &context.features));
        let chosen = matches.next();
        ensure!(
            matches.next().is_none(),
            "core output `{output}` has more than one matching input variant"
        );
        if let Some(variant) = chosen {
            if !source_inventory.includes(&variant.input, context)? {
                omitted_paths.insert(output.clone());
                continue;
            }
            ensure!(
                selected
                    .insert(
                        output.clone(),
                        SelectedCoreInput {
                            reference_template: variant.reference_template.clone(),
                            input: variant.input.clone(),
                            template: variant.template
                                || source_inventory.has_file_condition(&variant.input)
                        }
                    )
                    .is_none(),
                "core output `{output}` is selected more than once"
            );
        } else {
            omitted_paths.insert(output.clone());
        }
    }
    validate_path_collisions_reusing(
        selected.keys().chain(&omitted_paths).map(String::as_str),
        "selected core output",
        path_checks.as_deref_mut(),
    )?;
    validate_path_collisions_reusing(
        selected.values().map(|input| input.input.as_str()),
        "selected core input",
        path_checks,
    )?;
    Ok(CoreSelection {
        target_id: target_id.to_owned(),
        build_target: build_target.clone(),
        inputs: selected,
        omitted_paths,
        minecraft_version: context.minecraft_version.clone(),
        feature_flags: context.features.clone(),
        target_flags: context.targets.clone(),
    })
}

/// Read only selected core-owned inputs and produce ordinary project artifacts.
/// Every Java output receives the established generated banner. Exact-copy
/// assets preserve bytes; locked Gradle wrappers receive a checked Java bootstrap.
///
/// # Errors
///
/// Rejects unsafe selected paths, changed selection context, oversized inputs,
/// invalid directives/UTF-8, unreviewed network layouts, forbidden environment/key selectors, and incomplete
/// or version-incorrect standalone Gradle inputs. Performs no output writes.
pub fn collect_core_artifacts(
    core_root: &Path,
    selection: &CoreSelection,
    context: &ProjectionContext,
) -> Result<BTreeMap<String, ProjectedArtifact>> {
    collect_core_artifacts_impl(core_root, selection, context, None)
}

/// Bytes safely acquired during this invocation, never reused across commands.
/// The root binding prevents accidental reuse for a different authored tree.
#[derive(Default)]
pub(super) struct CoreInputSnapshot {
    root: Option<PathBuf>,
    files: BTreeMap<String, SnapshotInput>,
    total_bytes: u64,
    path_checks: PathCollisionChecks,
    #[cfg(windows)]
    directories: super::core_input_leases::DirectoryLeases,
}

struct SnapshotInput {
    bytes: Vec<u8>,
    identity: String,
}

impl CoreInputSnapshot {
    #[tracing::instrument(level = "info", skip_all, name = "oracle_preload_selected_inputs")]
    pub(super) fn preload(&mut self, root: &Path, selection: &CoreSelection) -> Result<()> {
        self.bind_root(root)?;
        let mut seen = BTreeSet::new();
        // Keep the first output's order when several outputs share one input.
        // Failures and budget accounting remain deterministic, not race ordered.
        let missing = selection
            .inputs
            .values()
            .flat_map(|selected| {
                once(selected.input.as_str()).chain(selected.reference_template.as_deref())
            })
            .filter(|input| !self.files.contains_key(*input) && seen.insert(*input))
            .collect::<Vec<_>>();
        // At most sixty-four bounded file buffers are in flight (1 GiB), never
        // an unbounded allocation of all inputs before checking the budget.
        // The real warm-command trace identified batch barriers in this phase;
        // a wider bounded window keeps workers busy without relaxing reads.
        for batch in missing.chunks(64) {
            #[cfg(windows)]
            let reads = {
                let prepared = batch
                    .iter()
                    .map(|relative| {
                        self.directories
                            .prepare(root, relative)
                            .wrap_err_with(|| format!("cannot prepare core input `{relative}`"))
                    })
                    .collect::<Vec<_>>();
                prepared
                    .into_par_iter()
                    .zip(batch.par_iter())
                    .map(|(path, relative)| {
                        path.and_then(|path| read_open_core_input(&path, relative))
                    })
                    .collect::<Vec<_>>()
            };
            #[cfg(not(windows))]
            let reads = batch
                .par_iter()
                .map(|relative| read_selected_input(root, relative))
                .collect::<Vec<_>>();
            for (relative, bytes) in batch.iter().zip(reads) {
                self.insert(relative, bytes?)?;
            }
        }
        Ok(())
    }

    fn bind_root(&mut self, root: &Path) -> Result<()> {
        if let Some(bound) = &self.root {
            ensure!(bound == root, "core input snapshot belongs to another root");
        } else {
            self.root = Some(root.to_owned());
        }
        Ok(())
    }

    fn insert(&mut self, relative: &str, bytes: Vec<u8>) -> Result<()> {
        self.total_bytes = add_to_budget(self.total_bytes, bytes.len() as u64)?;
        let identity = sha256(&bytes);
        self.files
            .insert(relative.to_owned(), SnapshotInput { bytes, identity });
        Ok(())
    }

    pub(super) fn read(&mut self, root: &Path, relative: &str) -> Result<Vec<u8>> {
        Ok(self.read_with_identity(root, relative)?.0.to_vec())
    }

    pub(super) fn read_with_identity(
        &mut self,
        root: &Path,
        relative: &str,
    ) -> Result<(&[u8], &str)> {
        self.bind_root(root)?;
        if !self.files.contains_key(relative) {
            #[cfg(windows)]
            let bytes = {
                let path = self
                    .directories
                    .prepare(root, relative)
                    .wrap_err_with(|| format!("cannot prepare core input `{relative}`"))?;
                read_open_core_input(&path, relative)?
            };
            #[cfg(not(windows))]
            let bytes = read_selected_input(root, relative)?;
            self.insert(relative, bytes)?;
        }
        let input = self
            .files
            .get(relative)
            .ok_or_else(|| eyre::eyre!("snapshot input disappeared"))?;
        Ok((&input.bytes, &input.identity))
    }
}

pub(super) fn collect_core_artifacts_with_snapshot(
    core_root: &Path,
    selection: &CoreSelection,
    context: &ProjectionContext,
    snapshot: &mut CoreInputSnapshot,
) -> Result<BTreeMap<String, ProjectedArtifact>> {
    collect_core_artifacts_impl(core_root, selection, context, Some(snapshot))
}

fn collect_core_artifacts_impl(
    core_root: &Path,
    selection: &CoreSelection,
    context: &ProjectionContext,
    mut snapshot: Option<&mut CoreInputSnapshot>,
) -> Result<BTreeMap<String, ProjectedArtifact>> {
    validate_collection_selection(selection, context)?;
    let root = checked_core_root(core_root)?;
    let mut artifacts = BTreeMap::new();
    let mut total_bytes = 0;
    for (output, selected) in &selection.inputs {
        validate_output_path(output)?;
        validate_input_path(&selected.input)?;
        let bytes = {
            #[cfg(feature = "tracy")]
            let _span = tracing::info_span!("oracle_acquire_core_input").entered();
            match snapshot.as_deref_mut() {
                Some(snapshot) => snapshot.read(&root, &selected.input)?,
                None => read_selected_input(&root, &selected.input)?,
            }
        };
        total_bytes = add_to_budget(total_bytes, bytes.len() as u64)?;
        let mut artifact = render_core_input(output, selected, bytes, context)?;
        attach_reference_template_with_snapshot(
            &root,
            selected,
            context,
            &mut artifact,
            snapshot.as_deref_mut(),
        )?;
        total_bytes = add_to_budget(total_bytes, artifact.output_bytes.len() as u64)?;
        ensure!(
            artifacts.insert(output.clone(), artifact).is_none(),
            "duplicate core artifact `{output}`"
        );
    }
    validate_collected_project(&artifacts, selection, context)?;
    Ok(artifacts)
}

#[cfg_attr(
    feature = "tracy",
    tracing::instrument(level = "info", skip_all, name = "oracle_validate_selection")
)]
pub(crate) fn validate_collection_selection(
    selection: &CoreSelection,
    context: &ProjectionContext,
) -> Result<()> {
    validate_collection_selection_impl(selection, context, None)
}

pub(super) fn validate_collection_selection_with_snapshot(
    selection: &CoreSelection,
    context: &ProjectionContext,
    snapshot: &mut CoreInputSnapshot,
) -> Result<()> {
    validate_collection_selection_impl(selection, context, Some(&mut snapshot.path_checks))
}

fn validate_collection_selection_impl(
    selection: &CoreSelection,
    context: &ProjectionContext,
    mut path_checks: Option<&mut PathCollisionChecks>,
) -> Result<()> {
    ensure!(
        selection.minecraft_version == context.minecraft_version
            && selection.feature_flags == context.features
            && selection.target_flags == context.targets,
        "core selection context changed before collection"
    );
    if selection.inputs.contains_key(NETWORK_REGISTRATION_PATH) {
        validate_network_context(&selection.target_id, context)?;
    }
    validate_path_collisions_reusing(
        selection.inputs.keys().map(String::as_str),
        "selected core output",
        path_checks.as_deref_mut(),
    )?;
    validate_path_collisions_reusing(
        selection.inputs.values().map(|input| input.input.as_str()),
        "selected core input",
        path_checks,
    )?;
    Ok(())
}

pub(super) fn validate_collected_project(
    artifacts: &BTreeMap<String, ProjectedArtifact>,
    selection: &CoreSelection,
    context: &ProjectionContext,
) -> Result<()> {
    for required in REQUIRED_PROJECT_FILES {
        ensure!(
            artifacts.contains_key(*required),
            "core projection is missing standalone Gradle input `{required}`"
        );
    }
    validate_target_project(artifacts, &selection.target_id, &context.minecraft_version)
}

/// The shared single-input renderer. Incremental comparisons must use this
/// implementation rather than a second Liquid/banner/selector pipeline.
/// Callers still own complete selection, project and aggregate-budget checks.
pub(crate) fn render_core_input(
    output: &str,
    selected: &SelectedCoreInput,
    bytes: Vec<u8>,
    context: &ProjectionContext,
) -> Result<ProjectedArtifact> {
    render_core_input_with(output, selected, bytes, context, render_java_source)
}

pub(super) fn render_core_input_with(
    output: &str,
    selected: &SelectedCoreInput,
    bytes: Vec<u8>,
    context: &ProjectionContext,
    mut render: impl FnMut(&str, &ProjectionContext) -> Result<String>,
) -> Result<ProjectedArtifact> {
    validate_output_path(output)?;
    validate_input_path(&selected.input)?;
    ensure!(
        bytes.len() as u64 <= MAX_CORE_FILE_BYTES,
        "core input exceeds byte limit"
    );
    let java = is_java(output);
    let mut artifact = ProjectedArtifact {
        related_references: None,
        source_path: format!("{CORE_ROOT}/{}", selected.input),
        output_bytes: bytes.clone(),
        source_bytes: bytes,
        overlay: None,
    };
    if java || selected.template {
        #[cfg(feature = "tracy")]
        let _span = tracing::info_span!("oracle_render_core_template").entered();
        let source = from_utf8(&artifact.source_bytes)
            .wrap_err_with(|| format!("core template `{}` is not UTF-8", selected.input))?;
        validate_core_template_selectors(source, output)?;
        if java {
            super::inputs::render_java_artifact_with(output, &mut artifact, context, &mut render)?;
        } else {
            let (bom, body) = source
                .strip_prefix('\u{feff}')
                .map_or(("", source), |body| ("\u{feff}", body));
            let rendered = render(body, context)
                .wrap_err_with(|| format!("cannot render core text `{}`", selected.input))?;
            artifact.output_bytes = Vec::with_capacity(bom.len() + rendered.len());
            artifact.output_bytes.extend_from_slice(bom.as_bytes());
            artifact.output_bytes.extend_from_slice(rendered.as_bytes());
        }
    }
    if output == "gradlew.bat"
        && context.features.get("locked_dependency_projection") == Some(&true)
        && selected.input.starts_with("build/versions/")
    {
        artifact.output_bytes = pinned_gradle_wrapper(&artifact.source_bytes)?;
    }
    if java || selected.template {
        let source = from_utf8(&artifact.source_bytes)?.trim_start_matches('\u{feff}');
        artifact.related_references = Some(super::reference_annotations::associations(
            source,
            &artifact.source_path,
            &artifact.source_bytes,
            context,
        )?);
    }
    Ok(artifact)
}

fn pinned_gradle_wrapper(source: &[u8]) -> Result<Vec<u8>> {
    const ANCHOR: &str = "@rem Find java.exe";
    const BOOTSTRAP: &str = "@rem Select the exact lock-pinned JBRSDK from the guarded checkout cache.\n@rem This setlocal scope does not change the user environment.\nset \"JAVA_HOME=\"\nwhere pwsh.exe >NUL 2>&1\nif %ERRORLEVEL% neq 0 (\n  echo ERROR: PowerShell 7 ^(pwsh.exe^) is required to verify the pinned SFM JBRSDK. 1>&2\n  goto fail\n)\nfor /f \"usebackq delims=\" %%i in (`pwsh.exe -NoProfile -File \"%APP_HOME%\\gradle\\sfm-pinned-jbr.ps1\"`) do set \"JAVA_HOME=%%i\"\nif not defined JAVA_HOME (\n  echo ERROR: SFM could not verify the pinned JBRSDK for this projection. 1>&2\n  goto fail\n)\n";
    let source = from_utf8(source).wrap_err("Gradle wrapper is not UTF-8")?;
    ensure!(
        source.matches(ANCHOR).count() == 1 && !source.contains("sfm-pinned-jbr.ps1"),
        "locked Gradle wrapper has an unexpected Java launcher shape"
    );
    let newline = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let insertion = BOOTSTRAP.replace('\n', newline);
    Ok(source
        .replacen(ANCHOR, &format!("{insertion}{ANCHOR}"), 1)
        .into_bytes())
}

#[cfg(test)]
pub(super) fn attach_reference_template(
    root: &Path,
    selected: &SelectedCoreInput,
    context: &ProjectionContext,
    artifact: &mut ProjectedArtifact,
) -> Result<()> {
    attach_reference_template_with_snapshot(root, selected, context, artifact, None)
}

pub(super) fn attach_reference_template_with_snapshot(
    root: &Path,
    selected: &SelectedCoreInput,
    context: &ProjectionContext,
    artifact: &mut ProjectedArtifact,
    snapshot: Option<&mut CoreInputSnapshot>,
) -> Result<()> {
    if let Some(path) = &selected.reference_template {
        let raw = match snapshot {
            Some(snapshot) => snapshot.read(root, path)?,
            None => read_selected_input(root, path)?,
        };
        ensure!(raw.len() <= 64 * 1024, "reference companion exceeds 64 KiB");
        let source = from_utf8(&raw)?;
        ensure!(
            super::render_java_source(source, context)?.is_empty(),
            "reference companion must emit zero bytes"
        );
        let mut declarations = super::reference_annotations::associations(
            source,
            &format!("{CORE_ROOT}/{path}"),
            &raw,
            context,
        )?;
        if let Some(existing) = &artifact.related_references {
            declarations
                .references
                .extend(existing.references.iter().cloned());
            declarations.references.sort_unstable();
            declarations.references.dedup();
            let mut identities = BTreeSet::new();
            declarations
                .references
                .retain(|reference| identities.insert(reference.identity()));
            declarations.conditions.extend(existing.conditions.clone());
            declarations
                .declarations
                .extend(existing.declarations.clone());
        }
        artifact.related_references = Some(declarations);
    }
    Ok(())
}

/// Resolve and render a complete standalone project from a checked core tree.
/// Registry validation remains caller-owned; no legacy metadata is consulted.
///
/// # Errors
///
/// Returns any validation, selection, safe-input read, or rendering failure.
pub fn prepare_core_artifacts(
    core_root: &Path,
    metadata: &CoreProjectInputs,
    context: &ProjectionContext,
    registry: &SfmProjectionFeatureRegistry,
) -> Result<BTreeMap<String, ProjectedArtifact>> {
    metadata.validate(registry)?;
    ensure!(
        context
            .features
            .keys()
            .map(String::as_str)
            .eq(registry.names()),
        "core context must explicitly resolve every registered feature and no unknown feature"
    );
    let inventory = discover_core_source_files(core_root)?;
    let selected = select_validated_core_inputs(metadata, context, &inventory, None)?;
    collect_core_artifacts(core_root, &selected, context)
}

impl InputPredicate {
    fn validate(&self, is_registered: &impl Fn(&str) -> bool) -> Result<()> {
        let mut targets = BTreeSet::new();
        for target in &self.targets {
            ensure!(
                supported_target(target),
                "unknown core predicate target `{target}`"
            );
            ensure!(
                targets.insert(target),
                "duplicate core predicate target `{target}`"
            );
        }
        for (name, features) in [
            ("all_features", &self.all_features),
            ("any_features", &self.any_features),
            ("none_features", &self.none_features),
        ] {
            let mut declared = BTreeSet::new();
            for feature in features {
                ensure!(
                    is_registered(feature),
                    "unknown core predicate feature `{feature}`"
                );
                ensure!(
                    declared.insert(feature),
                    "duplicate `{name}` feature `{feature}`"
                );
            }
        }
        ensure!(
            !self
                .all_features
                .iter()
                .any(|feature| self.none_features.contains(feature)),
            "core predicate requires a feature to be both enabled and disabled"
        );
        ensure!(
            self.any_features.is_empty()
                || self
                    .any_features
                    .iter()
                    .any(|feature| !self.none_features.contains(feature)),
            "core predicate forbids every any_features alternative"
        );
        Ok(())
    }

    fn matches(&self, target: &str, features: &BTreeMap<String, bool>) -> bool {
        (self.targets.is_empty() || self.targets.iter().any(|candidate| candidate == target))
            && self.all_features.iter().all(|feature| features[feature])
            && (self.any_features.is_empty()
                || self.any_features.iter().any(|feature| features[feature]))
            && self.none_features.iter().all(|feature| !features[feature])
    }
}

fn validate_variants<'a>(
    output: &str,
    variants: &'a [InputVariant],
    is_registered: &impl Fn(&str) -> bool,
    inputs: &mut BTreeSet<&'a str>,
) -> Result<()> {
    for variant in variants {
        validate_input_path(&variant.input)?;
        if let Some(path) = &variant.reference_template {
            validate_input_path(path)?;
            inputs.insert(path);
        }
        variant
            .when
            .validate(is_registered)
            .wrap_err_with(|| format!("core output `{output}`"))?;
        inputs.insert(&variant.input);
    }
    Ok(())
}

fn supported_target(target: &str) -> bool {
    SUPPORTED_TARGETS.iter().any(|(id, _)| *id == target)
}

fn expected_build_target(target: &str) -> (&'static str, u16) {
    let loader = if matches!(target, "1.19.2" | "1.19.4" | "1.20") {
        "forge"
    } else {
        "neoforge"
    };
    let java = match target {
        "26.1.2" => 25,
        "1.21.0" | "1.21.1" => 21,
        _ => 17,
    };
    (loader, java)
}

fn target_id(context: &ProjectionContext) -> Result<&'static str> {
    SUPPORTED_TARGETS
        .iter()
        .find(|(_, minecraft)| *minecraft == context.minecraft_version)
        .map(|(id, _)| *id)
        .ok_or_else(|| {
            eyre::eyre!(
                "unsupported core Minecraft version `{}`",
                context.minecraft_version
            )
        })
}

fn validate_target_flags(context: &ProjectionContext, target: &str, loader: &str) -> Result<()> {
    let mut expected = SUPPORTED_TARGETS
        .iter()
        .map(|(id, _)| (format!("mc_{}", id.replace('.', "_")), *id == target))
        .collect::<BTreeMap<_, _>>();
    expected.insert("forge".to_owned(), loader == "forge");
    expected.insert("neoforge".to_owned(), loader == "neoforge");
    ensure!(
        context.targets == expected,
        "core target booleans do not match the declared Minecraft version and loader"
    );
    Ok(())
}

pub(super) fn checked_core_root(root: &Path) -> Result<PathBuf> {
    ensure!(
        root.ends_with(Path::new(CORE_ROOT)),
        "core source root must use the fixed platform/minecraft/core-liquid-template layout"
    );
    checked_directory(root)
}

fn validate_input_path(path: &str) -> Result<()> {
    ProjectionName::validate(path)?;
    ensure!(
        !path.split('/').any(|part| [".git", ".gradle", ".idea"]
            .iter()
            .any(|name| part.eq_ignore_ascii_case(name)))
            && !path.split('/').next().is_some_and(
                |part| part.eq_ignore_ascii_case("run") || part.eq_ignore_ascii_case("target")
            ),
        "core input `{path}` names runtime, Git or IDE state"
    );
    Ok(())
}

pub(super) fn validate_output_path(path: &str) -> Result<()> {
    ProjectionName::validate(path)?;
    ensure!(
        !path.split('/').any(|part| [".git", ".gradle", ".idea"]
            .iter()
            .any(|name| part.eq_ignore_ascii_case(name)))
            && !path
                .split('/')
                .next()
                .is_some_and(|part| ["build", "run", "target"]
                    .iter()
                    .any(|name| part.eq_ignore_ascii_case(name)))
            && !path
                .split('/')
                .next()
                .is_some_and(|part| part.eq_ignore_ascii_case(MANIFEST_FILE)),
        "core output `{path}` names generated state or projection provenance"
    );
    Ok(())
}

fn portable_path(path: &Path) -> Result<String> {
    let parts = path
        .components()
        .map(|part| match part {
            Component::Normal(name) => name
                .to_str()
                .ok_or_else(|| eyre::eyre!("core path is not UTF-8")),
            _ => Err(eyre::eyre!("core path is not an exact relative path")),
        })
        .collect::<Result<Vec<_>>>()?;
    let path = parts.join("/");
    ProjectionName::validate(&path)?;
    Ok(path)
}

/// Bounded positive verdicts, never persisted and never based on timestamps.
/// The hash covers every exact path byte and its order with length framing.
/// Failed checks are never remembered, preserving deterministic diagnostics.
#[derive(Default)]
struct PathCollisionChecks {
    accepted: HashSet<[u8; 32]>,
}

fn path_set_identity<'a>(paths: impl Iterator<Item = &'a str>, domain: &[u8]) -> [u8; 32] {
    let mut digest = Sha256::new();
    digest.update(domain);
    for path in paths {
        digest.update((path.len() as u64).to_le_bytes());
        digest.update(path.as_bytes());
    }
    digest.finalize().into()
}

fn validate_path_collisions_reusing<'a>(
    paths: impl Iterator<Item = &'a str> + Clone,
    role: &str,
    checks: Option<&mut PathCollisionChecks>,
) -> Result<()> {
    let Some(checks) = checks else {
        return validate_path_collisions(paths, role);
    };
    let key = path_set_identity(paths.clone(), b"sfm:invocation_path_collision_check@1\0");
    if checks.accepted.contains(&key) {
        return Ok(());
    }
    validate_path_collisions(paths, role)?;
    if checks.accepted.len() < 64 {
        checks.accepted.insert(key);
    }
    Ok(())
}

fn validate_path_collisions<'a>(
    paths: impl IntoIterator<Item = &'a str>,
    role: &str,
) -> Result<()> {
    let mut files = Vec::new();
    for path in paths {
        ProjectionName::validate(path)?;
        let folded = path.to_ascii_lowercase();
        files.push((folded, path));
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    for pair in files.windows(2) {
        let (folded, path) = &pair[1];
        let (before, other) = &pair[0];
        if folded == before {
            ensure!(
                other == path,
                "{role} paths `{other}` and `{path}` collide by case"
            );
        }
    }
    files.dedup_by(|a, b| a.0 == b.0);
    // A folded directory-prefix group is contiguous in this sorted vector.
    // Adjacent members therefore prove consistent component spelling without
    // allocating a folded String for every repeated ancestor of every file.
    let mut previous: Option<(&str, &str)> = None;
    for (folded, path) in &files {
        if let Some((before, original)) = previous {
            let shared = folded
                .bytes()
                .zip(before.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            for (index, _) in folded
                .match_indices('/')
                .take_while(|(index, _)| *index < shared)
            {
                let prefix = &path[..index];
                let other = &original[..index];
                ensure!(
                    other == prefix,
                    "{role} path components `{other}` and `{prefix}` collide by case"
                );
            }
        }
        previous = Some((folded, path));
    }
    let file_names = files
        .iter()
        .map(|(folded, _)| folded.as_str())
        .collect::<HashSet<_>>();
    for (folded, path) in &files {
        for (index, _) in folded.match_indices('/') {
            ensure!(
                !file_names.contains(&folded[..index]),
                "{role} file `{path}` conflicts with an ancestor file"
            );
        }
    }
    Ok(())
}

#[cfg_attr(
    feature = "tracy",
    tracing::instrument(level = "info", skip_all, name = "oracle_read_selected_input")
)]
fn read_selected_input(root: &Path, relative: &str) -> Result<Vec<u8>> {
    let path = {
        #[cfg(feature = "tracy")]
        let _span = tracing::info_span!("oracle_validate_selected_path").entered();
        checked_file(root, relative)?
    };
    read_open_core_input(&path, relative)
}

pub(super) fn open_core_file(path: &Path, relative: &str) -> Result<fs::File> {
    #[cfg(feature = "tracy")]
    let _span = tracing::info_span!("oracle_open_selected_file").entered();
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "linux")]
    options.custom_flags(0o400_000); // O_NOFOLLOW, as for held directory reads.
    #[cfg(windows)]
    let () = {
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0);
    };
    let file = options
        .open(path)
        .wrap_err_with(|| format!("cannot open selected core input `{relative}`"))?;
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file() && !is_reparse(&metadata),
        "selected core input is a reparse point or non-file at `{relative}`"
    );
    Ok(file)
}

fn read_open_core_input(path: &Path, relative: &str) -> Result<Vec<u8>> {
    let file = open_core_file(path, relative)?;
    ensure!(
        file.metadata()?.len() <= MAX_CORE_FILE_BYTES,
        "core input `{relative}` exceeds the {MAX_CORE_FILE_BYTES}-byte limit"
    );
    let mut bytes = Vec::new();
    let () = {
        #[cfg(feature = "tracy")]
        let _span = tracing::info_span!("oracle_read_selected_bytes").entered();
        file.take(MAX_CORE_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .wrap_err_with(|| format!("cannot read selected core input `{relative}`"))?;
    };
    ensure!(
        bytes.len() as u64 <= MAX_CORE_FILE_BYTES,
        "core input `{relative}` exceeds the {MAX_CORE_FILE_BYTES}-byte limit"
    );
    Ok(bytes)
}

pub(super) fn add_to_budget(current: u64, additional: u64) -> Result<u64> {
    let next = current
        .checked_add(additional)
        .ok_or_else(|| eyre::eyre!("core projection byte budget overflow"))?;
    ensure!(
        next <= MAX_CORE_PROJECTION_BYTES,
        "core projection source/output bytes exceed the {MAX_CORE_PROJECTION_BYTES}-byte limit"
    );
    Ok(next)
}

fn is_java(path: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("java"))
}

fn validate_core_template_selectors(source: &str, path: &str) -> Result<()> {
    // Java's BOM is preserved by render_java_artifact and must not hide the
    // first whole-line directive from this same parsed-selector inspection.
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    if let ScannedSource::Template(template) = scan(source)? {
        for (selector, line) in template.referenced_selectors {
            ensure!(
                selector == "minecraft_version",
                "core template `{path}` line {line}: production selection may only case on minecraft_version, not `{selector}`; use explicit feature flags"
            );
        }
    }
    Ok(())
}

/// Every JSON object, not just the root map, needs duplicate-name refusal:
/// Facet map insertion can otherwise replace an authored path silently.
fn reject_duplicate_object_keys(input: &str) -> Result<()> {
    let bytes = input.as_bytes();
    let mut position = 0;
    let mut containers: Vec<Option<BTreeSet<String>>> = Vec::new();
    while position < bytes.len() {
        match bytes[position] {
            b'{' => {
                containers.push(Some(BTreeSet::new()));
                position += 1;
            }
            b'[' => {
                containers.push(None);
                position += 1;
            }
            b'}' | b']' => {
                containers.pop();
                position += 1;
            }
            b'"' => {
                let start = position;
                position += 1;
                let mut closed = false;
                while position < bytes.len() {
                    match bytes[position] {
                        b'\\' => position = (position + 2).min(bytes.len()),
                        b'"' => {
                            position += 1;
                            closed = true;
                            break;
                        }
                        _ => position += 1,
                    }
                }
                let mut next = position;
                while next < bytes.len() && bytes[next].is_ascii_whitespace() {
                    next += 1;
                }
                if closed
                    && bytes.get(next) == Some(&b':')
                    && let Some(Some(keys)) = containers.last_mut()
                {
                    let key: String = facet_json::from_str(&input[start..position])
                        .wrap_err("invalid core metadata object key")?;
                    ensure!(
                        keys.insert(key.clone()),
                        "duplicate core metadata key `{key}`"
                    );
                }
            }
            _ => position += 1,
        }
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::symlink;

    fn registry() -> SfmProjectionFeatureRegistry {
        SfmProjectionFeatureRegistry::test_registry(["alpha", "beta"])
    }

    pub(in crate::source_projection) fn context(version: &str, alpha: bool) -> ProjectionContext {
        let target = SUPPORTED_TARGETS
            .iter()
            .find(|(_, minecraft)| *minecraft == version)
            .unwrap()
            .0;
        let (loader, _) = expected_build_target(target);
        let mut targets = SUPPORTED_TARGETS
            .iter()
            .map(|(id, _)| (format!("mc_{}", id.replace('.', "_")), *id == target))
            .collect::<BTreeMap<_, _>>();
        targets.insert("forge".to_owned(), loader == "forge");
        targets.insert("neoforge".to_owned(), loader == "neoforge");
        ProjectionContext {
            minecraft_version: version.to_owned(),
            preset: "arbitrary/nested/key".to_owned(),
            environment: "dev".to_owned(),
            projection_key: "arbitrary/nested/key".to_owned(),
            features: BTreeMap::from([("alpha".to_owned(), alpha), ("beta".to_owned(), false)]),
            targets,
        }
    }

    fn variant(input: &str) -> InputVariant {
        InputVariant {
            reference_template: None,
            input: input.to_owned(),
            when: InputPredicate::default(),
            template: false,
        }
    }

    fn metadata() -> CoreProjectInputs {
        CoreProjectInputs {
            schema_version: 1,
            targets: SUPPORTED_TARGETS
                .iter()
                .map(|(id, _)| {
                    let (loader, java_major) = expected_build_target(id);
                    (
                        (*id).to_owned(),
                        BuildTargetMetadata {
                            java_major,
                            loader: loader.to_owned(),
                        },
                    )
                })
                .collect(),
            source_rules: BTreeMap::new(),
            project_files: BTreeMap::new(),
        }
    }

    pub(in crate::source_projection) struct Fixture {
        _temp: tempfile::TempDir,
        pub(in crate::source_projection) core: PathBuf,
        pub(in crate::source_projection) metadata: CoreProjectInputs,
    }

    impl Fixture {
        pub(in crate::source_projection) fn new() -> Self {
            let temp = tempfile::tempdir().unwrap();
            let core = temp.path().join(CORE_ROOT);
            fs::create_dir_all(core.join("src/main/java")).unwrap();
            fs::write(core.join("src/main/java/Shared.java"), b"class Shared {}\n").unwrap();
            let mut fixture = Self {
                _temp: temp,
                core,
                metadata: metadata(),
            };
            for output in REQUIRED_PROJECT_FILES {
                let input = format!("build/common/{output}");
                let bytes: &[u8] = match *output {
                    "gradle.properties" => b"minecraft_version=1.19.2\nmod_version=4.34.0\n",
                    "settings.gradle" => b"rootProject.name = 'sfm-1.19.2'\n",
                    "gradle/wrapper/gradle-wrapper.properties" => {
                        b"distributionUrl=https\\://example.invalid/gradle-7.5-bin.zip\n"
                    }
                    "gradle/wrapper/gradle-wrapper.jar" => b"\0\xff\x01wrapper",
                    _ => b"fixture\n",
                };
                fixture.write(&input, bytes);
                fixture
                    .metadata
                    .project_files
                    .insert((*output).to_owned(), vec![variant(&input)]);
            }
            fixture
        }

        pub(in crate::source_projection) fn write(&self, input: &str, bytes: &[u8]) {
            let path = self.core.join(input);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }

        pub(in crate::source_projection) fn prepare(
            &self,
            context: &ProjectionContext,
        ) -> Result<BTreeMap<String, ProjectedArtifact>> {
            prepare_core_artifacts(&self.core, &self.metadata, context, &registry())
        }
    }

    #[test]
    fn unreviewed_network_layout_refuses_collection_before_any_selected_source_read() {
        let mut resolved = context("1.19.2", false);
        for name in [
            "packet_transport_private",
            "client_inbox",
            "client_program_signing",
            "multiplayer_packets",
            "manager_operator_queries",
        ] {
            resolved.features.insert(name.to_owned(), false);
        }
        resolved
            .features
            .insert("packet_transport_private".to_owned(), true);
        let selected = select_core_inputs(
            &metadata(),
            &resolved,
            &CoreFileInventory::from_paths([NETWORK_REGISTRATION_PATH.to_owned()]),
        )
        .unwrap();
        let absent_root = Path::new("uncreated-core-layout-refusal-fixture");
        let error = collect_core_artifacts(absent_root, &selected, &resolved).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("unreviewed partial network layout")
        );

        resolved.features.remove("client_program_signing");
        let selected = select_core_inputs(
            &metadata(),
            &resolved,
            &CoreFileInventory::from_paths([NETWORK_REGISTRATION_PATH.to_owned()]),
        )
        .unwrap();
        let error = collect_core_artifacts(absent_root, &selected, &resolved).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("explicitly resolve `client_program_signing`")
        );
    }

    #[test]
    fn synthetic_baseline_registry_can_still_collect_a_network_source() {
        let fixture = Fixture::new();
        fixture.write(NETWORK_REGISTRATION_PATH, b"class SFMPackets {}\n");
        let artifacts = fixture.prepare(&context("1.19.2", false)).unwrap();
        assert!(artifacts.contains_key(NETWORK_REGISTRATION_PATH));
    }

    #[test]
    fn invocation_snapshot_preserves_renderer_results_across_contexts() {
        let mut fixture = Fixture::new();
        fixture.write("build/common/gradle.properties", b"{% case minecraft_version %}\n{% when \"1.19.2\" %}\nminecraft_version=1.19.2\n{% else %}\nminecraft_version=1.19.4\n{% endcase %}\nmod_version=4.34.0\n");
        fixture
            .metadata
            .project_files
            .get_mut("gradle.properties")
            .unwrap()[0]
            .template = true;
        fixture.write("build/common/settings.gradle", b"{% case minecraft_version %}\n{% when \"1.19.2\" %}\nrootProject.name = 'sfm-1.19.2'\n{% else %}\nrootProject.name = 'sfm-1.19.4'\n{% endcase %}\n");
        fixture
            .metadata
            .project_files
            .get_mut("settings.gradle")
            .unwrap()[0]
            .template = true;
        let inventory = discover_core_source_files(&fixture.core).unwrap();
        let mut snapshot = CoreInputSnapshot::default();
        for target in ["1.19.2", "1.19.4"] {
            for enabled in [false, true] {
                let context = context(target, enabled);
                let selection =
                    select_core_inputs(&fixture.metadata, &context, &inventory).unwrap();
                let fresh = collect_core_artifacts(&fixture.core, &selection, &context).unwrap();
                let reused = collect_core_artifacts_with_snapshot(
                    &fixture.core,
                    &selection,
                    &context,
                    &mut snapshot,
                )
                .unwrap();
                assert_eq!(fresh.len(), reused.len());
                for (path, expected) in fresh {
                    assert_eq!(expected.source_bytes, reused[&path].source_bytes);
                    assert_eq!(expected.output_bytes, reused[&path].output_bytes);
                    assert_eq!(expected.source_path, reused[&path].source_path);
                }
            }
        }
    }

    #[test]
    fn snapshot_is_root_bound_and_a_new_invocation_observes_content_changes() {
        let fixture = Fixture::new();
        let mut snapshot = CoreInputSnapshot::default();
        let path = "src/main/java/Shared.java";
        let original = snapshot.read(&fixture.core, path).unwrap();
        assert_eq!(
            snapshot.read_with_identity(&fixture.core, path).unwrap().1,
            sha256(&original)
        );
        fixture.write(path, b"class Changed {}\n");
        assert_eq!(snapshot.read(&fixture.core, path).unwrap(), original);
        assert_eq!(
            snapshot.read_with_identity(&fixture.core, path).unwrap().1,
            sha256(&original)
        );
        assert_eq!(
            CoreInputSnapshot::default()
                .read_with_identity(&fixture.core, path)
                .unwrap()
                .1,
            sha256(b"class Changed {}\n")
        );
        assert_eq!(
            CoreInputSnapshot::default()
                .read(&fixture.core, path)
                .unwrap(),
            b"class Changed {}\n"
        );
        let other = Fixture::new();
        assert!(snapshot.read(&other.core, path).is_err());
        assert!(
            CoreInputSnapshot::default()
                .read(&fixture.core, "../escape")
                .is_err()
        );
    }

    #[test]
    fn bounded_parallel_snapshot_preserves_bytes_identity_root_budget_and_error_order() {
        let fixture = Fixture::new();
        let context = context("1.19.2", false);
        let inventory = discover_core_source_files(&fixture.core).unwrap();
        let mut selection = select_core_inputs(&fixture.metadata, &context, &inventory).unwrap();
        let mut snapshot = CoreInputSnapshot::default();
        snapshot.preload(&fixture.core, &selection).unwrap();
        // Cross several bounded windows while the first invocation's directory
        // leases remain held. Creating and deleting ordinary children stays valid.
        for index in 0..33 {
            let path = format!("src/main/java/Batch{index:02}.java");
            fs::write(
                fixture.core.join(&path),
                format!("class Batch{index} {{}}\n"),
            )
            .unwrap();
            selection.inputs.insert(
                path.clone(),
                SelectedCoreInput {
                    reference_template: None,
                    input: path,
                    template: true,
                },
            );
        }
        snapshot.preload(&fixture.core, &selection).unwrap();
        for input in selection.inputs.values() {
            let expected = read_selected_input(&fixture.core, &input.input).unwrap();
            let (bytes, identity) = snapshot
                .read_with_identity(&fixture.core, &input.input)
                .unwrap();
            assert_eq!(bytes, expected);
            assert_eq!(identity, sha256(&expected));
        }
        let other = Fixture::new();
        assert!(snapshot.preload(&other.core, &selection).is_err());
        selection
            .inputs
            .retain(|path, _| path == "src/main/java/Shared.java");
        let mut bounded = CoreInputSnapshot {
            total_bytes: MAX_CORE_PROJECTION_BYTES - 1,
            ..CoreInputSnapshot::default()
        };
        assert!(bounded.preload(&fixture.core, &selection).is_err());
        assert!(bounded.files.is_empty());
        selection.inputs = BTreeMap::from([
            (
                "src/01Missing.java".into(),
                SelectedCoreInput {
                    reference_template: None,
                    input: "fragments/z-first-missing.java".into(),
                    template: true,
                },
            ),
            (
                "src/02Missing.java".into(),
                SelectedCoreInput {
                    reference_template: None,
                    input: "fragments/a-second-missing.java".into(),
                    template: true,
                },
            ),
        ]);
        let error = CoreInputSnapshot::default()
            .preload(&fixture.core, &selection)
            .err()
            .unwrap();
        assert!(format!("{error:#}").contains("z-first-missing"));
    }

    #[test]
    fn borrowed_validated_selector_matches_fresh_selection_and_rejects_registry_changes() {
        let fixture = Fixture::new();
        let registered = registry();
        let selector = fixture.metadata.validated_selector(&registered).unwrap();
        let mut snapshot = CoreInputSnapshot::default();
        let mut inventory = discover_core_source_files(&fixture.core).unwrap();
        for target in ["1.19.2", "1.19.4"] {
            for enabled in [false, true] {
                let context = context(target, enabled);
                assert_eq!(
                    selector.select(&context, &inventory).unwrap(),
                    select_core_inputs(&fixture.metadata, &context, &inventory).unwrap()
                );
                assert_eq!(
                    selector
                        .select_with_snapshot(&context, &inventory, &mut snapshot)
                        .unwrap(),
                    selector.select(&context, &inventory).unwrap()
                );
            }
        }
        inventory.paths.insert("src/main/java/Added.java".into());
        let mut context = context("1.19.2", false);
        assert_eq!(
            selector.select(&context, &inventory).unwrap(),
            select_core_inputs(&fixture.metadata, &context, &inventory).unwrap()
        );
        assert_eq!(
            selector
                .select_with_snapshot(&context, &inventory, &mut snapshot)
                .unwrap(),
            selector.select(&context, &inventory).unwrap()
        );
        for bad in [
            "src/.git/config",
            "target/temporary.txt",
            "src/CON.java",
            "src\\bad.java",
        ] {
            let mut changed = inventory.clone();
            changed.paths.insert(bad.to_owned());
            assert!(
                selector
                    .select_with_snapshot(&context, &changed, &mut snapshot)
                    .is_err()
            );
        }
        context
            .features
            .insert("unexpected_registry_change".into(), true);
        assert!(selector.select(&context, &inventory).is_err());
        assert!(
            selector
                .select_with_snapshot(&context, &inventory, &mut snapshot)
                .is_err()
        );
    }

    #[test]
    fn ordinary_java_and_exact_binary_inputs_remain_core_owned_and_read_only() {
        let fixture = Fixture::new();
        let before = fs::read(fixture.core.join("src/main/java/Shared.java")).unwrap();
        let files = fixture.prepare(&context("1.19.2", false)).unwrap();
        let java = &files["src/main/java/Shared.java"];
        assert_eq!(
            java.source_path,
            format!("{CORE_ROOT}/src/main/java/Shared.java")
        );
        assert_eq!(java.source_bytes, before);
        assert!(
            java.output_bytes
                .starts_with(b"// GENERATED by sfm-propagate-changes;")
        );
        assert_eq!(
            files["gradle/wrapper/gradle-wrapper.jar"].source_bytes,
            files["gradle/wrapper/gradle-wrapper.jar"].output_bytes
        );
        assert!(
            files
                .values()
                .all(|file| file.source_path.starts_with(CORE_ROOT) && file.overlay.is_none())
        );
        assert_eq!(
            fs::read(fixture.core.join("src/main/java/Shared.java")).unwrap(),
            before
        );
        assert!(!fixture.core.parent().unwrap().join("projections").exists());
    }

    #[test]
    fn disabled_source_and_asset_membership_is_decided_before_reads_and_rendering() {
        let mut fixture = Fixture::new();
        fixture.write("src/main/java/Disabled.java", b"{% malformed forever %}\n");
        let mut disabled = variant("src/main/java/Disabled.java");
        disabled.when.all_features.push("alpha".to_owned());
        fixture
            .metadata
            .source_rules
            .insert("src/main/java/Disabled.java".to_owned(), vec![disabled]);
        let mut missing = variant("assets/missing.png");
        missing.when.all_features.push("alpha".to_owned());
        fixture.metadata.source_rules.insert(
            "src/main/resources/assets/example.png".to_owned(),
            vec![missing],
        );
        let files = fixture.prepare(&context("1.19.2", false)).unwrap();
        assert!(!files.contains_key("src/main/java/Disabled.java"));
        assert!(!files.contains_key("src/main/resources/assets/example.png"));
        assert!(fixture.prepare(&context("1.19.2", true)).is_err());
    }

    #[test]
    fn explicit_fragment_replaces_shared_default_without_rendering_the_replaced_file() {
        let mut fixture = Fixture::new();
        fixture.write("src/main/java/Shared.java", b"{% bad ignored primary %}\n");
        fixture.write("build/fragments/Shared.java", b"{% case minecraft_version %}\n{% when \"1.19.2\", \"1.19.4\" %}\nclass Shared { int old; }\n{% else %}\nclass Shared { int newer; }\n{% endcase %}\n");
        fixture.metadata.source_rules.insert(
            "src/main/java/Shared.java".to_owned(),
            vec![variant("build/fragments/Shared.java")],
        );
        let files = fixture.prepare(&context("1.19.2", false)).unwrap();
        assert!(
            std::str::from_utf8(&files["src/main/java/Shared.java"].output_bytes)
                .unwrap()
                .contains("int old")
        );
        assert_eq!(
            files["src/main/java/Shared.java"].source_path,
            format!("{CORE_ROOT}/build/fragments/Shared.java")
        );
        assert!(!files.contains_key("build/fragments/Shared.java"));
    }

    #[test]
    fn mirrored_files_render_at_their_own_paths_and_guards_decide_membership() {
        let fixture = Fixture::new();
        let script = b"{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}\r\n{% project_file_if features.alpha %}\r\nWrite-Output test\r\n";
        fixture.write("check.ps1", script);
        fixture.write("gradle/empty.gradle", b"");
        fixture.write(
            "disabled.txt",
            b"{% project_file_unless features.alpha or features.beta %}\nfeature off\n",
        );
        let body = b"literal\n{% if features.alpha %}\non\n{% else %}\noff\n{% endif %}\n";
        fixture.write("gradle/demo.gradle", body);
        fixture.write("src/test/resources/example.txt", body);
        fixture.write("gradle/opaque.bin", b"{% if features.alpha %}\n\0raw");
        fixture.write(
            "src/test/java/Test.java",
            b"{% project_file_if features.alpha %}\nclass Test {}\n",
        );
        let inventory = discover_core_source_files(&fixture.core).unwrap();
        for enabled in [true, false] {
            let context = context("1.19.2", enabled);
            let selected = select_core_inputs(&fixture.metadata, &context, &inventory).unwrap();
            let artifacts = collect_core_artifacts(&fixture.core, &selected, &context).unwrap();
            assert_eq!(selected.omitted_paths.contains("check.ps1"), !enabled);
            assert_eq!(selected.omitted_paths.contains("disabled.txt"), enabled);
            if !enabled {
                assert_eq!(artifacts["disabled.txt"].output_bytes, b"feature off\n");
            }
            assert_eq!(artifacts.contains_key("src/test/java/Test.java"), enabled);
            assert!(artifacts["gradle/empty.gradle"].output_bytes.is_empty());
            assert_eq!(
                artifacts["gradle/opaque.bin"].output_bytes,
                b"{% if features.alpha %}\n\0raw"
            );
            for file in ["gradle/demo.gradle", "src/test/resources/example.txt"] {
                assert_eq!(
                    artifacts[file].output_bytes,
                    if enabled {
                        b"literal\non\n".as_slice()
                    } else {
                        b"literal\noff\n".as_slice()
                    }
                );
            }
            if enabled {
                let artifact = &artifacts["check.ps1"];
                assert_eq!(artifact.output_bytes, b"Write-Output test\r\n");
                assert_eq!(artifact.source_bytes, script);
                assert!(
                    artifacts["src/test/java/Test.java"]
                        .output_bytes
                        .starts_with(b"// GENERATED")
                );
            } else {
                assert!(!artifacts.contains_key("check.ps1"));
            }
        }
        let other =
            select_core_inputs(&fixture.metadata, &context("1.20.1", true), &inventory).unwrap();
        assert!(other.omitted_paths.contains("check.ps1"));
    }

    #[test]
    fn an_inactive_file_guard_still_validates_every_condition_name() {
        let fixture = Fixture::new();
        fixture.write(
            "guarded.txt",
            b"{% project_file_if features.alpha %}\n{% project_file_unless features.beta or features.unknown %}\n",
        );
        let inventory = discover_core_source_files(&fixture.core).unwrap();
        let error = select_core_inputs(&fixture.metadata, &context("1.19.2", false), &inventory)
            .unwrap_err();
        assert!(format!("{error:#}").contains("features.unknown"));
    }

    #[test]
    fn selected_java_always_renders_while_non_java_text_requires_opt_in() {
        let mut fixture = Fixture::new();
        fixture.write("src/main/java/Shared.java", b"{% if features.alpha %}\nclass Enabled {}\n{% else %}\nclass Disabled {}\n{% endif %}\n");
        fixture.write(
            "build/plain.txt",
            b"{% if features.alpha %}\nliteral text\n{% endif %}\n",
        );
        fixture
            .metadata
            .project_files
            .insert("plain.txt".to_owned(), vec![variant("build/plain.txt")]);
        let mut templated = variant("build/plain.txt");
        templated.template = true;
        fixture
            .metadata
            .project_files
            .insert("rendered.txt".to_owned(), vec![templated]);
        let files = fixture.prepare(&context("1.19.2", true)).unwrap();
        assert!(
            std::str::from_utf8(&files["src/main/java/Shared.java"].output_bytes)
                .unwrap()
                .contains("class Enabled {}")
        );
        assert_eq!(
            files["plain.txt"].output_bytes,
            files["plain.txt"].source_bytes
        );
        assert_eq!(files["rendered.txt"].output_bytes, b"literal text\n");
    }

    #[test]
    fn locked_wrapper_selects_pinned_java_without_changing_plain_bytes() {
        let selected = SelectedCoreInput {
            reference_template: None,
            input: "build/versions/1.21.1/gradlew.bat".to_owned(),
            template: false,
        };
        let source = b"@echo off\r\n@rem Find java.exe\r\nset JAVA_EXE=java.exe\r\n".to_vec();
        let plain = render_core_input(
            "gradlew.bat",
            &selected,
            source.clone(),
            &context("1.21.1", false),
        )
        .unwrap();
        assert_eq!(plain.output_bytes, source);
        let mut locked_context = context("1.21.1", false);
        locked_context
            .features
            .insert("locked_dependency_projection".to_owned(), true);
        let locked =
            render_core_input("gradlew.bat", &selected, source.clone(), &locked_context).unwrap();
        assert_eq!(locked.source_bytes, source);
        assert!(
            std::str::from_utf8(&locked.output_bytes)
                .unwrap()
                .contains("pwsh.exe -NoProfile -File")
        );
        assert!(locked.output_bytes.windows(2).any(|pair| pair == b"\r\n"));
        assert!(
            render_core_input(
                "gradlew.bat",
                &selected,
                b"unexpected wrapper".to_vec(),
                &locked_context
            )
            .is_err()
        );
        let old_overlay = SelectedCoreInput {
            input: "build/features/locked_dependency_projection/1.19.2/gradlew.bat".to_owned(),
            ..selected
        };
        let old = render_core_input("gradlew.bat", &old_overlay, source.clone(), &locked_context)
            .unwrap();
        assert_eq!(old.output_bytes, source);
    }

    #[test]
    fn java_and_opted_in_text_preserve_bom_without_hiding_initial_directives() {
        let mut fixture = Fixture::new();
        let source = "\u{feff}{% if features.alpha %}\nclass Enabled {}\n{% else %}\nclass Disabled {}\n{% endif %}\n";
        fixture.write("src/main/java/Shared.java", source.as_bytes());
        fixture.write("build/bom.txt", source.as_bytes());
        let mut text = variant("build/bom.txt");
        text.template = true;
        fixture
            .metadata
            .project_files
            .insert("bom.txt".to_owned(), vec![text]);
        let files = fixture.prepare(&context("1.19.2", true)).unwrap();
        let java = std::str::from_utf8(&files["src/main/java/Shared.java"].output_bytes).unwrap();
        assert!(java.starts_with("\u{feff}// GENERATED"));
        assert!(java.contains("class Enabled {}") && !java.contains("class Disabled {}"));
        assert_eq!(
            files["bom.txt"].output_bytes,
            "\u{feff}class Enabled {}\n".as_bytes()
        );
    }

    #[test]
    fn release_dev_and_arbitrary_keys_do_not_change_production_selection() {
        let fixture = Fixture::new();
        let mut release = context("1.19.2", false);
        release.environment = "release".to_owned();
        release.preset = "sfm-dev/misleading-name".to_owned();
        release.projection_key = "sfm-dev/misleading-name".to_owned();
        let dev = context("1.19.2", false);
        let release_files = fixture.prepare(&release).unwrap();
        let dev_files = fixture.prepare(&dev).unwrap();
        assert_eq!(
            release_files.keys().collect::<Vec<_>>(),
            dev_files.keys().collect::<Vec<_>>()
        );
        for (path, release_file) in release_files {
            let mut dev_file = dev_files[&path].clone();
            let mut release_file = release_file;
            if let Some(references) = &release_file.related_references {
                assert_eq!(references.projection_key, release.projection_key);
                let dev_references = dev_file.related_references.as_ref().unwrap();
                assert_eq!(dev_references.projection_key, dev.projection_key);
                assert_ne!(references.context_sha256, dev_references.context_sha256);
                assert_eq!(references.references, dev_references.references);
            }
            release_file.related_references = None;
            dev_file.related_references = None;
            assert_eq!(
                release_file, dev_file,
                "production bytes changed for {path}"
            );
        }
        for selector in ["environment", "preset", "projection_key"] {
            fixture.write("src/main/java/Shared.java", format!("{{% case   {selector} %}}\n{{% when \"dev\" %}}\nclass Forbidden {{}}\n{{% else %}}\nclass Other {{}}\n{{% endcase %}}\n").as_bytes());
            assert!(fixture.prepare(&dev).is_err(), "accepted {selector}");
        }
    }

    #[test]
    fn any_all_none_and_target_predicates_resolve_without_environment_inference() {
        let mut declared = metadata();
        let mut input = variant("fragments/Conditional.java");
        input.when.targets = vec!["1.19.2".to_owned()];
        input.when.all_features = vec!["alpha".to_owned()];
        input.when.any_features = vec!["alpha".to_owned(), "beta".to_owned()];
        input.when.none_features = vec!["beta".to_owned()];
        declared
            .source_rules
            .insert("src/main/java/Conditional.java".to_owned(), vec![input]);
        let empty = CoreFileInventory::default();
        assert!(
            select_core_inputs(&declared, &context("1.19.2", true), &empty)
                .unwrap()
                .inputs
                .contains_key("src/main/java/Conditional.java")
        );
        assert!(
            select_core_inputs(&declared, &context("1.19.2", false), &empty)
                .unwrap()
                .omitted_paths
                .contains("src/main/java/Conditional.java")
        );
        assert!(
            select_core_inputs(&declared, &context("1.20.1", true), &empty)
                .unwrap()
                .inputs
                .is_empty()
        );
    }

    #[test]
    fn multiple_matching_variants_fail_instead_of_last_writer_wins() {
        let mut declared = metadata();
        declared.source_rules.insert(
            "src/main/java/Duplicate.java".to_owned(),
            vec![variant("fragments/One.java"), variant("fragments/Two.java")],
        );
        assert!(
            select_core_inputs(
                &declared,
                &context("1.19.2", false),
                &CoreFileInventory::default()
            )
            .is_err()
        );
    }

    #[test]
    fn unknown_targets_features_duplicates_and_contradictory_predicates_fail_even_inactive() {
        for bad in [
            "target",
            "feature",
            "duplicates",
            "contradiction",
            "any_forbidden",
        ] {
            let mut declared = metadata();
            let mut input = variant("fragments/One.java");
            match bad {
                "target" => input.when.targets = vec!["1.21".to_owned()],
                "feature" => input.when.all_features = vec!["misspelled".to_owned()],
                "duplicates" => {
                    input.when.none_features = vec!["alpha".to_owned(), "alpha".to_owned()]
                }
                "contradiction" => {
                    input.when.all_features = vec!["alpha".to_owned()];
                    input.when.none_features = vec!["alpha".to_owned()];
                }
                "any_forbidden" => {
                    input.when.any_features = vec!["alpha".to_owned()];
                    input.when.none_features = vec!["alpha".to_owned()];
                }
                _ => unreachable!(),
            }
            declared
                .source_rules
                .insert("src/main/java/One.java".to_owned(), vec![input]);
            assert!(declared.validate(&registry()).is_err(), "accepted {bad}");
        }
    }

    #[test]
    fn ordered_collision_scan_matches_independent_prefix_model() {
        fn reference(paths: &[&str]) -> bool {
            let mut files = BTreeMap::new();
            let mut prefixes = BTreeMap::new();
            for path in paths {
                if ProjectionName::validate(path).is_err() {
                    return false;
                }
                if let Some(other) = files.insert(path.to_ascii_lowercase(), *path)
                    && other != *path
                {
                    return false;
                }
                for index in path
                    .match_indices('/')
                    .map(|(index, _)| index)
                    .chain(std::iter::once(path.len()))
                {
                    let prefix = &path[..index];
                    if let Some(other) = prefixes.insert(prefix.to_ascii_lowercase(), prefix)
                        && other != prefix
                    {
                        return false;
                    }
                }
            }
            for folded in files.keys() {
                for (index, _) in folded.match_indices('/') {
                    if files.contains_key(&folded[..index]) {
                        return false;
                    }
                }
            }
            true
        }
        let corpus = [
            "src/a.java",
            "SRC/b.java",
            "src/dir/A.java",
            "src/Dir/B.java",
            "src/dir/a.java",
            "src/dir/A",
            "src/dir/A/B.java",
            "src/dir/A.txt",
            "src/dir/A-/C.java",
            "src/dir/a!/C.java",
            "src/file",
            "src/file.txt",
            "src/file/Child.java",
            "../bad",
            "src\\bad",
            "src/日本語/A.java",
        ];
        for first in corpus {
            for second in corpus {
                for third in corpus {
                    let paths = [first, second, third];
                    assert_eq!(
                        validate_path_collisions(paths, "fixture").is_ok(),
                        reference(&paths),
                        "{paths:?}"
                    );
                }
            }
        }
        let paths = ["src/dir/a", "src/Dir/b", "src/dir/a/Child.java"];
        let expected = validate_path_collisions(paths, "fixture")
            .unwrap_err()
            .to_string();
        for _ in 0..20 {
            assert_eq!(
                validate_path_collisions(paths, "fixture")
                    .unwrap_err()
                    .to_string(),
                expected
            );
        }
    }

    #[test]
    fn invocation_collision_reuse_is_exact_bounded_and_matches_uncached_checks() {
        let corpus = [
            "src/a.java",
            "SRC/b.java",
            "src/dir/A.java",
            "src/Dir/B.java",
            "src/dir/a.java",
            "src/dir/A",
            "src/dir/A/B.java",
            "src/file",
            "src/file.txt",
            "src/file/Child.java",
            "../bad",
            "src\\bad",
            "src/日本語/A.java",
            "src/ab",
            "src/a",
            "src/bc",
        ];
        let mut checks = PathCollisionChecks::default();
        for first in corpus {
            for second in corpus {
                for third in corpus {
                    let paths = [first, second, third];
                    let expected = validate_path_collisions(paths, "fixture")
                        .map_err(|error| error.to_string());
                    for _ in 0..2 {
                        let actual = validate_path_collisions_reusing(
                            paths.into_iter(),
                            "fixture",
                            Some(&mut checks),
                        )
                        .map_err(|error| error.to_string());
                        assert_eq!(actual, expected, "{paths:?}");
                        assert!(checks.accepted.len() <= 64);
                    }
                }
            }
        }
        assert_eq!(checks.accepted.len(), 64);
        let mut checks = PathCollisionChecks::default();
        assert!(
            validate_path_collisions_reusing(
                ["src/A", "src/A"].into_iter(),
                "input",
                Some(&mut checks),
            )
            .is_ok()
        );
        assert!(
            validate_path_collisions_reusing(
                ["src/A", "src/a"].into_iter(),
                "output",
                Some(&mut checks),
            )
            .unwrap_err()
            .to_string()
            .starts_with("output paths")
        );
        assert_eq!(checks.accepted.len(), 1, "failed checks must not be cached");
    }

    #[test]
    fn unsafe_paths_case_aliases_and_file_directory_collisions_are_rejected() {
        for bad in [
            "../escape.java",
            "C:/outside.java",
            "src\\bad.java",
            "src/CON.java",
            "src/name.",
            ".git/config",
            "run/options.txt",
        ] {
            let mut declared = metadata();
            declared
                .source_rules
                .insert("src/main/java/One.java".to_owned(), vec![variant(bad)]);
            assert!(
                declared.validate(&registry()).is_err(),
                "accepted input {bad}"
            );
        }
        for outputs in [
            ["src/main/java/A.java", "src/main/java/a.java"],
            ["src/main/java/A", "src/main/java/A/B.java"],
            ["src/Main/java/A.java", "src/main/java/B.java"],
        ] {
            let mut declared = metadata();
            for output in outputs {
                declared
                    .source_rules
                    .insert(output.to_owned(), vec![variant("fragments/One.java")]);
            }
            assert!(
                declared.validate(&registry()).is_err(),
                "accepted {outputs:?}"
            );
        }
        let mut declared = metadata();
        declared
            .project_files
            .insert(MANIFEST_FILE.to_owned(), vec![variant("build/input")]);
        assert!(declared.validate(&registry()).is_err());
        validate_input_path("src/main/java/example/run/target/Build.java").unwrap();
        validate_output_path("src/main/java/example/build/run/Target.java").unwrap();
    }

    #[test]
    fn typed_metadata_rejects_environment_fields_duplicates_and_unsupported_schema() {
        let json = facet_json::to_string(&metadata()).unwrap();
        CoreProjectInputs::from_json(&json, &registry()).unwrap();
        for invalid in [
            json.replacen("\"schema_version\":1", "\"schema_version\":2", 1),
            json.replacen("\"schema_version\":1", "\"schema_version\":1,\"schema_version\":1", 1),
            json.replacen("\"source_rules\":{}", "\"source_rules\":{\"src/A.java\":[{\"input\":\"src/A.java\",\"when\":{\"environments\":[\"dev\"]}}]}", 1),
            json.replacen("\"source_rules\":{}", "\"source_rules\":{\"src/A.java\":[],\"src/\\u0041.java\":[]}", 1),
            json.replacen("\"source_rules\":{}", "\"source_rules\":{\"src/A.java\":[{\"input\":\"src/A.java\",\"snapshot\":\"old\"}]}", 1),
        ] {
            assert!(CoreProjectInputs::from_json(&invalid, &registry()).is_err(), "accepted {invalid}");
        }
        assert!(CoreProjectInputs::from_json("not JSON", &registry()).is_err());
    }

    #[test]
    fn build_target_and_context_boolean_boundaries_are_exact_for_all_ten_versions() {
        let declared = metadata();
        for (_, version) in SUPPORTED_TARGETS {
            let selected = select_core_inputs(
                &declared,
                &context(version, false),
                &CoreFileInventory::default(),
            )
            .unwrap();
            assert_eq!(
                selected.build_target.java_major,
                expected_build_target(&selected.target_id).1
            );
        }
        let mut bad = declared.clone();
        bad.targets.get_mut("1.20.1").unwrap().loader = "forge".to_owned();
        assert!(bad.validate(&registry()).is_err());
        bad = declared.clone();
        bad.targets.get_mut("26.1.2").unwrap().java_major = 21;
        assert!(bad.validate(&registry()).is_err());
        let mut wrong = context("1.19.2", false);
        wrong.targets.insert("mc_26_1_2".to_owned(), true);
        assert!(select_core_inputs(&declared, &wrong, &CoreFileInventory::default()).is_err());
    }

    #[test]
    fn collection_rejects_changed_context_missing_wrappers_and_wrong_project_version() {
        let mut fixture = Fixture::new();
        let initial = context("1.19.2", false);
        let inventory = discover_core_source_files(&fixture.core).unwrap();
        let selection = select_core_inputs(&fixture.metadata, &initial, &inventory).unwrap();
        assert!(
            collect_core_artifacts(&fixture.core, &selection, &context("1.19.2", true)).is_err()
        );
        fixture.metadata.project_files.remove("gradlew.bat");
        assert!(fixture.prepare(&initial).is_err());
        fixture.metadata.project_files.insert(
            "gradlew.bat".to_owned(),
            vec![variant("build/common/gradlew.bat")],
        );
        fixture.write(
            "build/common/gradle.properties",
            b"minecraft_version=26.1.2\n",
        );
        assert!(fixture.prepare(&initial).is_err());
        fixture.write(
            "build/common/gradle.properties",
            b"minecraft_version=1.19.2\n",
        );
        fixture.write(
            "build/common/settings.gradle",
            b"rootProject.name = 'wrong-name'\n",
        );
        assert!(fixture.prepare(&initial).is_err());
    }

    #[test]
    fn reads_and_aggregate_byte_budget_are_bounded_without_large_allocations() {
        let fixture = Fixture::new();
        let path = fixture.core.join("build/oversized.bin");
        let file = fs::File::create(&path).unwrap();
        file.set_len(MAX_CORE_FILE_BYTES + 1).unwrap();
        assert!(read_selected_input(&fixture.core, "build/oversized.bin").is_err());
        assert!(add_to_budget(MAX_CORE_PROJECTION_BYTES, 1).is_err());
        assert!(add_to_budget(u64::MAX, 1).is_err());
        assert_eq!(
            add_to_budget(MAX_CORE_PROJECTION_BYTES - 1, 1).unwrap(),
            MAX_CORE_PROJECTION_BYTES
        );
        assert!(
            CoreProjectInputs::from_json(
                &" ".repeat(usize::try_from(MAX_CORE_METADATA_BYTES + 1).unwrap()),
                &registry()
            )
            .is_err()
        );
    }

    #[cfg(unix)]
    #[test]
    fn core_and_selected_inputs_refuse_symlinks() {
        let fixture = Fixture::new();
        let external = fixture._temp.path().join("external.java");
        fs::write(&external, b"class External {}\n").unwrap();
        let local = fixture.core.join("src/main/java/Shared.java");
        fs::remove_file(&local).unwrap();
        symlink(&external, &local).unwrap();
        assert!(discover_core_source_files(&fixture.core).is_err());
        fs::remove_file(&local).unwrap();
        fs::write(local, b"class Shared {}\n").unwrap();
        fs::create_dir_all(fixture.core.join("fragments")).unwrap();
        symlink(&external, fixture.core.join("fragments/External.java")).unwrap();
        assert!(read_selected_input(&fixture.core, "fragments/External.java").is_err());
    }
}
