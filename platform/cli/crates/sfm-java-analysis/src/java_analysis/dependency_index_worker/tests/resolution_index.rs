use super::super::super::JavaDependencyResolutionDefinition;
use super::super::super::JavaSourceSpanOutput;
use super::super::super::JavaSymbolDefinitionOutput;
use super::super::super::JavaSymbolIdentityOutput;
use super::super::super::JavaSymbolKind;
use super::super::super::ResolutionConfidence;
use super::super::resolution_index::read_resolution_body_relevant;
use super::super::resolution_vocabulary::java_member_access_tokens;
use super::super::resolution_vocabulary::relevant_resolution_definitions;
use super::fixtures::read_resolution_body;
use super::fixtures::write_resolution_body;
use std::collections::BTreeSet;
use std::fs;

#[test]
fn per_file_resolution_filter_is_a_conservative_identifier_superset() {
    let definition = |kind, owner: &str, name: &str| JavaDependencyResolutionDefinition {
        symbol: JavaSymbolIdentityOutput {
            kind,
            owner: owner.to_owned(),
            name: name.to_owned(),
            descriptor: None,
            qualified_name: format!("{owner}.{name}"),
        },
        source_set: "dependency:minecraft:main".to_owned(),
    };
    let definitions = vec![
        definition(JavaSymbolKind::Class, "example", "Editor"),
        definition(JavaSymbolKind::Class, "example", "Unused"),
        definition(JavaSymbolKind::Method, "example.Editor", "render"),
        definition(JavaSymbolKind::Method, "example.Unused", "render"),
        definition(JavaSymbolKind::Field, "example.Editor", "value"),
        definition(JavaSymbolKind::Constructor, "example.Editor", "<init>"),
    ];
    let filtered = relevant_resolution_definitions(
        &definitions,
        "import example.Editor; class Use { void go() { new Editor().render(); } }",
    );
    let symbols = filtered
        .iter()
        .map(|definition| (definition.symbol.kind, definition.symbol.name.as_str()))
        .collect::<BTreeSet<_>>();

    assert!(symbols.contains(&(JavaSymbolKind::Class, "Editor")));
    assert!(symbols.contains(&(JavaSymbolKind::Method, "render")));
    assert!(symbols.contains(&(JavaSymbolKind::Constructor, "<init>")));
    assert!(!symbols.contains(&(JavaSymbolKind::Class, "Unused")));
    assert!(!symbols.contains(&(JavaSymbolKind::Field, "value")));
    assert_eq!(
        filtered
            .iter()
            .filter(|definition| definition.symbol.name == "render")
            .count(),
        1
    );
}

#[test]
fn member_access_tokens_require_dot_qualification_and_allow_whitespace() {
    let tokens = java_member_access_tokens(
        "Config . setup(); value = other\n  . value; import static example.Type.FIELD;",
    );

    assert!(tokens.contains("setup"));
    assert!(tokens.contains("value"));
    assert!(tokens.contains("FIELD"));
    assert!(!tokens.contains("Config"));
}

#[test]
fn compact_resolution_reader_allocates_only_relevant_identifier_rows() {
    let temporary = tempfile::tempdir().expect("temporary resolution index");
    let path = temporary.path().join("resolution.tsv");
    fs::write(
        &path,
        concat!(
            "sfm.dependency-symbol-resolution-index/3\n",
            "class\texample\tEditor\t\texample.Editor\tdependency:example\n",
            "class\texample\tUnused\t\texample.Unused\tdependency:example\n",
            "method\texample.Editor\trender\t()V\texample.Editor.render\tdependency:example\n",
            "method\texample.Unused\trender\t()V\texample.Unused.render\tdependency:example\n",
            "field\texample.Editor\tvalue\tI\texample.Editor.value\tdependency:example\n",
            "constructor\texample.Editor\t<init>\t()V\texample.Editor.<init>\tdependency:example\n",
        ),
    )
    .expect("write compact resolution index");
    let identifiers = ["Editor", "render"]
        .into_iter()
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    let member_accesses = ["render"]
        .into_iter()
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();

    let definitions = read_resolution_body_relevant(&path, &identifiers, &member_accesses)
        .expect("read relevant rows");
    let symbols = definitions
        .iter()
        .map(|definition| (definition.symbol.kind, definition.symbol.name.as_str()))
        .collect::<BTreeSet<_>>();

    assert_eq!(symbols.len(), 3);
    assert!(symbols.contains(&(JavaSymbolKind::Class, "Editor")));
    assert!(symbols.contains(&(JavaSymbolKind::Method, "render")));
    assert!(symbols.contains(&(JavaSymbolKind::Constructor, "<init>")));
    assert!(!symbols.contains(&(JavaSymbolKind::Class, "Unused")));
    assert!(!symbols.contains(&(JavaSymbolKind::Field, "value")));
}

#[test]
fn compact_resolution_index_round_trips_records_individually() {
    let temporary = tempfile::tempdir().expect("temporary resolution index");
    let path = temporary.path().join("resolution.jsonl");
    let definitions = (0..12_000)
        .map(|index| {
            let source_set = format!("dependency:fixture:{index}");
            let span = JavaSourceSpanOutput {
                path: format!("dependency/fixture/Type{index}.java"),
                source_set,
                source_hash: format!("blake3:{index}"),
                start_byte: 0,
                end_byte: 1,
                start_line: 1,
                start_column: 1,
                end_line: 1,
                end_column: 2,
            };
            JavaSymbolDefinitionOutput {
                symbol: JavaSymbolIdentityOutput {
                    kind: JavaSymbolKind::Class,
                    owner: "fixture".to_owned(),
                    name: format!("Type{index}"),
                    descriptor: None,
                    qualified_name: format!("fixture.Type{index}"),
                },
                identifier_span: span.clone(),
                declaration_span: span,
                confidence: ResolutionConfidence::Resolved,
            }
        })
        .collect::<Vec<_>>();

    write_resolution_body(&path, &definitions).expect("write compact resolution index");
    let round_trip = read_resolution_body(&path).expect("read compact resolution index");
    assert_eq!(round_trip.len(), definitions.len());
    assert_eq!(
        round_trip
            .iter()
            .find(|definition| definition.symbol.qualified_name == "fixture.Type17")
            .expect("Type17")
            .source_set,
        "dependency:fixture:17"
    );
}
