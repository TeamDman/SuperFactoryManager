use super::java_syntax::node_text;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use tree_sitter_patched_arborium::Node;

#[derive(Clone, Debug, Default)]
pub(super) struct JavaImports {
    pub(super) direct: BTreeMap<String, String>,
    pub(super) wildcards: BTreeSet<String>,
}

pub(super) fn find_package_name(root: Node<'_>, source: &str) -> Option<String> {
    let mut cursor = root.walk();
    root.named_children(&mut cursor)
        .find(|child| child.kind() == "package_declaration")
        .and_then(|node| node_text(node, source))
        .map(|text| {
            text.trim_start_matches("package")
                .trim_end_matches(';')
                .trim()
                .to_string()
        })
}

pub(super) fn find_imports(root: Node<'_>, source: &str) -> JavaImports {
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
        } else if let Some(simple_name) = normalized.rsplit('.').next() {
            imports
                .direct
                .insert(simple_name.to_string(), normalized.to_string());
        }
    }
    imports
}
