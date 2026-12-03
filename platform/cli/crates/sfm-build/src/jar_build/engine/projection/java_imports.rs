use super::source_catalog::node_text;
use std::collections::BTreeSet;
use tree_sitter_patched_arborium::Node;

#[derive(Default)]
pub(in crate::jar_build::engine) struct JavaImports {
    pub(in crate::jar_build::engine) direct: BTreeSet<String>,
    pub(in crate::jar_build::engine) wildcards: BTreeSet<String>,
}

pub(in crate::jar_build::engine) fn find_imports(root: Node<'_>, source: &str) -> JavaImports {
    let mut imports = JavaImports::default();
    let mut cursor = root.walk();
    for node in root
        .named_children(&mut cursor)
        .filter(|node| node.kind() == "import_declaration")
    {
        let Some(text) = node_text(node, source) else {
            continue;
        };
        let normalized = text
            .trim()
            .trim_start_matches("import")
            .trim_start_matches("static")
            .trim()
            .trim_end_matches(';')
            .trim();
        if let Some(package) = normalized.strip_suffix(".*") {
            imports.wildcards.insert(package.to_string());
        } else {
            imports.direct.insert(normalized.to_string());
        }
    }
    imports
}
