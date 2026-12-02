use super::JavaInteractionExceptionEffect;
use super::JavaInteractionExceptionOutput;
use super::JavaInteractionRegionOutput;
use super::classify_syntax_region::is_declaration_kind;
use super::interaction_ids::stable_id;
use super::outlink_builder::OutlinkBuilder;
use super::outlink_spec::OutlinkSpec;
use super::raw_syntax_flags::RawSyntaxFlags;
use super::raw_syntax_region::RawSyntaxRegion;
use std::collections::BTreeMap;

pub(super) fn add_containment_outlinks(
    raw: &[RawSyntaxRegion],
    raw_region_ids: &BTreeMap<usize, String>,
    synthetic_parent: &BTreeMap<String, String>,
    outlinks: &mut OutlinkBuilder,
) {
    for node in raw {
        let Some(parent_ordinal) = node.parent_ordinal else {
            continue;
        };
        let child = raw_region_ids[&node.ordinal].clone();
        let parent = raw_region_ids[&parent_ordinal].clone();
        add_containment_pair(outlinks, child, parent);
    }
    for (child, parent) in synthetic_parent {
        add_containment_pair(outlinks, child.clone(), parent.clone());
    }
}

fn add_containment_pair(outlinks: &mut OutlinkBuilder, child: String, parent: String) {
    outlinks.add(OutlinkSpec {
        source_region_id: child.clone(),
        destination_region_id: parent.clone(),
        destination_query: None,
        relation_kind: "containing-region".to_owned(),
        reason: "Arborium parent syntax region".to_owned(),
        confidence: "resolved".to_owned(),
        completeness: "complete".to_owned(),
        recommended_projection: "start".to_owned(),
        action_drafts: Vec::new(),
    });
    outlinks.add(OutlinkSpec {
        source_region_id: parent,
        destination_region_id: child,
        destination_query: None,
        relation_kind: "child-region".to_owned(),
        reason: "Arborium child syntax region".to_owned(),
        confidence: "resolved".to_owned(),
        completeness: "complete".to_owned(),
        recommended_projection: "start".to_owned(),
        action_drafts: Vec::new(),
    });
}

pub(super) fn add_structural_landmark_outlinks(
    raw: &[RawSyntaxRegion],
    raw_region_ids: &BTreeMap<usize, String>,
    synthetic_parent: &BTreeMap<String, String>,
    regions: &[JavaInteractionRegionOutput],
    outlinks: &mut OutlinkBuilder,
) {
    for signature in regions
        .iter()
        .filter(|region| region.semantic_kind == "java-signature")
    {
        let Some(declaration) = synthetic_parent.get(&signature.id) else {
            continue;
        };
        outlinks.add(OutlinkSpec {
            source_region_id: declaration.clone(),
            destination_region_id: signature.id.clone(),
            destination_query: None,
            relation_kind: "signature".to_owned(),
            reason: "Callable declaration exposes its signature region".to_owned(),
            confidence: "resolved".to_owned(),
            completeness: "complete".to_owned(),
            recommended_projection: "start".to_owned(),
            action_drafts: Vec::new(),
        });
    }

    for node in raw {
        let relation = if is_body_kind(&node.kind) {
            "body"
        } else if is_statement_kind(&node.kind) {
            "statement"
        } else {
            continue;
        };
        let ancestor = nearest_ancestor(raw, node.ordinal, |candidate| match relation {
            "body" => is_declaration_kind(&candidate.kind),
            "statement" => is_body_kind(&candidate.kind),
            _ => false,
        });
        let Some(ancestor) = ancestor else {
            continue;
        };
        outlinks.add(OutlinkSpec {
            source_region_id: raw_region_ids[&ancestor].clone(),
            destination_region_id: raw_region_ids[&node.ordinal].clone(),
            destination_query: None,
            relation_kind: relation.to_owned(),
            reason: format!("Java {relation} landmark derived from the Arborium syntax tree"),
            confidence: "resolved".to_owned(),
            completeness: "complete".to_owned(),
            recommended_projection: "start".to_owned(),
            action_drafts: Vec::new(),
        });
    }
}

fn nearest_ancestor(
    raw: &[RawSyntaxRegion],
    ordinal: usize,
    predicate: impl Fn(&RawSyntaxRegion) -> bool,
) -> Option<usize> {
    let mut current = raw.get(ordinal)?.parent_ordinal;
    while let Some(candidate) = current {
        let node = raw.get(candidate)?;
        if predicate(node) {
            return Some(candidate);
        }
        current = node.parent_ordinal;
    }
    None
}

fn is_body_kind(kind: &str) -> bool {
    matches!(
        kind,
        "class_body"
            | "interface_body"
            | "enum_body"
            | "annotation_type_body"
            | "constructor_body"
            | "block"
    )
}

fn is_statement_kind(kind: &str) -> bool {
    kind.ends_with("_statement") || kind == "expression_statement"
}

pub(super) fn add_delimiter_outlinks(
    source: &str,
    raw: &[RawSyntaxRegion],
    raw_region_ids: &BTreeMap<usize, String>,
    outlinks: &mut OutlinkBuilder,
    exceptions: &mut Vec<JavaInteractionExceptionOutput>,
) {
    let mut stacks = BTreeMap::<char, Vec<&RawSyntaxRegion>>::new();
    for node in raw
        .iter()
        .filter(|node| node.flags.contains(RawSyntaxFlags::LEAF))
    {
        let Some(text) = source.get(node.start..node.end) else {
            continue;
        };
        let mut chars = text.chars();
        let Some(character) = chars.next() else {
            continue;
        };
        if chars.next().is_some() {
            continue;
        }
        let opening = match character {
            '{' | '(' | '[' => {
                stacks.entry(character).or_default().push(node);
                continue;
            }
            '}' => '{',
            ')' => '(',
            ']' => '[',
            _ => continue,
        };

        let Some(open_node) = stacks.entry(opening).or_default().pop() else {
            let region_id = raw_region_ids[&node.ordinal].clone();
            exceptions.push(JavaInteractionExceptionOutput {
                        id: stable_id("exception", &[&region_id, "unmatched-closing-delimiter"]),
                        region_id,
                        code: "java.unmatched-closing-delimiter".to_owned(),
                        reason: "Arborium recovery exposed a closing delimiter without a matching opening delimiter".to_owned(),
                        effect: JavaInteractionExceptionEffect::FailsStrictProfile,
                        witness: format!("byte {}", node.start),
                    });
            continue;
        };
        let open_id = raw_region_ids[&open_node.ordinal].clone();
        let close_id = raw_region_ids[&node.ordinal].clone();
        for (source_id, destination_id, reason) in [
            (
                open_id.clone(),
                close_id.clone(),
                "Opening delimiter resolves to its closing delimiter",
            ),
            (
                close_id,
                open_id,
                "Closing delimiter resolves to its opening delimiter",
            ),
        ] {
            outlinks.add(OutlinkSpec {
                source_region_id: source_id,
                destination_region_id: destination_id,
                destination_query: None,
                relation_kind: "matching-delimiter".to_owned(),
                reason: reason.to_owned(),
                confidence: "resolved".to_owned(),
                completeness: "complete".to_owned(),
                recommended_projection: "start".to_owned(),
                action_drafts: Vec::new(),
            });
        }
    }
    for (delimiter, nodes) in stacks {
        for node in nodes {
            let region_id = raw_region_ids[&node.ordinal].clone();
            exceptions.push(JavaInteractionExceptionOutput {
                id: stable_id("exception", &[&region_id, "unmatched-opening-delimiter"]),
                region_id,
                code: "java.unmatched-opening-delimiter".to_owned(),
                reason: format!(
                    "Arborium recovery exposed opening delimiter `{delimiter}` without a matching closing delimiter"
                ),
                effect: JavaInteractionExceptionEffect::FailsStrictProfile,
                witness: format!("byte {}", node.start),
            });
        }
    }
}

pub(super) fn add_declaration_landmark_outlinks(
    _source: &str,
    raw: &[RawSyntaxRegion],
    raw_region_ids: &BTreeMap<usize, String>,
    outlinks: &mut OutlinkBuilder,
) {
    for declaration in raw.iter().filter(|node| is_declaration_kind(&node.kind)) {
        let descendants = raw
            .iter()
            .filter(|candidate| {
                candidate.flags.contains(RawSyntaxFlags::LEAF)
                    && declaration.start <= candidate.start
                    && candidate.end <= declaration.end
                    && candidate.start < candidate.end
            })
            .collect::<Vec<_>>();
        let Some(first) = descendants.first() else {
            continue;
        };
        let Some(last) = descendants.last() else {
            continue;
        };
        let declaration_id = raw_region_ids[&declaration.ordinal].clone();
        for (target, relation, projection, reason) in [
            (
                raw_region_ids[&first.ordinal].clone(),
                "declaration-start",
                "start",
                "First concrete token in declaration",
            ),
            (
                raw_region_ids[&last.ordinal].clone(),
                "declaration-end",
                "end",
                "Last concrete token in declaration",
            ),
        ] {
            outlinks.add(OutlinkSpec {
                source_region_id: declaration_id.clone(),
                destination_region_id: target,
                destination_query: None,
                relation_kind: relation.to_owned(),
                reason: reason.to_owned(),
                confidence: "resolved".to_owned(),
                completeness: "complete".to_owned(),
                recommended_projection: projection.to_owned(),
                action_drafts: Vec::new(),
            });
        }
    }
}

pub(super) fn enclosing_annotation_region_id(
    start: usize,
    end: usize,
    raw: &[RawSyntaxRegion],
    raw_region_ids: &BTreeMap<usize, String>,
) -> Option<String> {
    raw.iter()
        .filter(|node| {
            matches!(node.kind.as_str(), "marker_annotation" | "annotation")
                && node.start <= start
                && end <= node.end
                && (node.start < start || end < node.end)
        })
        .min_by_key(|node| (node.end.saturating_sub(node.start), node.ordinal))
        .and_then(|node| raw_region_ids.get(&node.ordinal))
        .cloned()
}
