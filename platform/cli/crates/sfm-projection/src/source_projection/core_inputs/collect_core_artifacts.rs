use super::core_input_budget::add_to_budget;
use super::core_input_snapshot::CoreInputSnapshot;
use super::core_project_inputs::CoreProjectInputs;
use super::core_selection::CoreSelection;
use super::core_source_root::checked_core_root;
use super::discover_core_source_files::discover_core_source_files;
use super::open_core_file::read_selected_input;
use super::render_core_input::is_java;
use super::render_core_input::prepare_core_template;
use super::render_core_input::render_core_input_from_snapshot;
use super::render_core_input::render_core_input_with;
use super::render_core_input::render_output_bytes;
use super::snapshot_input::SnapshotInput;
use super::validate_collected_project::validate_collected_project;
use super::validate_collected_project::validate_collection_selection;
use super::validate_output_path::validate_output_path;
use crate::source_projection::context::ProjectionContext;
use crate::source_projection::provenance::sha256;
use crate::source_projection::sfm_projection_feature_registry::SfmProjectionFeatureRegistry;
use crate::source_projection::sync::ProjectedArtifact;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::Path;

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

#[cfg(test)]
pub(in crate::source_projection) fn collect_core_artifacts_with_snapshot(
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
            let _span = tracing::info_span!(target: "sfm_projection::source_projection::core_inputs", "oracle_acquire_core_input").entered();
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
pub(in crate::source_projection) fn collect_core_artifacts_from_files(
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

/// Compare validated selections against their original snapshot without building provenance.
pub(in crate::source_projection) fn collect_core_output_bytes<'a>(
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
