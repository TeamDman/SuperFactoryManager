use super::JavaInteractionActionDraftOutput;
use super::JavaInteractionClassificationOutput;
use super::JavaInteractionClassificationStatus;
use super::JavaInteractionExceptionEffect;
use super::JavaInteractionExceptionOutput;
use super::JavaInteractionMapRequest;
use super::add_structural_outlinks::add_containment_outlinks;
use super::add_structural_outlinks::add_declaration_landmark_outlinks;
use super::add_structural_outlinks::add_delimiter_outlinks;
use super::add_structural_outlinks::add_structural_landmark_outlinks;
use super::add_structural_outlinks::enclosing_annotation_region_id;
use super::add_symbol_outlinks::add_symbol_outlinks;
use super::add_symbol_outlinks::usage_kind_name;
use super::add_synthetic_regions::add_gap_regions;
use super::add_synthetic_regions::add_signature_regions;
use super::classify_syntax_region::semantic_kind;
use super::complete_map::CompleteMap;
use super::interaction_ids::short_fingerprint;
use super::interaction_ids::stable_id;
use super::java_interaction_domain_output::domain;
use super::java_interaction_projection_output::projection;
use super::java_interaction_region_output::region;
use super::locate_interaction_region::containing_region_id;
use super::locate_interaction_region::region_text;
use super::outlink_builder::OutlinkBuilder;
use super::outlink_spec::OutlinkSpec;
use super::raw_syntax_region::collect_raw_syntax_regions;
use super::raw_syntax_region::smallest_containing_raw_region;
use crate::java_analysis::DefinitionDependencySourceRoot;
use crate::java_analysis::JavaDefinitionResolutionSurface;
use crate::java_analysis::JavaResolvedInteractionDocument;
use crate::java_analysis::JavaSourceWorkspace;
use crate::java_analysis::blake3_content_hash;
use crate::java_analysis::sha256_content_hash;
use eyre::Result;
use eyre::eyre;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::sync::Arc;

#[expect(
    clippy::too_many_lines,
    reason = "the ordered semantic-map assembly is one deterministic transaction whose stage ordering is contract evidence"
)]
pub(super) fn build_complete_map(
    request: &JavaInteractionMapRequest,
    resolved: &JavaResolvedInteractionDocument,
    surface: &Arc<JavaDefinitionResolutionSurface>,
    workspace: &JavaSourceWorkspace,
    dependency_source_roots: &[DefinitionDependencySourceRoot],
    semantic_generation: u64,
    semantic_fingerprint: &str,
) -> Result<CompleteMap> {
    let source = resolved.syntax.source.as_str();
    let document_short = short_fingerprint(&request.document.content_hash);
    let utf8_domain_id = format!("utf8:{document_short}");
    let text_domain_id = format!("text:{document_short}");
    let syntax_domain_id = format!("java-syntax:{document_short}");
    let path_domain_id = stable_id("path-domain", &[&request.document.address]);
    let utf8_to_text_projection_id = stable_id(
        "projection",
        &[&utf8_domain_id, &text_domain_id, "utf8-line-column-v1"],
    );
    let utf8_to_syntax_projection_id = stable_id(
        "projection",
        &[&utf8_domain_id, &syntax_domain_id, "arborium-java-v1"],
    );
    let provenance = format!("sfm:rust_java_semantics@{semantic_fingerprint}");
    let domains = vec![
        domain(
            &utf8_domain_id,
            "utf8",
            &["byte-offset"],
            "sfm:rust_java_semantics",
            &request.document.content_hash,
        ),
        domain(
            &text_domain_id,
            "text",
            &["line", "column"],
            "sfm:rust_java_semantics",
            &request.document.content_hash,
        ),
        domain(
            &syntax_domain_id,
            "java-syntax",
            &["node-id"],
            "sfm:rust_java_semantics",
            semantic_fingerprint,
        ),
        domain(
            &path_domain_id,
            "path",
            &["address"],
            "sfm:java_source_resolvers",
            &request.workspace.workspace_fingerprint,
        ),
    ];
    let projections = vec![
        projection(
            &utf8_to_text_projection_id,
            &utf8_domain_id,
            &text_domain_id,
            "lossless",
            "complete",
            "sfm:utf8_line_column_v1",
            &request.document.content_hash,
        ),
        projection(
            &utf8_to_syntax_projection_id,
            &utf8_domain_id,
            &syntax_domain_id,
            "one-to-many",
            "complete",
            "sfm:arborium_java_nodes_v1",
            semantic_fingerprint,
        ),
    ];

    let raw = collect_raw_syntax_regions(resolved.syntax.tree.root_node());
    let mut regions = Vec::new();
    let mut raw_region_ids = BTreeMap::new();
    for node in &raw {
        let text = source.get(node.start..node.end).unwrap_or_default();
        let semantic_kind = semantic_kind(node, text);
        let id = stable_id(
            "region",
            &[
                &document_short,
                &node.start.to_string(),
                &node.end.to_string(),
                &semantic_kind,
                &node.ordinal.to_string(),
            ],
        );
        raw_region_ids.insert(node.ordinal, id.clone());
        regions.push(region(
            id,
            &utf8_domain_id,
            node.start,
            node.end,
            semantic_kind,
            &provenance,
            &[
                utf8_to_text_projection_id.clone(),
                utf8_to_syntax_projection_id.clone(),
            ],
        ));
    }
    let root_region_id = raw_region_ids
        .get(&0)
        .cloned()
        .ok_or_else(|| eyre!("Arborium Java tree did not expose a root region"))?;

    let mut synthetic_parent = BTreeMap::<String, String>::new();
    add_gap_regions(
        source,
        &raw,
        &raw_region_ids,
        &utf8_domain_id,
        &provenance,
        &utf8_to_text_projection_id,
        &utf8_to_syntax_projection_id,
        &document_short,
        &mut regions,
        &mut synthetic_parent,
    );
    add_signature_regions(
        source,
        &raw,
        &raw_region_ids,
        &utf8_domain_id,
        &provenance,
        &utf8_to_text_projection_id,
        &utf8_to_syntax_projection_id,
        &document_short,
        &mut regions,
        &mut synthetic_parent,
    );

    // Java clients currently identify editor snapshots with SHA-256 while the
    // Rust syntax/index spans retain their established BLAKE3 source hashes.
    // Both hashes attest to these exact request-owned bytes; comparing tagged
    // hashes directly would silently discard every semantic usage region.
    let accepted_source_hashes = BTreeSet::from([
        request.document.content_hash.clone(),
        blake3_content_hash(source),
        sha256_content_hash(source),
    ]);
    let mut symbol_region_ids = Vec::new();
    for (ordinal, usage) in resolved.usages.iter().enumerate() {
        if usage.span.path != request.document.report_path
            || usage.span.source_set != request.document.source_set
            || !accepted_source_hashes.contains(&usage.span.source_hash)
        {
            continue;
        }
        let start = usize::try_from(usage.span.start_byte)
            .map_err(|error| eyre!("Java usage start does not fit usize: {error}"))?;
        let end = usize::try_from(usage.span.end_byte)
            .map_err(|error| eyre!("Java usage end does not fit usize: {error}"))?;
        if start > end
            || end > source.len()
            || !source.is_char_boundary(start)
            || !source.is_char_boundary(end)
        {
            continue;
        }
        let semantic_kind = format!("java-{}", usage_kind_name(usage.kind));
        let id = stable_id(
            "region",
            &[
                &document_short,
                &start.to_string(),
                &end.to_string(),
                &semantic_kind,
                &usage.target.canonical_selector(),
                &ordinal.to_string(),
            ],
        );
        let parent = smallest_containing_raw_region(start, end, &raw, &raw_region_ids)
            .unwrap_or_else(|| root_region_id.clone());
        synthetic_parent.insert(id.clone(), parent);
        symbol_region_ids.push((id.clone(), usage));
        if let Some(annotation_region_id) =
            enclosing_annotation_region_id(start, end, &raw, &raw_region_ids)
        {
            // An annotation is one deliberate interaction surface. Clicking
            // `@`, the name, or an argument-bearing annotation's remaining
            // syntax must offer the same resolved symbol relation; this is
            // not a nearest-token recovery rule.
            symbol_region_ids.push((annotation_region_id, usage));
        }
        regions.push(region(
            id,
            &utf8_domain_id,
            start,
            end,
            semantic_kind,
            &provenance,
            &[
                utf8_to_text_projection_id.clone(),
                utf8_to_syntax_projection_id.clone(),
            ],
        ));
    }

    regions.sort_by(|left, right| {
        (
            left.start_byte(),
            left.end_byte(),
            &left.semantic_kind,
            &left.id,
        )
            .cmp(&(
                right.start_byte(),
                right.end_byte(),
                &right.semantic_kind,
                &right.id,
            ))
    });
    regions.dedup_by(|left, right| left.id == right.id);

    let mut outlinks = OutlinkBuilder::new(semantic_generation, semantic_fingerprint);
    add_containment_outlinks(&raw, &raw_region_ids, &synthetic_parent, &mut outlinks);
    add_structural_landmark_outlinks(
        &raw,
        &raw_region_ids,
        &synthetic_parent,
        &regions,
        &mut outlinks,
    );
    outlinks.add(OutlinkSpec {
        source_region_id: root_region_id.clone(),
        destination_region_id: stable_id("path", &[&request.document.address]),
        destination_query: Some(request.document.address.clone()),
        relation_kind: "path".to_owned(),
        reason: "Document semantic root resolves to its authorized source address".to_owned(),
        confidence: "resolved".to_owned(),
        completeness: "complete".to_owned(),
        recommended_projection: "start".to_owned(),
        action_drafts: vec![JavaInteractionActionDraftOutput {
            action_id: "sfm:panel/open".to_owned(),
            arguments: vec![
                "sfm:text_editor".to_owned(),
                request.document.address.clone(),
            ],
        }],
    });

    let mut exceptions = Vec::new();
    add_delimiter_outlinks(
        source,
        &raw,
        &raw_region_ids,
        &mut outlinks,
        &mut exceptions,
    );
    add_declaration_landmark_outlinks(source, &raw, &raw_region_ids, &mut outlinks);
    let mut reciprocity = Vec::new();
    add_symbol_outlinks(
        request,
        surface,
        resolved,
        workspace,
        dependency_source_roots,
        &symbol_region_ids,
        &mut outlinks,
        &mut reciprocity,
        &mut exceptions,
    )?;

    let mut by_source = BTreeMap::<String, Vec<String>>::new();
    for outlink in &outlinks.values {
        by_source
            .entry(outlink.source_region_id.clone())
            .or_default()
            .push(outlink.id.clone());
    }
    let region_by_id = regions
        .iter()
        .map(|region| (region.id.clone(), region))
        .collect::<BTreeMap<_, _>>();
    for region in &regions {
        let is_whitespace = region_text(source, region)
            .is_some_and(|text| !text.is_empty() && text.chars().all(char::is_whitespace));
        let is_zero_width = region.start_byte() == region.end_byte();
        if !is_whitespace && !is_zero_width && !by_source.contains_key(&region.id) {
            let destination = synthetic_parent
                .get(&region.id)
                .cloned()
                .or_else(|| containing_region_id(region, &regions))
                .unwrap_or_else(|| root_region_id.clone());
            let outlink_id = outlinks.add(OutlinkSpec {
                source_region_id: region.id.clone(),
                destination_region_id: destination,
                destination_query: None,
                relation_kind: "recovery".to_owned(),
                reason: "Explicit syntax recovery route for a non-whitespace Java region"
                    .to_owned(),
                confidence: "recovery".to_owned(),
                completeness: "incomplete".to_owned(),
                recommended_projection: "start".to_owned(),
                action_drafts: Vec::new(),
            });
            by_source
                .entry(region.id.clone())
                .or_default()
                .push(outlink_id);
            exceptions.push(JavaInteractionExceptionOutput {
                id: stable_id("exception", &[&region.id, "recovery-navigation"]),
                region_id: region.id.clone(),
                code: "java.recovery-navigation".to_owned(),
                reason: "No exact semantic relation was available; the map published an explicit recovery relation instead of nearest-token guessing".to_owned(),
                effect: JavaInteractionExceptionEffect::FailsStrictProfile,
                witness: format!("{}..{}", region.start_byte(), region.end_byte()),
            });
        }
    }
    outlinks.values.sort();
    outlinks.values.dedup();
    by_source.clear();
    for outlink in &outlinks.values {
        by_source
            .entry(outlink.source_region_id.clone())
            .or_default()
            .push(outlink.id.clone());
    }

    let mut classifications = regions
        .iter()
        .map(|region| {
            let text = region_text(source, region).unwrap_or_default();
            let whitespace = !text.is_empty() && text.chars().all(char::is_whitespace);
            let zero_width = region.start_byte() == region.end_byte();
            let navigation_outlink_ids = by_source.get(&region.id).cloned().unwrap_or_default();
            if whitespace || zero_width {
                JavaInteractionClassificationOutput {
                    region_id: region.id.clone(),
                    status: JavaInteractionClassificationStatus::ExplicitNoAction,
                    reason_code: Some(if whitespace {
                        "java.whitespace".to_owned()
                    } else {
                        "java.zero-width-recovery-node".to_owned()
                    }),
                    navigation_outlink_ids,
                    contextual_action_ids: Vec::new(),
                }
            } else if navigation_outlink_ids.is_empty() {
                JavaInteractionClassificationOutput {
                    region_id: region.id.clone(),
                    status: JavaInteractionClassificationStatus::Unclassified,
                    reason_code: Some("java.no-navigation-outlink".to_owned()),
                    navigation_outlink_ids,
                    contextual_action_ids: Vec::new(),
                }
            } else {
                JavaInteractionClassificationOutput {
                    region_id: region.id.clone(),
                    status: JavaInteractionClassificationStatus::Actionable,
                    reason_code: None,
                    navigation_outlink_ids,
                    contextual_action_ids: Vec::new(),
                }
            }
        })
        .collect::<Vec<_>>();
    classifications.sort();
    classifications.dedup();
    reciprocity.sort();
    reciprocity.dedup();
    exceptions.sort();
    exceptions.dedup();

    let mut diagnostics = resolved.diagnostics.clone();
    diagnostics.sort_by(|left, right| {
        (&left.code, &left.message, &left.span).cmp(&(&right.code, &right.message, &right.span))
    });
    diagnostics.dedup();

    // This lookup guards against accidentally publishing an outlink from an
    // omitted local region after future builder changes.
    debug_assert!(outlinks.values.iter().all(|outlink| {
        region_by_id.contains_key(&outlink.source_region_id) || outlink.relation_kind == "reference"
    }));

    Ok(CompleteMap {
        domains,
        projections,
        regions,
        classifications,
        outlinks: outlinks.values,
        reciprocity,
        exceptions,
        diagnostics,
    })
}
