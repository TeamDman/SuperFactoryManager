use super::core_project_inputs::CoreProjectInputs;
use super::core_selection::CoreSelection;
use super::selected_core_input::SelectedCoreInput;
use super::target_context::target_id;
use super::target_context::validate_target_flags;
use super::validate_output_path::validate_output_path;
use super::validate_output_path::validate_path_collisions;
use crate::sfm_template::Bindings;
use crate::source_projection::context::ProjectionContext;
use crate::source_projection::core_file_inventory::CoreFileInventory;
use crate::source_projection::core_network_layout::NETWORK_REGISTRATION_PATH;
use crate::source_projection::core_network_layout::validate_network_context;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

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

pub(super) fn select_validated_core_inputs(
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

pub(super) fn validate_inventory_paths(inventory: &CoreFileInventory) -> Result<()> {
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
