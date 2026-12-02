use super::JavaInteractionFileOutput;
use super::JavaInteractionMapRequest;
use super::JavaInteractionMapResult;
use super::build_complete_map::build_complete_map;
use super::paginate_complete_map::paginate_complete_map;
use crate::java_analysis::DefinitionDependencySourceRoot;
use crate::java_analysis::JavaDefinitionResolutionSurface;
use crate::java_analysis::JavaResolvedInteractionDocument;
use crate::java_analysis::JavaSourceWorkspace;
use eyre::Result;
use std::sync::Arc;

/// Build one complete semantic map, then return the independently paged region
/// and inventory windows requested by the caller.
#[expect(
    clippy::too_many_arguments,
    reason = "the builder receives explicit immutable semantic authorities and returns one frozen contract page"
)]
pub(crate) fn build_java_interaction_map(
    request: &JavaInteractionMapRequest,
    resolved: &JavaResolvedInteractionDocument,
    surface: &Arc<JavaDefinitionResolutionSurface>,
    workspace: &JavaSourceWorkspace,
    dependency_source_roots: &[DefinitionDependencySourceRoot],
    inventory: Vec<JavaInteractionFileOutput>,
    semantic_generation: u64,
    semantic_fingerprint: String,
) -> Result<JavaInteractionMapResult> {
    let complete = build_complete_map(
        request,
        resolved,
        surface,
        workspace,
        dependency_source_roots,
        semantic_generation,
        &semantic_fingerprint,
    )?;
    paginate_complete_map(
        request,
        semantic_generation,
        semantic_fingerprint,
        complete,
        inventory,
    )
}

#[cfg(test)]
#[path = "build_java_interaction_map_tests.rs"]
mod tests;
