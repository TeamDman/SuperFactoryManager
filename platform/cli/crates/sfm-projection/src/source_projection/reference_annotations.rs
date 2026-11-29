//! Executed zero-output declarations, including metadata-selected path moves.
use super::context::ProjectionContext;
use super::provenance::sha256;
use super::reference_associations::ReferenceAssociations;
use crate::sfm_template::Bindings;
use std::collections::BTreeMap;
/// Render only executed whole-line reference declarations for this context.
/// # Errors
/// Rejects the same invalid directives/contexts as the ordinary renderer.
pub fn associations(
    source: &str,
    source_path: &str,
    raw: &[u8],
    context: &ProjectionContext,
) -> eyre::Result<ReferenceAssociations> {
    associations_with_bindings(source, source_path, raw, context, &context.bindings()?)
}

pub(super) fn associations_with_bindings(
    source: &str,
    source_path: &str,
    raw: &[u8],
    context: &ProjectionContext,
    bindings: &Bindings,
) -> eyre::Result<ReferenceAssociations> {
    let prepared = super::PreparedSource::parse(source)?;
    from_prepared(
        &prepared,
        source_path,
        &sha256(raw),
        context,
        bindings,
        &sha256(facet_json::to_string(context)?.as_bytes()),
    )
}

pub(super) fn from_prepared(
    prepared: &super::PreparedSource,
    source_path: &str,
    source_identity: &str,
    context: &ProjectionContext,
    bindings: &Bindings,
    context_identity: &str,
) -> eyre::Result<ReferenceAssociations> {
    let mut conditions = BTreeMap::new();
    let mut unique = BTreeMap::new();
    if let super::PreparedSource::Template(template) = prepared {
        for (name, line) in &template.referenced_conditions {
            let enabled = bindings
                .boolean(name)
                .map_err(|error| eyre::eyre!("line {line}: {error}"))?;
            conditions.insert(name.clone(), enabled);
        }
        for reference in template.active_references(bindings)? {
            unique.entry(reference.identity()).or_insert(reference);
        }
    }
    let mut references: Vec<_> = unique.into_values().collect();
    references.sort();
    Ok(ReferenceAssociations {
        schema: "sfm:related-references@1".into(),
        references,
        projection_key: context.projection_key.clone(),
        context_sha256: context_identity.to_owned(),
        conditions,
        declarations: BTreeMap::from([(source_path.into(), source_identity.to_owned())]),
    })
}
