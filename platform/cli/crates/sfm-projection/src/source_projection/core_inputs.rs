//! Core-owned membership and project-file selection for named projections.
//!
//! Each canonical template owns its output path, inclusion guards and body.
//! The catalog supplies the Minecraft version and enabled features for those guards.

use super::PreparedSource;
use super::checked_path::checked_directory;
use super::checked_path::checked_file;
use super::checked_path::is_reparse;
use super::context::ProjectionContext;
use super::core_file_inventory::CoreFileInventory;
use super::core_file_inventory::evaluate_file_directives;
use super::core_network_layout::NETWORK_REGISTRATION_PATH;
use super::core_network_layout::validate_network_context;
use super::projection_definition::SUPPORTED_TARGETS;
use super::projection_name::ProjectionName;
use super::provenance::sha256;
use super::sfm_projection_feature_registry::SfmProjectionFeatureRegistry;
use super::sync::MANIFEST_FILE;
use super::sync::ProjectedArtifact;
use crate::sfm_template::Bindings;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use rayon::prelude::*;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::io;
use std::io::Read as _;
#[cfg(target_os = "linux")]
use std::os::unix::fs::OpenOptionsExt as _;
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;
use std::str::from_utf8;
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::RwLock;
use walkdir::WalkDir;
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;

pub const CORE_ROOT: &str = "platform/minecraft/core-liquid-template";
/// Every projected file is authored inside the canonical tree.
#[must_use]
pub fn authored_input_path(selector: &str) -> String {
    format!("{CORE_ROOT}/{selector}")
}

///
/// # Errors
/// Rejects paths outside the authored input root.
pub fn authored_input_selector(path: &str) -> Result<&str> {
    let selector = path
        .strip_prefix(CORE_ROOT)
        .and_then(|tail| tail.strip_prefix('/'))
        .ok_or_else(|| eyre::eyre!("path is outside the core template: {path}"))?;
    validate_output_path(selector)?;
    Ok(selector)
}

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
    pub targets: BTreeMap<String, BuildTargetMetadata>,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct BuildTargetMetadata {
    pub java_major: u16,
    pub loader: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SelectedCoreInput {
    pub(super) redirected: bool,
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
    /// Derive the loader and Java version for the targets declared in the catalog.
    /// File selection comes from the project-shaped source tree.
    ///
    /// # Errors
    ///
    /// Rejects an unsupported Minecraft version.
    pub fn for_catalog(catalog: &super::core_catalog::CoreCatalog) -> Result<Self> {
        let targets = catalog
            .catalog
            .0
            .values()
            .map(|entry| {
                let target = entry.target_id()?;
                let (loader, java_major) = expected_build_target(target);
                Ok((
                    target.to_owned(),
                    BuildTargetMetadata {
                        java_major,
                        loader: loader.to_owned(),
                    },
                ))
            })
            .collect::<Result<_>>()?;
        Ok(Self { targets })
    }

    /// Verify the loader and Java version for each supported build target.
    ///
    /// # Errors
    ///
    /// Rejects an empty target set, an unknown target, or incompatible build requirements.
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.targets.is_empty(),
            "catalog declares no build targets"
        );
        for (id, target) in &self.targets {
            ensure!(supported_target(id), "unsupported core build target `{id}`");
            let (loader, java_major) = expected_build_target(id);
            ensure!(
                target.loader == loader && target.java_major == java_major,
                "core target `{id}` requires loader `{loader}` and Java {java_major}"
            );
        }
        Ok(())
    }
}

/// Discover same-path files and read file membership headers once for all contexts.
///
/// # Errors
///
/// Rejects a wrong core layout, reparse/symlink paths, nonregular source entries,
/// nonportable names, case aliases, or file/directory collisions.
#[tracing::instrument(level = "info", skip_all, name = "oracle_discover_inputs")]
pub fn discover_core_source_files(core_root: &Path) -> Result<CoreFileInventory> {
    discover_inputs(core_root, None)
}

pub(super) fn discover_inputs(
    core_root: &Path,
    mut capture: Option<&mut CoreInputSnapshot>,
) -> Result<CoreFileInventory> {
    let root = checked_core_root(core_root)?;
    if let Some(snapshot) = capture.as_deref_mut() {
        snapshot.bind_root(&root)?;
    }
    let mut inventory = CoreFileInventory::default();
    #[cfg(windows)]
    let mut directories = super::core_input_leases::DirectoryLeases::default();
    for entry in WalkDir::new(&root)
        .follow_links(false)
        .sort_by_file_name()
        .min_depth(1)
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
            if let Some(snapshot) = capture.as_deref_mut() {
                let bytes = read_core_file(file, &relative)?;
                inventory
                    .discover_file(relative.clone(), bytes.as_slice())
                    .wrap_err_with(|| format!("cannot inspect project file `{relative}`"))?;
                let file = snapshot.insert(&relative, bytes)?;
                file.header = inventory.file_header(&relative).to_vec();
            } else {
                inventory
                    .discover_file(relative.clone(), file)
                    .wrap_err_with(|| format!("cannot inspect project file `{relative}`"))?;
            }
        }
    }
    validate_path_collisions(inventory.paths.iter().map(String::as_str), "core source")?;
    Ok(inventory)
}

/// Evaluate the file headers in an inventory against a resolved catalog context.
///
/// # Errors
///
/// Rejects invalid contexts, unknown flags, ambiguous redirects and colliding paths.
pub fn select_core_inputs(
    metadata: &CoreProjectInputs,
    context: &ProjectionContext,
    source_inventory: &CoreFileInventory,
) -> Result<CoreSelection> {
    metadata.validate()?;
    metadata.select_from_validated_metadata(context, source_inventory)
}

/// Every selected or omitted path belongs to this validated, borrowed inventory.
pub(super) struct ValidatedCoreInputs<'a> {
    metadata: &'a CoreProjectInputs,
    registry: &'a SfmProjectionFeatureRegistry,
    inventory: &'a CoreFileInventory,
}

impl CoreProjectInputs {
    pub(super) fn validated_selector<'a>(
        &'a self,
        registry: &'a SfmProjectionFeatureRegistry,
        inventory: &'a CoreFileInventory,
    ) -> Result<ValidatedCoreInputs<'a>> {
        self.validate()?;
        validate_inventory_paths(inventory)?;
        Ok(ValidatedCoreInputs {
            metadata: self,
            registry,
            inventory,
        })
    }

    pub(super) fn select_from_validated_metadata(
        &self,
        context: &ProjectionContext,
        source_inventory: &CoreFileInventory,
    ) -> Result<CoreSelection> {
        validate_inventory_paths(source_inventory)?;
        select_validated_core_inputs(self, context, source_inventory)
    }
}

impl ValidatedCoreInputs<'_> {
    pub(super) fn select(&self, context: &ProjectionContext) -> Result<CoreSelection> {
        ensure!(
            context
                .features
                .keys()
                .map(String::as_str)
                .eq(self.registry.names()),
            "validated selector feature registry changed"
        );
        select_validated_core_inputs(self.metadata, context, self.inventory)
    }
}

fn validate_inventory_paths(inventory: &CoreFileInventory) -> Result<()> {
    for path in &inventory.paths {
        validate_output_path(path)?;
    }
    for (destination, owner) in inventory.path_rule_outputs() {
        validate_output_path(destination)?;
        ensure!(
            destination == owner || !inventory.paths.contains(destination),
            "path directive in `{owner}` claims an existing output `{destination}`"
        );
    }
    validate_path_collisions(
        inventory
            .paths
            .iter()
            .map(String::as_str)
            .chain(inventory.path_rule_outputs().map(|(path, _)| path)),
        "core output",
    )
}

fn select_validated_core_inputs(
    metadata: &CoreProjectInputs,
    context: &ProjectionContext,
    source_inventory: &CoreFileInventory,
) -> Result<CoreSelection> {
    let target_id = target_id(context)?;
    let build_target = metadata
        .targets
        .get(target_id)
        .ok_or_else(|| eyre::eyre!("core inputs do not declare build target `{target_id}`"))?;
    validate_target_flags(context, target_id, &build_target.loader)?;
    let mut selected = BTreeMap::new();
    let mut omitted_paths = BTreeSet::new();
    for (destination, _) in source_inventory.path_rule_outputs() {
        omitted_paths.insert(destination.to_owned());
    }
    let bindings = context.bindings()?;
    for output in &source_inventory.paths {
        select_project_file(
            output,
            SelectedCoreInput {
                redirected: false,
                input: output.clone(),
                template: source_inventory.is_template(output),
            },
            source_inventory,
            &bindings,
            &mut selected,
            &mut omitted_paths,
        )?;
    }
    if selected.contains_key(NETWORK_REGISTRATION_PATH) {
        validate_network_context(target_id, context)?;
    }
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

fn select_project_file(
    default_output: &str,
    mut input: SelectedCoreInput,
    inventory: &CoreFileInventory,
    bindings: &Bindings,
    selected: &mut BTreeMap<String, SelectedCoreInput>,
    omitted: &mut BTreeSet<String>,
) -> Result<()> {
    let decision = inventory.file_decision(&input.input, bindings)?;
    let destination = decision.output.unwrap_or(default_output);
    if !decision.included || destination != default_output {
        omitted.insert(default_output.to_owned());
    }
    if decision.included {
        input.redirected = destination != default_output;
        ensure!(
            selected.insert(destination.to_owned(), input).is_none(),
            "core output `{destination}` is selected more than once"
        );
        omitted.remove(destination);
    }
    Ok(())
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
    pub(super) files: BTreeMap<String, SnapshotInput>,
    total_bytes: u64,
    #[cfg(windows)]
    directories: super::core_input_leases::DirectoryLeases,
}

pub(super) struct SnapshotInput {
    pub(super) bytes: Vec<u8>,
    identity: OnceLock<String>,
    prepared: OnceLock<Result<Arc<PreparedSource>, String>>,
    plain_java_output: OnceLock<Option<Vec<u8>>>,
    static_text_output: OnceLock<Option<Vec<u8>>>,
    rendered_variants: RwLock<HashMap<Vec<u8>, Arc<[u8]>>>,
    header: Vec<super::directive_scanner::ProjectFileDirective>,
}

impl SnapshotInput {
    pub(super) fn new(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            identity: OnceLock::new(),
            prepared: OnceLock::new(),
            plain_java_output: OnceLock::new(),
            static_text_output: OnceLock::new(),
            rendered_variants: RwLock::new(HashMap::new()),
            header: Vec::new(),
        }
    }

    pub(super) fn identity(&self) -> &str {
        self.identity.get_or_init(|| sha256(&self.bytes))
    }

    pub(super) fn prepare(&self, source: &str) -> Result<Arc<PreparedSource>> {
        self.prepared
            .get_or_init(|| {
                super::directive_scanner::scan_with_header(source, &self.header)
                    .map(PreparedSource::from_scan)
                    .map(Arc::new)
                    .map_err(|e| format!("{e:#}"))
            })
            .as_ref()
            .map(Arc::clone)
            .map_err(|e| eyre::eyre!("{e}"))
    }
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
            .map(|selected| selected.input.as_str())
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

    fn insert(&mut self, relative: &str, bytes: Vec<u8>) -> Result<&mut SnapshotInput> {
        self.total_bytes = add_to_budget(self.total_bytes, bytes.len() as u64)?;
        Ok(self
            .files
            .entry(relative.to_owned())
            .or_insert_with(|| SnapshotInput::new(bytes)))
    }

    pub(super) fn read(&mut self, root: &Path, relative: &str) -> Result<Vec<u8>> {
        Ok(self.load_file(root, relative)?.bytes.clone())
    }

    #[cfg(test)]
    pub(super) fn read_with_identity(
        &mut self,
        root: &Path,
        relative: &str,
    ) -> Result<(&[u8], &str)> {
        let file = self.load_file(root, relative)?;
        Ok((&file.bytes, file.identity()))
    }

    fn load_file(&mut self, root: &Path, relative: &str) -> Result<&SnapshotInput> {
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
        Ok(input)
    }
}

#[cfg(test)]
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
    snapshot: Option<&mut CoreInputSnapshot>,
) -> Result<BTreeMap<String, ProjectedArtifact>> {
    validate_collection_selection(selection, context)?;
    if let Some(snapshot) = snapshot {
        snapshot.preload(core_root, selection)?;
        return collect_core_artifacts_from_files(selection, context, &snapshot.files);
    }
    let bindings = context.bindings()?;
    let context_identity = sha256(facet_json::to_string(context)?.as_bytes());
    let root = checked_core_root(core_root)?;
    let mut artifacts = BTreeMap::new();
    let mut total_bytes = 0;
    for (output, selected) in &selection.inputs {
        validate_output_path(output)?;
        validate_output_path(&selected.input)?;
        let bytes = {
            #[cfg(feature = "tracy")]
            let _span = tracing::info_span!("oracle_acquire_core_input").entered();
            read_selected_input(&root, &selected.input)?
        };
        total_bytes = add_to_budget(total_bytes, bytes.len() as u64)?;
        let artifact = render_core_input_with(
            output,
            selected,
            bytes,
            context,
            &bindings,
            &context_identity,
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

/// Render from the exact bytes and parsed templates retained by this invocation.
pub(super) fn collect_core_artifacts_from_files(
    selection: &CoreSelection,
    context: &ProjectionContext,
    files: &BTreeMap<String, SnapshotInput>,
) -> Result<BTreeMap<String, ProjectedArtifact>> {
    let bindings = context.bindings()?;
    let context_identity = sha256(facet_json::to_string(context)?.as_bytes());
    let mut artifacts = BTreeMap::new();
    let mut total = 0;
    for (output, selected) in &selection.inputs {
        let file = files
            .get(&selected.input)
            .ok_or_else(|| eyre::eyre!("missing captured input {}", selected.input))?;
        total = add_to_budget(total, file.bytes.len() as u64)?;
        let artifact = render_core_input_from_snapshot(
            output,
            selected,
            file,
            context,
            &bindings,
            &context_identity,
            (is_java(output) || selected.template).then(|| file.identity()),
        )
        .wrap_err_with(|| format!("rendering {output}"))?;
        total = add_to_budget(total, artifact.output_bytes.len() as u64)?;
        artifacts.insert(output.clone(), artifact);
    }
    validate_collected_project(&artifacts, selection, context)?;
    Ok(artifacts)
}

#[cfg_attr(
    feature = "tracy",
    tracing::instrument(level = "info", skip_all, name = "oracle_validate_selection")
)]
///
/// # Errors
/// Fails when the selection disagrees with the source inventory or context.
pub fn validate_collection_selection(
    selection: &CoreSelection,
    context: &ProjectionContext,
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
    validate_path_collisions(
        selection.inputs.keys().map(String::as_str),
        "selected core output",
    )?;
    validate_path_collisions(
        selection.inputs.values().map(|input| input.input.as_str()),
        "selected core input",
    )?;
    Ok(())
}

pub(super) fn validate_collected_project(
    artifacts: &BTreeMap<String, impl AsRef<[u8]>>,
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

fn validate_target_project(
    artifacts: &BTreeMap<String, impl AsRef<[u8]>>,
    target_id: &str,
    minecraft_version: &str,
) -> Result<()> {
    let properties = artifact_text(artifacts, "gradle.properties")?;
    let versions: Vec<_> = properties
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.starts_with('#') || line.starts_with('!') {
                return None;
            }
            let (key, value) = line.split_once('=')?;
            (key.trim() == "minecraft_version").then(|| value.trim())
        })
        .collect();
    ensure!(
        versions.len() == 1 && versions[0] == minecraft_version,
        "target '{target_id}' needs exactly one minecraft_version={minecraft_version} in gradle.properties"
    );

    let settings = artifact_text(artifacts, "settings.gradle")?;
    let actual_name = settings.lines().rev().find_map(|line| {
        let (key, value) = line.trim().split_once('=')?;
        (key.trim() == "rootProject.name").then(|| value.trim())
    });
    let expected_name = format!("sfm-{target_id}");
    let expected_double = format!("\"{expected_name}\"");
    let expected_single = format!("'{expected_name}'");
    ensure!(
        actual_name == Some(expected_double.as_str())
            || actual_name == Some(expected_single.as_str()),
        "target '{target_id}' needs a final literal rootProject.name = \"{expected_name}\" in its settings.gradle overlay"
    );

    let wrapper = artifact_text(artifacts, "gradle/wrapper/gradle-wrapper.properties")?;
    let distribution = wrapper.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "distributionUrl").then(|| value.trim())
    });
    ensure!(
        distribution.is_some_and(|value| {
            value.contains("gradle-")
                && value
                    .rsplit_once('.')
                    .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("zip"))
        }),
        "target '{target_id}' needs a Gradle wrapper distributionUrl ending in .zip"
    );
    Ok(())
}

fn artifact_text<'a>(
    artifacts: &'a BTreeMap<String, impl AsRef<[u8]>>,
    path: &str,
) -> Result<&'a str> {
    let artifact = artifacts
        .get(path)
        .ok_or_else(|| eyre::eyre!("missing Gradle input '{path}'"))?;
    from_utf8(artifact.as_ref()).wrap_err_with(|| format!("Gradle input '{path}' is not UTF-8"))
}

/// The shared single-input renderer. Incremental comparisons must use this
/// implementation rather than a second rendering pipeline.
/// Callers still own complete selection, project and aggregate-budget checks.
///
/// # Errors
/// Fails when the input cannot be rendered for the supplied context.
pub fn render_core_input(
    output: &str,
    selected: &SelectedCoreInput,
    bytes: Vec<u8>,
    context: &ProjectionContext,
) -> Result<ProjectedArtifact> {
    render_core_input_with(
        output,
        selected,
        bytes,
        context,
        &context.bindings()?,
        &sha256(facet_json::to_string(context)?.as_bytes()),
    )
}

fn render_core_input_with(
    output: &str,
    selected: &SelectedCoreInput,
    bytes: Vec<u8>,
    context: &ProjectionContext,
    bindings: &Bindings,
    context_identity: &str,
) -> Result<ProjectedArtifact> {
    validate_output_path(output)?;
    validate_output_path(&selected.input)?;
    ensure!(
        bytes.len() as u64 <= MAX_CORE_FILE_BYTES,
        "core input exceeds byte limit"
    );
    if !is_java(output)
        && !selected.template
        && let Ok(text) = from_utf8(&bytes)
        && !text.contains('\0')
    {
        ensure!(
            !super::directive_scanner::contains_directive(text),
            "template directives appeared after file selection: {}",
            selected.input
        );
    }
    let prepared = prepare_core_template(output, selected, &bytes, |source| {
        PreparedSource::parse(source).map(Arc::new)
    })?;
    let output_bytes = render_output_bytes(
        output,
        selected,
        &bytes,
        prepared.as_deref(),
        bindings,
        None,
    )?
    .into_owned();
    let source_path = authored_input_path(&selected.input);
    let related_references = if let Some(prepared) = prepared {
        let source_identity = sha256(&bytes);
        Some(super::reference_annotations::from_prepared(
            &prepared,
            &source_path,
            &source_identity,
            context,
            bindings,
            context_identity,
        )?)
    } else {
        None
    };
    Ok(ProjectedArtifact {
        related_references,
        source_path,
        source_bytes: bytes,
        output_bytes,
        overlay: None,
    })
}

fn render_core_input_from_snapshot(
    output: &str,
    selected: &SelectedCoreInput,
    file: &SnapshotInput,
    context: &ProjectionContext,
    bindings: &Bindings,
    context_identity: &str,
    source_identity: Option<&str>,
) -> Result<ProjectedArtifact> {
    validate_output_path(output)?;
    validate_output_path(&selected.input)?;
    ensure!(
        file.bytes.len() as u64 <= MAX_CORE_FILE_BYTES,
        "core input exceeds byte limit"
    );
    if !is_java(output)
        && !selected.template
        && let Ok(text) = from_utf8(&file.bytes)
        && !text.contains('\0')
    {
        ensure!(
            !super::directive_scanner::contains_directive(text),
            "template directives appeared after file selection: {}",
            selected.input
        );
    }
    let prepared = prepare_core_template(output, selected, &file.bytes, |s| file.prepare(s))?;
    let output_bytes = render_output_bytes(
        output,
        selected,
        &file.bytes,
        prepared.as_deref(),
        bindings,
        Some(file),
    )?
    .into_owned();
    let source_path = authored_input_path(&selected.input);
    let related_references = if let Some(prepared) = prepared {
        let source_identity = match source_identity {
            Some(identity) => Cow::Borrowed(identity),
            None => Cow::Owned(sha256(&file.bytes)),
        };
        Some(super::reference_annotations::from_prepared(
            &prepared,
            &source_path,
            &source_identity,
            context,
            bindings,
            context_identity,
        )?)
    } else {
        None
    };
    Ok(ProjectedArtifact {
        related_references,
        source_path,
        source_bytes: file.bytes.clone(),
        output_bytes,
        overlay: None,
    })
}

pub(super) fn render_snapshot_output_bytes<'a>(
    output: &str,
    selected: &SelectedCoreInput,
    file: &'a SnapshotInput,
    bindings: &Bindings,
) -> Result<Cow<'a, [u8]>> {
    validate_output_path(output)?;
    validate_output_path(&selected.input)?;
    ensure!(
        file.bytes.len() as u64 <= MAX_CORE_FILE_BYTES,
        "core input exceeds byte limit"
    );
    if !is_java(output)
        && !selected.template
        && let Ok(text) = from_utf8(&file.bytes)
        && !text.contains('\0')
    {
        ensure!(
            !super::directive_scanner::contains_directive(text),
            "template directives appeared after file selection: {}",
            selected.input
        );
    }
    let prepared = prepare_core_template(output, selected, &file.bytes, |s| file.prepare(s))?;
    render_output_bytes(
        output,
        selected,
        &file.bytes,
        prepared.as_deref(),
        bindings,
        Some(file),
    )
}

fn prepare_core_template(
    output: &str,
    selected: &SelectedCoreInput,
    bytes: &[u8],
    prepare: impl FnOnce(&str) -> Result<Arc<PreparedSource>>,
) -> Result<Option<Arc<PreparedSource>>> {
    if !is_java(output) && !selected.template {
        return Ok(None);
    }
    let source = from_utf8(bytes)
        .wrap_err_with(|| format!("core template `{}` is not UTF-8", selected.input))?;
    prepare(source.strip_prefix('\u{feff}').unwrap_or(source)).map(Some)
}

fn render_output_bytes<'a>(
    output: &str,
    selected: &SelectedCoreInput,
    bytes: &'a [u8],
    prepared: Option<&PreparedSource>,
    bindings: &Bindings,
    snapshot_cache: Option<&'a SnapshotInput>,
) -> Result<Cow<'a, [u8]>> {
    let Some(prepared) = prepared else {
        return Ok(Cow::Borrowed(bytes));
    };
    let base64_output = validate_core_file_directives(prepared, selected, output, bindings)?;
    let bom = if bytes.starts_with(b"\xef\xbb\xbf") {
        &bytes[..3]
    } else {
        &bytes[..0]
    };
    let java = is_java(output);
    if let Some(cache) = snapshot_cache {
        if java {
            if let Some(cached) = cache.plain_java_output.get_or_init(|| {
                prepared
                    .static_body()
                    .map(|body| super::inputs::java_with_banner(bom, &body))
            }) {
                return Ok(Cow::Borrowed(cached));
            }
        } else if !base64_output
            && let Some(cached) = cache.static_text_output.get_or_init(|| {
                prepared.static_body().map(|body| {
                    if bom.is_empty() {
                        body.into_owned().into_bytes()
                    } else {
                        [bom, body.as_bytes()].concat()
                    }
                })
            })
        {
            return Ok(Cow::Borrowed(cached));
        }

        if !base64_output && let Some(mut memo_key) = prepared.body_memoization_key(bindings) {
            memo_key.push(u8::from(java));
            if let Ok(variants) = cache.rendered_variants.read()
                && let Some(cached) = variants.get(&memo_key)
            {
                return Ok(Cow::Owned(cached.to_vec()));
            }
            let rendered = prepared
                .render(bindings)
                .wrap_err_with(|| format!("cannot render core text `{}`", selected.input))?;
            let rendered_bytes = if java {
                super::inputs::java_with_banner(bom, &rendered)
            } else if bom.is_empty() {
                rendered.into_bytes()
            } else {
                [bom, rendered.as_bytes()].concat()
            };
            if let Ok(mut variants) = cache.rendered_variants.write() {
                variants
                    .entry(memo_key)
                    .or_insert_with(|| Arc::from(rendered_bytes.as_slice()));
            }
            return Ok(Cow::Owned(rendered_bytes));
        }
    }
    let rendered = prepared
        .render(bindings)
        .wrap_err_with(|| format!("cannot render core text `{}`", selected.input))?;
    let rendered = if java {
        super::inputs::java_with_banner(bom, &rendered)
    } else if base64_output {
        let encoded = rendered
            .bytes()
            .filter(|b| !b.is_ascii_whitespace())
            .collect::<Vec<_>>();
        BASE64
            .decode(encoded)
            .wrap_err_with(|| format!("invalid base64 output in {}", selected.input))?
    } else if bom.is_empty() {
        rendered.into_bytes()
    } else {
        [bom, rendered.as_bytes()].concat()
    };
    Ok(Cow::Owned(rendered))
}

/// Compare validated selections against their original snapshot without building provenance.
pub(super) fn collect_core_output_bytes<'a>(
    selection: &CoreSelection,
    context: &ProjectionContext,
    files: &'a BTreeMap<String, SnapshotInput>,
) -> Result<BTreeMap<String, Cow<'a, [u8]>>> {
    let bindings = context.bindings()?;
    let mut outputs = BTreeMap::new();
    let mut total = 0;
    for (output, selected) in &selection.inputs {
        let file = files
            .get(&selected.input)
            .ok_or_else(|| eyre::eyre!("missing captured input {}", selected.input))?;
        total = add_to_budget(total, file.bytes.len() as u64)?;
        let prepared = prepare_core_template(output, selected, &file.bytes, |s| file.prepare(s))?;
        let bytes = render_output_bytes(
            output,
            selected,
            &file.bytes,
            prepared.as_deref(),
            &bindings,
            Some(file),
        )
        .wrap_err_with(|| format!("rendering {output}"))?;
        total = add_to_budget(total, bytes.len() as u64)?;
        outputs.insert(output.clone(), bytes);
    }
    validate_collected_project(&outputs, selection, context)?;
    Ok(outputs)
}

/// Resolve and render a complete standalone project from a checked core tree.
/// The caller supplies a validated feature registry.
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
    metadata.validate()?;
    ensure!(
        context
            .features
            .keys()
            .map(String::as_str)
            .eq(registry.names()),
        "core context must explicitly resolve every registered feature and no unknown feature"
    );
    let inventory = discover_core_source_files(core_root)?;
    let selected = metadata.select_from_validated_metadata(context, &inventory)?;
    collect_core_artifacts(core_root, &selected, context)
}

fn supported_target(target: &str) -> bool {
    SUPPORTED_TARGETS.iter().any(|(id, _)| *id == target)
}

#[must_use]
pub fn expected_build_target(target: &str) -> (&'static str, u16) {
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

///
/// # Errors
/// Rejects invalid paths or paths outside the allowed output surface.
pub fn validate_output_path(path: &str) -> Result<()> {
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

pub(super) fn open_nofollow(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "linux")]
    options.custom_flags(0o400_000); // O_NOFOLLOW, as for held directory reads.
    #[cfg(windows)]
    let () = {
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0);
    };
    options.open(path)
}

pub(super) fn open_core_file(path: &Path, relative: &str) -> Result<fs::File> {
    #[cfg(feature = "tracy")]
    let _span = tracing::info_span!("oracle_open_selected_file").entered();
    let file = open_nofollow(path)
        .wrap_err_with(|| format!("cannot open selected core input `{relative}`"))?;
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file() && !is_reparse(&metadata),
        "selected core input is a reparse point or non-file at `{relative}`"
    );
    Ok(file)
}

fn read_open_core_input(path: &Path, relative: &str) -> Result<Vec<u8>> {
    read_core_file(open_core_file(path, relative)?, relative)
}

fn read_core_file(file: fs::File, relative: &str) -> Result<Vec<u8>> {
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

fn validate_core_file_directives(
    prepared: &PreparedSource,
    selected: &SelectedCoreInput,
    path: &str,
    bindings: &Bindings,
) -> Result<bool> {
    let directives = match prepared {
        PreparedSource::Identity(_) => &[][..],
        PreparedSource::Template(template) => template.file_directives.as_slice(),
    };
    if selected.redirected
        || directives
            .iter()
            .any(|directive| directive.output.is_some())
    {
        let input = &selected.input;
        let decision = evaluate_file_directives(directives, bindings)?;
        ensure!(
            decision.output.unwrap_or(input) == path,
            "file path directives in `{input}` disagree with the selected output `{path}`"
        );
    }
    if let PreparedSource::Template(template) = prepared {
        ensure!(
            !template.base64_output || !is_java(path),
            "Java sources cannot use binary output encoding"
        );
        return Ok(template.base64_output);
    }
    Ok(false)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::iter;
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
            mod_version: Some("4.34.0".to_owned()),
            minecraft_version: version.to_owned(),
            preset: "arbitrary/nested/key".to_owned(),
            environment: "dev".to_owned(),
            projection_key: "arbitrary/nested/key".to_owned(),
            features: BTreeMap::from([("alpha".to_owned(), alpha), ("beta".to_owned(), false)]),
            targets,
        }
    }

    fn metadata() -> CoreProjectInputs {
        CoreProjectInputs {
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
            let fixture = Self {
                _temp: temp,
                core,
                metadata: metadata(),
            };
            for output in REQUIRED_PROJECT_FILES {
                let bytes: &[u8] = match *output {
                    "gradle.properties" => b"minecraft_version=1.19.2\nmod_version=4.34.0\n",
                    "settings.gradle" => b"rootProject.name = 'sfm-1.19.2'\n",
                    "gradle/wrapper/gradle-wrapper.properties" => {
                        b"distributionUrl=https\\://example.invalid/gradle-7.5-bin.zip\n"
                    }
                    "gradle/wrapper/gradle-wrapper.jar" => b"\0\xff\x01wrapper",
                    _ => b"fixture\n",
                };
                fixture.write(output, bytes);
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
    fn selection_rejects_unreviewed_network_layout_before_source_io() {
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
        let inventory = CoreFileInventory::from_paths([NETWORK_REGISTRATION_PATH.to_owned()]);
        let error = select_core_inputs(&metadata(), &resolved, &inventory).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("unreviewed partial network layout")
        );

        resolved.features.remove("client_program_signing");
        let error = select_core_inputs(&metadata(), &resolved, &inventory).unwrap_err();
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
        let fixture = Fixture::new();
        fixture.write("gradle.properties", b"{% case minecraft_version %}\n{% when \"1.19.2\" %}\nminecraft_version=1.19.2\n{% else %}\nminecraft_version=1.19.4\n{% endcase %}\nmod_version=4.34.0\n");
        fixture.write("settings.gradle", b"{% case minecraft_version %}\n{% when \"1.19.2\" %}\nrootProject.name = 'sfm-1.19.2'\n{% else %}\nrootProject.name = 'sfm-1.19.4'\n{% endcase %}\n");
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
        drop(snapshot.read(&other.core, path).unwrap_err());
        drop(
            CoreInputSnapshot::default()
                .read(&fixture.core, "../escape")
                .unwrap_err(),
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
                    redirected: false,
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
                    redirected: false,
                    input: "fragments/z-first-missing.java".into(),
                    template: true,
                },
            ),
            (
                "src/02Missing.java".into(),
                SelectedCoreInput {
                    redirected: false,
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
        let inventory = discover_core_source_files(&fixture.core).unwrap();
        let selector = fixture
            .metadata
            .validated_selector(&registered, &inventory)
            .unwrap();
        for target in ["1.19.2", "1.19.4"] {
            for enabled in [false, true] {
                let context = context(target, enabled);
                assert_eq!(
                    selector.select(&context).unwrap(),
                    select_core_inputs(&fixture.metadata, &context, &inventory).unwrap()
                );
            }
        }
        for bad in [
            "src/.git/config",
            "target/temporary.txt",
            "src/CON.java",
            "src\\bad.java",
        ] {
            let mut changed = inventory.clone();
            changed.paths.insert(bad.to_owned());
            assert!(
                fixture
                    .metadata
                    .validated_selector(&registered, &changed)
                    .is_err()
            );
        }
        let mut changed = context("1.19.2", false);
        changed
            .features
            .insert("unexpected_registry_change".into(), true);
        drop(selector.select(&changed).unwrap_err());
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
        assert!(files.values().all(
            |file| authored_input_selector(&file.source_path).is_ok() && file.overlay.is_none()
        ));
        assert_eq!(
            fs::read(fixture.core.join("src/main/java/Shared.java")).unwrap(),
            before
        );
        assert!(!fixture.core.parent().unwrap().join("projections").exists());
    }

    #[test]
    fn disabled_sources_skip_the_body_but_validate_membership() {
        let fixture = Fixture::new();
        let path = "src/main/java/Disabled.java";
        fixture.write(
            path,
            b"{% project_file_if features.alpha %}\n{% malformed forever %}\n",
        );
        assert!(
            !fixture
                .prepare(&context("1.19.2", false))
                .unwrap()
                .contains_key(path)
        );
        drop(fixture.prepare(&context("1.19.2", true)).unwrap_err());
    }

    #[test]
    fn byte_check_matches_manifestation_without_requesting_provenance() {
        let fixture = Fixture::new();
        fixture.write(
            "src/main/java/Shared.java",
            b"\xef\xbb\xbfclass Shared {}\r\n",
        );
        fixture.write(
            "src/main/java/Version.java",
            b"// @@sfm.projection.mod_version@@\n",
        );
        fixture.write("bin/payload.bin", b"{% project_file_encoding base64 %}\n{% if features.alpha %}\nAP9B\n{% else %}\nQUJD\n{% endif %}\n");
        let mut snapshot = CoreInputSnapshot::default();
        let inventory = discover_inputs(&fixture.core, Some(&mut snapshot)).unwrap();
        for (on, version) in [(true, "4.34.0"), (false, "4.35.0")] {
            let mut context = context("1.19.2", on);
            context.mod_version = Some(version.to_owned());
            let selection = select_core_inputs(&fixture.metadata, &context, &inventory).unwrap();
            let bytes = collect_core_output_bytes(&selection, &context, &snapshot.files).unwrap();
            let artifacts = fixture.prepare(&context).unwrap();
            assert_eq!(bytes.len(), artifacts.len());
            for (path, artifact) in artifacts {
                assert_eq!(bytes[&path].as_ref(), artifact.output_bytes, "{path}");
            }
            assert!(matches!(
                bytes["src/main/java/Shared.java"],
                Cow::Borrowed(_)
            ));
            assert!(matches!(
                bytes["gradle/wrapper/gradle-wrapper.jar"],
                Cow::Borrowed(_)
            ));
            assert!(
                from_utf8(&bytes["src/main/java/Version.java"])
                    .unwrap()
                    .contains(version)
            );
            assert!(
                snapshot
                    .files
                    .values()
                    .all(|input| input.identity.get().is_none())
            );
        }
    }

    #[test]
    fn binary_encoding_and_line_endings_follow_the_selected_branch() {
        let fixture = Fixture::new();
        fixture.write("bin/payload.bin", b"{% project_file_encoding base64 %}\n{% project_file_unless !targets.mc_1_19_2 %}\n{% if features.alpha %}\nAP9B\n{% else %}\nQUJD\n{% endif %}\n");
        fixture.write(
            "format.txt",
            b"{% if features.alpha %}\n{% no_final_newline %}\n{% line_endings crlf %}\n{% endif %}\nfirst\nsecond\r\nend\r\n",
        );
        for (on, binary, text) in [
            (
                true,
                b"\0\xffA".as_slice(),
                b"first\r\nsecond\r\nend".as_slice(),
            ),
            (
                false,
                b"ABC".as_slice(),
                b"first\nsecond\r\nend\r\n".as_slice(),
            ),
        ] {
            let files = fixture.prepare(&context("1.19.2", on)).unwrap();
            assert_eq!(files["bin/payload.bin"].output_bytes, binary);
            assert_eq!(files["format.txt"].output_bytes, text);
        }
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
            assert_eq!(artifacts["gradle/empty.gradle"].output_bytes.len(), 0);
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
    fn conditional_file_paths_keep_provenance_and_omit_unused_destinations() {
        let fixture = Fixture::new();
        let author = "resources/recipe/reset.json";
        let old = "resources/old recipes/reset.json";
        let custom = "resources/custom/reset.json";
        let source = b"\xef\xbb\xbf{% project_file_path_if features.alpha 'resources/custom/reset.json' %}\r\n{% project_file_if targets.mc_1_19_2 or targets.mc_1_20_1 %}\r\n{% project_file_path_unless features.alpha or targets.mc_1_19_2 \"resources/old recipes/reset.json\" %}\r\n{\r\n}";
        fixture.write(author, source);
        let inventory = discover_core_source_files(&fixture.core).unwrap();
        assert_eq!(inventory.path_rule_owner(old), Some(author));
        for (version, alpha, output) in [
            ("1.19.2", true, Some(custom)),
            ("1.19.2", false, Some(author)),
            ("1.20.1", false, Some(old)),
            ("1.19.4", true, None),
        ] {
            let context = context(version, alpha);
            let selection = select_core_inputs(&fixture.metadata, &context, &inventory).unwrap();
            for path in [author, old, custom] {
                assert_eq!(selection.inputs.contains_key(path), output == Some(path));
                assert_eq!(selection.omitted_paths.contains(path), output != Some(path));
            }
            if let Some(output) = output {
                let selected = &selection.inputs[output];
                assert_eq!(selected.input, author);
                let artifact =
                    render_core_input(output, selected, source.to_vec(), &context).unwrap();
                assert_eq!(artifact.source_path, authored_input_path(author));
                assert_eq!(artifact.source_bytes, source);
                assert_eq!(artifact.output_bytes, b"\xef\xbb\xbf{\r\n}");
            }
        }
    }

    #[test]
    fn conditional_file_paths_refuse_ambiguous_or_unsafe_destinations() {
        let fixture = Fixture::new();
        let author = "relocatable.txt";
        let context = context("1.19.2", true);
        fixture.write(author, b"{% project_file_path_if features.alpha 'two.txt' %}\n{% project_file_path_if targets.mc_1_19_2 'three.txt' %}\n");
        let inventory = discover_core_source_files(&fixture.core).unwrap();
        let error = select_core_inputs(&fixture.metadata, &context, &inventory).unwrap_err();
        assert!(format!("{error:#}").contains("more than one project file path"));
        for output in ["../escape", "build/unsafe.txt", "aux/file"] {
            fixture.write(
                author,
                format!("{{% project_file_path_if features.beta '{output}' %}}").as_bytes(),
            );
            assert!(
                discover_core_source_files(&fixture.core).is_err(),
                "{output}"
            );
        }
        fixture.write(
            author,
            b"{% project_file_path_if features.beta 'settings.gradle' %}",
        );
        let inventory = discover_core_source_files(&fixture.core).unwrap();
        let error = select_core_inputs(&fixture.metadata, &context, &inventory).unwrap_err();
        assert!(format!("{error:#}").contains("claims an existing output"));
        for (other, expected) in [
            ("EXISTING/file", "collide by case"),
            ("existing", "conflicts with an ancestor file"),
            ("existing/file", "claims an existing output"),
        ] {
            fixture.write(
                author,
                format!("{{% project_file_path_if features.beta '{other}' %}}").as_bytes(),
            );
            fixture.write("existing/file", b"unrelated");
            let inventory = discover_core_source_files(&fixture.core).unwrap();
            let error = select_core_inputs(&fixture.metadata, &context, &inventory).unwrap_err();
            assert!(format!("{error:#}").contains(expected), "{error:#}");
        }
        fixture.write(
            author,
            b"{% project_file_path_if features.alpha 'shared.txt' %}",
        );
        fixture.write(
            "second.txt",
            b"{% project_file_path_unless features.alpha 'shared.txt' %}",
        );
        let error = discover_core_source_files(&fixture.core).unwrap_err();
        assert!(format!("{error:#}").contains("both claim output"));
    }

    #[test]
    fn conditional_file_paths_recheck_source_at_render_and_refuse_private_variants() {
        let fixture = Fixture::new();
        let context = context("1.19.2", true);
        let author = "canonical.txt";
        let target = "alternate.txt";
        let original = b"{% project_file_path_if features.alpha 'alternate.txt' %}\noriginal";
        fixture.write(author, original);
        let inventory = discover_core_source_files(&fixture.core).unwrap();
        let selection = select_core_inputs(&fixture.metadata, &context, &inventory).unwrap();
        for changed in [
            b"ordinary".as_slice(),
            b"{% if features.alpha %}\nordinary\n{% endif %}",
            b"{% project_file_path_if features.beta 'alternate.txt' %}\ndifferent",
            b"{% project_file_path_if features.alpha 'elsewhere.txt' %}\ndifferent",
        ] {
            drop(
                render_core_input(
                    target,
                    &selection.inputs[target],
                    changed.to_vec(),
                    &context,
                )
                .unwrap_err(),
            );
        }
        for template in [true, false] {
            let private = SelectedCoreInput {
                redirected: false,
                input: "build/one.txt".into(),
                template,
            };
            drop(render_core_input(target, &private, original.to_vec(), &context).unwrap_err());
        }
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
    fn java_and_opted_in_text_preserve_bom_without_hiding_initial_directives() {
        let fixture = Fixture::new();
        let source = "\u{feff}{% if features.alpha %}\nclass Enabled {}\n{% else %}\nclass Disabled {}\n{% endif %}\n";
        fixture.write("src/main/java/Shared.java", source.as_bytes());
        fixture.write("bom.txt", source.as_bytes());
        let files = fixture.prepare(&context("1.19.2", true)).unwrap();
        let java = from_utf8(&files["src/main/java/Shared.java"].output_bytes).unwrap();
        assert!(java.starts_with("\u{feff}// GENERATED"));
        assert!(java.contains("class Enabled {}") && !java.contains("class Disabled {}"));
        assert_eq!(
            files["bom.txt"].output_bytes,
            "\u{feff}class Enabled {}\n".as_bytes()
        );
    }

    #[test]
    fn projection_metadata_only_changes_files_that_select_it() {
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
        for (selector, value) in [
            ("environment", dev.environment.as_str()),
            ("preset", dev.preset.as_str()),
            ("projection_key", dev.projection_key.as_str()),
            ("projection.mod_version", "4.34.0"),
            ("registry.label_gun.registry_id", "labelgun"),
        ] {
            let source = format!(
                "{{% case {selector} %}}\n{{% when '{value}' %}}\nclass Selected {{}}\n{{% else %}}\nclass Other {{}}\n{{% endcase %}}\n"
            );
            fixture.write("src/main/java/Shared.java", source.as_bytes());
            let files = fixture.prepare(&dev).unwrap();
            let actual = from_utf8(&files["src/main/java/Shared.java"].output_bytes).unwrap();
            assert!(actual.contains("class Selected {}"), "{selector}: {actual}");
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
                    .chain(iter::once(path.len()))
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
            assert!(validate_output_path(bad).is_err(), "accepted {bad}");
        }
        for outputs in [
            ["src/main/java/A.java", "src/main/java/a.java"],
            ["src/main/java/A", "src/main/java/A/B.java"],
            ["src/Main/java/A.java", "src/main/java/B.java"],
        ] {
            assert!(
                validate_path_collisions(outputs.into_iter(), "output").is_err(),
                "accepted {outputs:?}"
            );
        }
        assert!(validate_output_path(MANIFEST_FILE).is_err());
        validate_output_path("src/main/java/example/run/target/Build.java").unwrap();
        validate_output_path("src/main/java/example/build/run/Target.java").unwrap();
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
        assert!(bad.validate().is_err());
        bad = declared.clone();
        bad.targets.get_mut("26.1.2").unwrap().java_major = 21;
        assert!(bad.validate().is_err());
        let mut wrong = context("1.19.2", false);
        wrong.targets.insert("mc_26_1_2".to_owned(), true);
        drop(select_core_inputs(&declared, &wrong, &CoreFileInventory::default()).unwrap_err());
    }

    #[test]
    fn collection_rejects_changed_context_missing_wrappers_and_wrong_project_version() {
        let fixture = Fixture::new();
        let initial = context("1.19.2", false);
        let inventory = discover_core_source_files(&fixture.core).unwrap();
        let selection = select_core_inputs(&fixture.metadata, &initial, &inventory).unwrap();
        drop(
            collect_core_artifacts(&fixture.core, &selection, &context("1.19.2", true))
                .unwrap_err(),
        );
        fs::remove_file(fixture.core.join("gradlew.bat")).unwrap();
        drop(fixture.prepare(&initial).unwrap_err());
        fixture.write("gradlew.bat", b"fixture\n");
        fixture.write("gradle.properties", b"minecraft_version=26.1.2\n");
        drop(fixture.prepare(&initial).unwrap_err());
        fixture.write("gradle.properties", b"minecraft_version=1.19.2\n");
        fixture.write("settings.gradle", b"rootProject.name = 'wrong-name'\n");
        drop(fixture.prepare(&initial).unwrap_err());
    }

    #[test]
    fn reads_and_aggregate_byte_budget_are_bounded_without_large_allocations() {
        let fixture = Fixture::new();
        let path = fixture.core.join("oversized.bin");
        let file = fs::File::create(&path).unwrap();
        file.set_len(MAX_CORE_FILE_BYTES + 1).unwrap();
        drop(read_selected_input(&fixture.core, "oversized.bin").unwrap_err());
        drop(add_to_budget(MAX_CORE_PROJECTION_BYTES, 1).unwrap_err());
        drop(add_to_budget(u64::MAX, 1).unwrap_err());
        assert_eq!(
            add_to_budget(MAX_CORE_PROJECTION_BYTES - 1, 1).unwrap(),
            MAX_CORE_PROJECTION_BYTES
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
