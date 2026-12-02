use super::JavaInteractionActionDraftOutput;
use super::JavaInteractionExceptionEffect;
use super::JavaInteractionExceptionOutput;
use super::JavaInteractionMapRequest;
use super::JavaInteractionReciprocityOutput;
use super::JavaInteractionReciprocityStatus;
use super::enrich_dependency_source_span::enrich_dependency_source_span;
use super::enrich_dependency_source_span::source_span_witness;
use super::interaction_ids::stable_id;
use super::outlink_builder::OutlinkBuilder;
use super::outlink_spec::OutlinkSpec;
use crate::java_analysis::DefinitionDependencySourceRoot;
use crate::java_analysis::DefinitionSourceSpanOutput;
use crate::java_analysis::JavaDefinitionResolutionSurface;
use crate::java_analysis::JavaResolvedInteractionDocument;
use crate::java_analysis::JavaSourceWorkspace;
use crate::java_analysis::JavaSymbolIdentityOutput;
use crate::java_analysis::JavaSymbolUsageOutput;
use crate::java_analysis::JavaUsageKind;
use crate::java_analysis::ResolutionConfidence;
use crate::java_analysis::definition_at_position_definition;
use eyre::Result;
use std::collections::BTreeSet;
use std::sync::Arc;

#[expect(
    clippy::too_many_arguments,
    reason = "symbol relation publication keeps all reciprocal outputs explicit"
)]
pub(super) fn add_symbol_outlinks(
    request: &JavaInteractionMapRequest,
    surface: &Arc<JavaDefinitionResolutionSurface>,
    resolved: &JavaResolvedInteractionDocument,
    workspace: &JavaSourceWorkspace,
    dependency_source_roots: &[DefinitionDependencySourceRoot],
    symbol_regions: &[(String, &JavaSymbolUsageOutput)],
    outlinks: &mut OutlinkBuilder,
    reciprocity: &mut Vec<JavaInteractionReciprocityOutput>,
    exceptions: &mut Vec<JavaInteractionExceptionOutput>,
) -> Result<()> {
    let definition_request = request.as_definition_request()?;
    for (source_region_id, usage) in symbol_regions {
        let symbols = BTreeSet::from([usage.target.clone()]);
        let mut definitions = surface.definitions_for_symbols(&symbols);
        definitions.extend(
            resolved
                .local_definitions
                .iter()
                .filter(|definition| definition.symbol == usage.target)
                .cloned(),
        );
        definitions.sort();
        definitions.dedup();
        if definitions.is_empty() {
            exceptions.push(JavaInteractionExceptionOutput {
                id: stable_id("exception", &[source_region_id, "unresolved-definition"]),
                region_id: source_region_id.clone(),
                code: "java.unresolved-definition".to_owned(),
                reason: format!(
                    "No exact declaration was resolved for {}",
                    usage.target.canonical_selector()
                ),
                effect: JavaInteractionExceptionEffect::FailsStrictProfile,
                witness: source_span_witness(&usage.span),
            });
            continue;
        }
        for definition in definitions {
            let mut output =
                definition_at_position_definition(&definition, workspace, &definition_request);
            workspace
                .jdk_sources
                .enrich_span(&mut output.identifier_span);
            workspace
                .jdk_sources
                .enrich_span(&mut output.declaration_span);
            enrich_dependency_source_span(&mut output.identifier_span, dependency_source_roots);
            enrich_dependency_source_span(&mut output.declaration_span, dependency_source_roots);
            let destination = definition_region_id(&output.identifier_span, &usage.target);
            let confidence = confidence_name(usage.confidence).to_owned();
            let completeness = if usage.confidence == ResolutionConfidence::Resolved {
                "complete"
            } else {
                "incomplete"
            }
            .to_owned();
            let selector = usage.target.canonical_selector();
            let definition_id = outlinks.add(OutlinkSpec {
                source_region_id: source_region_id.clone(),
                destination_region_id: destination.clone(),
                destination_query: Some(output.identifier_span.address.clone()),
                relation_kind: "definition".to_owned(),
                reason: format!("Resolved {} definition", usage_kind_name(usage.kind)),
                confidence: confidence.clone(),
                completeness: completeness.clone(),
                recommended_projection: "start".to_owned(),
                action_drafts: vec![JavaInteractionActionDraftOutput {
                    action_id: "sfm:symbol/definition/open".to_owned(),
                    arguments: vec![selector.clone()],
                }],
            });
            let reference_id = outlinks.add(OutlinkSpec {
                source_region_id: destination,
                destination_region_id: source_region_id.clone(),
                destination_query: Some(request.document.address.clone()),
                relation_kind: "reference".to_owned(),
                reason: "Inverse reference witnessed by the same resolved static usage".to_owned(),
                confidence,
                completeness,
                recommended_projection: "start".to_owned(),
                action_drafts: vec![JavaInteractionActionDraftOutput {
                    action_id: "sfm:symbol/references/open".to_owned(),
                    arguments: vec![selector],
                }],
            });
            reciprocity.push(JavaInteractionReciprocityOutput {
                definition_outlink_id: definition_id,
                reference_outlink_id: reference_id,
                status: JavaInteractionReciprocityStatus::Verified,
                exception_code: None,
                witness: source_span_witness(&usage.span),
            });
        }
        if definitions_count_for_target(surface, resolved, &usage.target) > 1 {
            exceptions.push(JavaInteractionExceptionOutput {
                id: stable_id("exception", &[source_region_id, "ambiguous-definition"]),
                region_id: source_region_id.clone(),
                code: "java.ambiguous-definition".to_owned(),
                reason: "Several exact declaration candidates remain and must be presented as a constrained choice".to_owned(),
                effect: JavaInteractionExceptionEffect::Informational,
                witness: source_span_witness(&usage.span),
            });
        }
    }
    Ok(())
}

fn definitions_count_for_target(
    surface: &Arc<JavaDefinitionResolutionSurface>,
    resolved: &JavaResolvedInteractionDocument,
    target: &JavaSymbolIdentityOutput,
) -> usize {
    let selected = BTreeSet::from([target.clone()]);
    surface
        .definitions_for_symbols(&selected)
        .into_iter()
        .chain(
            resolved
                .local_definitions
                .iter()
                .filter(|definition| definition.symbol == *target)
                .cloned(),
        )
        .collect::<BTreeSet<_>>()
        .len()
}

fn definition_region_id(
    span: &DefinitionSourceSpanOutput,
    symbol: &JavaSymbolIdentityOutput,
) -> String {
    stable_id(
        "java-syntax",
        &[
            &span.resolver_id,
            &span.root_id,
            &span.root_relative_path,
            &span.source_hash,
            &span.start_byte.to_string(),
            &span.end_byte.to_string(),
            &symbol.canonical_selector(),
        ],
    )
}

pub(super) fn usage_kind_name(kind: JavaUsageKind) -> &'static str {
    match kind {
        JavaUsageKind::Declaration => "declaration",
        JavaUsageKind::Import => "import",
        JavaUsageKind::TypeReference => "type-reference",
        JavaUsageKind::FieldReference => "field-reference",
        JavaUsageKind::Invocation => "invocation",
        JavaUsageKind::MethodReference => "method-reference",
        JavaUsageKind::LocalReference => "local-reference",
    }
}

fn confidence_name(confidence: ResolutionConfidence) -> &'static str {
    match confidence {
        ResolutionConfidence::Resolved => "resolved",
        ResolutionConfidence::PartiallyResolved => "partially-resolved",
        ResolutionConfidence::Unresolved => "recovery",
    }
}
