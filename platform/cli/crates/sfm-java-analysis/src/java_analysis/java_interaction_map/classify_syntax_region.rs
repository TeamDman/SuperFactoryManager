use super::raw_syntax_flags::RawSyntaxFlags;
use super::raw_syntax_region::RawSyntaxRegion;

pub(super) fn semantic_kind(node: &RawSyntaxRegion, text: &str) -> String {
    if node.flags.contains(RawSyntaxFlags::ERROR) || node.kind == "ERROR" {
        return "java-malformed-recovery".to_owned();
    }
    if node.flags.contains(RawSyntaxFlags::MISSING) {
        return "java-missing-syntax".to_owned();
    }
    match node.kind.as_str() {
        "program" => "java-semantic-root",
        "package_declaration" => "java-package-declaration",
        "import_declaration" => "java-import",
        "modifiers" => "java-modifiers",
        "marker_annotation" | "annotation" | "annotation_type_declaration" => "java-annotation",
        "class_declaration" => "java-class-declaration",
        "interface_declaration" => "java-interface-declaration",
        "enum_declaration" => "java-enum-declaration",
        "record_declaration" => "java-record-declaration",
        "field_declaration" | "constant_declaration" | "enum_constant" => "java-field-declaration",
        "local_variable_declaration" => "java-local-declaration",
        "variable_declarator" => "java-variable-declarator",
        "method_declaration" => "java-method-declaration",
        "constructor_declaration" | "compact_constructor_declaration" => {
            "java-constructor-declaration"
        }
        "formal_parameter" | "spread_parameter" | "receiver_parameter" => {
            "java-parameter-declaration"
        }
        "class_body"
        | "interface_body"
        | "enum_body"
        | "annotation_type_body"
        | "constructor_body"
        | "block" => "java-body",
        "scoped_identifier" | "scoped_type_identifier" | "qualified_identifier" => {
            "java-qualified-name"
        }
        "identifier" | "type_identifier" => "java-identifier",
        "line_comment" | "block_comment" => "java-comment",
        kind if kind.ends_with("_statement") || kind == "expression_statement" => "java-statement",
        kind if kind.ends_with("_literal")
            || matches!(
                kind,
                "decimal_integer_literal"
                    | "hex_integer_literal"
                    | "octal_integer_literal"
                    | "binary_integer_literal"
                    | "decimal_floating_point_literal"
                    | "hex_floating_point_literal"
                    | "true"
                    | "false"
                    | "null_literal"
            ) =>
        {
            "java-literal"
        }
        _ if node.flags.contains(RawSyntaxFlags::LEAF) && is_delimiter(text) => "java-delimiter",
        _ if node.flags.contains(RawSyntaxFlags::LEAF) && is_operator(text) => "java-operator",
        _ if node.flags.contains(RawSyntaxFlags::LEAF) && is_punctuation(text) => {
            "java-punctuation"
        }
        _ if node.flags.contains(RawSyntaxFlags::LEAF)
            && !node.flags.contains(RawSyntaxFlags::NAMED) =>
        {
            "java-keyword"
        }
        _ => return format!("java-syntax-{}", node.kind.replace('_', "-")),
    }
    .to_owned()
}

pub(super) fn is_declaration_kind(kind: &str) -> bool {
    matches!(
        kind,
        "class_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "record_declaration"
            | "annotation_type_declaration"
            | "field_declaration"
            | "constant_declaration"
            | "enum_constant"
            | "local_variable_declaration"
            | "method_declaration"
            | "constructor_declaration"
            | "compact_constructor_declaration"
            | "formal_parameter"
            | "spread_parameter"
            | "receiver_parameter"
    )
}

fn is_delimiter(text: &str) -> bool {
    matches!(text, "{" | "}" | "(" | ")" | "[" | "]")
}

fn is_operator(text: &str) -> bool {
    matches!(
        text,
        "+" | "-"
            | "*"
            | "/"
            | "%"
            | "="
            | "=="
            | "!="
            | "<"
            | ">"
            | "<="
            | ">="
            | "&&"
            | "||"
            | "!"
            | "&"
            | "|"
            | "^"
            | "~"
            | "<<"
            | ">>"
            | ">>>"
            | "++"
            | "--"
            | "+="
            | "-="
            | "*="
            | "/="
            | "%="
            | "&="
            | "|="
            | "^="
            | "<<="
            | ">>="
            | ">>>="
            | "->"
            | "::"
            | "?"
            | ":"
    )
}

fn is_punctuation(text: &str) -> bool {
    matches!(text, ";" | "," | "." | "@" | "..." | "_")
}
