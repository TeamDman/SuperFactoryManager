use tree_sitter_patched_arborium::Node;

pub(super) fn is_type_declaration(kind: &str) -> bool {
    matches!(
        kind,
        "class_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "record_declaration"
            | "annotation_type_declaration"
    )
}

pub(super) fn declaration_name(node: Node<'_>, source: &str) -> Option<String> {
    node.child_by_field_name("name")
        .and_then(|name| node_text(name, source))
        .map(ToOwned::to_owned)
}

pub(super) fn declaration_superclass<'a>(node: Node<'a>, source: &'a str) -> Option<&'a str> {
    node.child_by_field_name("superclass")
        .and_then(|superclass| {
            superclass
                .child_by_field_name("type")
                .or_else(|| first_named_child(superclass))
        })
        .and_then(|type_node| node_text(type_node, source))
}

pub(super) fn node_text<'a>(node: Node<'_>, source: &'a str) -> Option<&'a str> {
    source.get(node.byte_range())
}

pub(super) fn first_named_child(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).next()
}

pub(super) fn first_error_node(node: Node<'_>) -> Option<Node<'_>> {
    if node.kind() == "ERROR" || node.is_missing() {
        return Some(node);
    }
    let mut cursor = node.walk();
    node.named_children(&mut cursor).find_map(first_error_node)
}

pub(super) fn method_declaration_signature(node: Node<'_>, source: &str) -> Option<String> {
    let declaration = node_text(node, source)?;
    let declaration = declaration
        .split_once('{')
        .map_or(declaration, |(signature, _)| signature)
        .trim_end_matches(';');
    let declaration = normalize_java_declaration_spacing(declaration);
    (!declaration.is_empty()).then_some(declaration)
}

fn normalize_java_declaration_spacing(declaration: &str) -> String {
    let mut normalized = declaration.split_whitespace().collect::<Vec<_>>().join(" ");
    for (from, to) in [
        ("( ", "("),
        (" )", ")"),
        (" ,", ","),
        ("[ ", "["),
        (" ]", "]"),
        (" .", "."),
        (". ", "."),
    ] {
        normalized = normalized.replace(from, to);
    }
    normalized
}
