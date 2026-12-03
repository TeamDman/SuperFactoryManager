use crate::source_projection::core_inputs::CoreSelection;
use eyre::Result;

pub(super) fn selected_template_mode(selection: &CoreSelection, output: &str) -> Result<bool> {
    Ok(selection
        .inputs
        .get(output)
        .ok_or_else(|| eyre::eyre!("catalog artifact has no selected input metadata: {output}"))?
        .template)
}
