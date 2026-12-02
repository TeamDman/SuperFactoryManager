use super::JavaInteractionRegionOutput;
use super::interaction_ids::stable_id;
use super::java_interaction_region_output::region;
use super::raw_syntax_flags::RawSyntaxFlags;
use super::raw_syntax_region::RawSyntaxRegion;
use super::raw_syntax_region::smallest_containing_raw_region;
use std::collections::BTreeMap;
use std::iter::once;

#[expect(
    clippy::too_many_arguments,
    reason = "gap regions need explicit map identities and output ownership"
)]
pub(super) fn add_gap_regions(
    source: &str,
    raw: &[RawSyntaxRegion],
    raw_region_ids: &BTreeMap<usize, String>,
    domain_id: &str,
    provenance: &str,
    text_projection_id: &str,
    syntax_projection_id: &str,
    document_short: &str,
    regions: &mut Vec<JavaInteractionRegionOutput>,
    synthetic_parent: &mut BTreeMap<String, String>,
) {
    let mut leaves = raw
        .iter()
        .filter(|node| node.flags.contains(RawSyntaxFlags::LEAF) && node.start < node.end)
        .map(|node| (node.start, node.end))
        .collect::<Vec<_>>();
    leaves.sort_unstable();
    leaves.dedup();
    let mut cursor = 0;
    let mut gap_ordinal = 0_u64;
    for (start, end) in leaves.into_iter().chain(once((source.len(), source.len()))) {
        if cursor < start {
            for (run_start, run_end, whitespace) in classified_runs(source, cursor, start) {
                let semantic_kind = if whitespace {
                    "java-whitespace"
                } else {
                    "java-malformed-recovery"
                };
                let id = stable_id(
                    "region",
                    &[
                        document_short,
                        &run_start.to_string(),
                        &run_end.to_string(),
                        semantic_kind,
                        &format!("gap-{gap_ordinal}"),
                    ],
                );
                gap_ordinal = gap_ordinal.saturating_add(1);
                let parent =
                    smallest_containing_raw_region(run_start, run_end, raw, raw_region_ids)
                        .unwrap_or_else(|| raw_region_ids[&0].clone());
                synthetic_parent.insert(id.clone(), parent);
                regions.push(region(
                    id,
                    domain_id,
                    run_start,
                    run_end,
                    semantic_kind.to_owned(),
                    provenance,
                    &[
                        text_projection_id.to_owned(),
                        syntax_projection_id.to_owned(),
                    ],
                ));
            }
        }
        cursor = cursor.max(end);
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "signature regions need explicit map identities and output ownership"
)]
pub(super) fn add_signature_regions(
    _source: &str,
    raw: &[RawSyntaxRegion],
    raw_region_ids: &BTreeMap<usize, String>,
    domain_id: &str,
    provenance: &str,
    text_projection_id: &str,
    syntax_projection_id: &str,
    document_short: &str,
    regions: &mut Vec<JavaInteractionRegionOutput>,
    synthetic_parent: &mut BTreeMap<String, String>,
) {
    for declaration in raw.iter().filter(|node| {
        matches!(
            node.kind.as_str(),
            "method_declaration" | "constructor_declaration" | "compact_constructor_declaration"
        )
    }) {
        let Some(body) = raw.iter().find(|candidate| {
            candidate.parent_ordinal == Some(declaration.ordinal)
                && matches!(candidate.kind.as_str(), "block" | "constructor_body")
        }) else {
            continue;
        };
        if declaration.start >= body.start {
            continue;
        }
        let id = stable_id(
            "region",
            &[
                document_short,
                &declaration.start.to_string(),
                &body.start.to_string(),
                "java-signature",
                &declaration.ordinal.to_string(),
            ],
        );
        synthetic_parent.insert(id.clone(), raw_region_ids[&declaration.ordinal].clone());
        regions.push(region(
            id,
            domain_id,
            declaration.start,
            body.start,
            "java-signature".to_owned(),
            provenance,
            &[
                text_projection_id.to_owned(),
                syntax_projection_id.to_owned(),
            ],
        ));
    }
}

fn classified_runs(source: &str, start: usize, end: usize) -> Vec<(usize, usize, bool)> {
    let Some(text) = source.get(start..end) else {
        return Vec::new();
    };
    let mut output = Vec::new();
    let mut run_start = start;
    let mut run_whitespace = None;
    for (relative, character) in text.char_indices() {
        let whitespace = character.is_whitespace();
        if let Some(current) = run_whitespace
            && current != whitespace
        {
            output.push((run_start, start + relative, current));
            run_start = start + relative;
        }
        run_whitespace = Some(whitespace);
    }
    if let Some(whitespace) = run_whitespace {
        output.push((run_start, end, whitespace));
    }
    output
}
