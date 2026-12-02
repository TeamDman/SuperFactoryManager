use super::raw_syntax_flags::RawSyntaxFlags;
use std::collections::BTreeMap;
use tree_sitter_patched_arborium::Node;

#[derive(Clone)]
pub(super) struct RawSyntaxRegion {
    pub(super) ordinal: usize,
    pub(super) parent_ordinal: Option<usize>,
    pub(super) kind: String,
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) flags: RawSyntaxFlags,
}

pub(super) fn collect_raw_syntax_regions(root: Node<'_>) -> Vec<RawSyntaxRegion> {
    fn visit(node: Node<'_>, parent_ordinal: Option<usize>, output: &mut Vec<RawSyntaxRegion>) {
        let ordinal = output.len();
        output.push(RawSyntaxRegion {
            ordinal,
            parent_ordinal,
            kind: node.kind().to_owned(),
            start: node.start_byte(),
            end: node.end_byte(),
            flags: RawSyntaxFlags::from_node(&node),
        });
        for index in 0..node.child_count() {
            if let Some(child) = node.child(index) {
                visit(child, Some(ordinal), output);
            }
        }
    }

    let mut output = Vec::new();
    visit(root, None, &mut output);
    output
}

pub(super) fn smallest_containing_raw_region(
    start: usize,
    end: usize,
    raw: &[RawSyntaxRegion],
    raw_region_ids: &BTreeMap<usize, String>,
) -> Option<String> {
    raw.iter()
        .filter(|node| {
            node.start <= start && end <= node.end && (node.start < start || end < node.end)
        })
        .min_by_key(|node| (node.end.saturating_sub(node.start), node.ordinal))
        .and_then(|node| raw_region_ids.get(&node.ordinal))
        .cloned()
}
