use super::super::JavaDependencyResolutionDefinition;
use super::super::analyze_definition_at_position;
use super::super::test_fixtures::context;
use super::super::test_fixtures::dependency_type;
use super::JavaSymbolIndex;
use crate::java_analysis::DefinitionAtPositionOutcome;
use crate::java_analysis::DefinitionAtPositionRequest;
use crate::java_analysis::DefinitionDocumentInput;
use crate::java_analysis::DefinitionTextPositionInput;
use crate::java_analysis::DefinitionWorkspaceIdentityInput;
use crate::java_analysis::JavaClasspathMode;
use crate::java_analysis::JavaSourceFile;
use crate::java_analysis::JavaSourceRootAuthority;
use crate::java_analysis::JavaSourceRootKind;
use crate::java_analysis::JavaSourceRootOutput;
use crate::java_analysis::JavaSourceSetOutput;
use crate::java_analysis::JavaSourceWorkspace;
use crate::java_analysis::JavaSymbolGlob;
use crate::java_analysis::JavaSymbolIdentityOutput;
use crate::java_analysis::JavaSymbolKind;
use crate::java_analysis::JavaSymbolSelector;
use crate::java_analysis::JavaUsageKind;
use crate::java_analysis::JdkSourceDomainState;
use crate::java_analysis::ResolutionConfidence;
use crate::java_analysis::SymbolCommandOutcome;
use crate::java_analysis::blake3_content_hash;
use crate::java_analysis::definition_workspace_fingerprint;
use crate::java_analysis::syntax::JavaSyntaxFile;
use std::collections::BTreeSet;
use std::fs;
use tempfile::TempDir;
use tempfile::tempdir;

fn parsed(path: &str, source_set: &str, source: &str) -> JavaSyntaxFile {
    JavaSyntaxFile::parse_text(path, source_set, source.to_owned())
        .expect("fixture Java source should parse")
}

fn index(mut files: Vec<JavaSyntaxFile>) -> JavaSymbolIndex {
    let referenced_platform_types = ["String", "Object", "StringBuilder"]
        .into_iter()
        .filter(|name| files.iter().any(|file| file.source.contains(name)))
        .collect::<Vec<_>>();
    let mut context = context(&[("scenario", &["scenario"])]);
    let mut visibility = BTreeSet::from([("scenario".to_owned(), "scenario".to_owned())]);
    if !referenced_platform_types.is_empty() {
        context.source_sets[0]
            .visible_source_sets
            .push("jdk:fixture".to_owned());
        context.source_sets.push(JavaSourceSetOutput {
            id: "jdk:fixture".to_owned(),
            visible_source_sets: vec!["jdk:fixture".to_owned()],
        });
        visibility.insert(("scenario".to_owned(), "jdk:fixture".to_owned()));
        visibility.insert(("jdk:fixture".to_owned(), "jdk:fixture".to_owned()));
        files.extend(referenced_platform_types.into_iter().map(|name| {
            parsed(
                &format!("jdk/java.base/java/lang/{name}.java"),
                "jdk:fixture",
                &format!("package java.lang; public class {name} {{}}"),
            )
        }));
    }
    JavaSymbolIndex::build_from_parsed(context, files, visibility)
}

#[test]
fn deeply_nested_java_bounds_index_walks_and_keeps_shallow_siblings() {
    let depth = super::super::MAX_AST_WALK_DEPTH * 2;
    let source = format!(
        "class Example {{ int shallow; void test() {{ shallow++; var value = {}1{}; {} class TooDeep {{ int deepField; }} shallow++; {} }} int tail; }}",
        "(".repeat(depth),
        ")".repeat(depth),
        "{".repeat(depth),
        "}".repeat(depth),
    );
    let file = parsed("Example.java", "scenario", &source);
    assert!(!file.tree.root_node().has_error());
    let index = index(vec![file]);
    assert!(
        index
            .definitions
            .iter()
            .any(|row| row.symbol.name == "tail")
    );
    assert!(
        index
            .definitions
            .iter()
            .all(|row| !matches!(row.symbol.name.as_str(), "TooDeep" | "deepField"))
    );
    assert_eq!(
        index
            .usages
            .iter()
            .filter(|row| row.target.name == "shallow" && row.kind == JavaUsageKind::FieldReference)
            .count(),
        1
    );
}

fn selector(terms: &[&str]) -> JavaSymbolSelector {
    JavaSymbolSelector::parse_terms(
        &terms
            .iter()
            .map(|term| (*term).to_owned())
            .collect::<Vec<_>>(),
    )
    .expect("selector should parse")
}

fn position_workspace(sources: &[(&str, &str)]) -> (TempDir, JavaSourceWorkspace) {
    let directory = tempdir().expect("temporary definition workspace");
    let root = directory.path().join("source");
    let mut files = Vec::new();
    for (relative, source) in sources {
        let absolute_path = root.join(relative);
        fs::create_dir_all(absolute_path.parent().expect("source parent"))
            .expect("source directory");
        fs::write(&absolute_path, source).expect("Java fixture");
        files.push(JavaSourceFile {
            absolute_path,
            root_id: "scenario".to_owned(),
            root_relative_path: (*relative).to_owned(),
            report_path: format!("source/{relative}"),
            source_set: "scenario".to_owned(),
            source_override: None,
        });
    }
    files.sort_by(|left, right| left.report_path.cmp(&right.report_path));
    (
        directory,
        JavaSourceWorkspace {
            context: context(&[("scenario", &["scenario"])]),
            root_authorities: vec![JavaSourceRootAuthority {
                root_id: "scenario".to_owned(),
                source_set: "scenario".to_owned(),
                canonical_absolute_path: root,
                report_root_path: "source".to_owned(),
            }],
            files,
            diagnostics: Vec::new(),
            classpath_entries: Vec::new(),
            jdk_sources: JdkSourceDomainState::Disabled,
        },
    )
}

fn position_request(
    workspace: &JavaSourceWorkspace,
    relative: &str,
    text: &str,
    line: u64,
    column: u64,
) -> DefinitionAtPositionRequest {
    let file = workspace
        .files
        .iter()
        .find(|file| file.root_id == "scenario" && file.root_relative_path == relative)
        .expect("fixture request file");
    position_request_for_file(workspace, file, text, line, column)
}

fn position_request_for_file(
    workspace: &JavaSourceWorkspace,
    file: &JavaSourceFile,
    text: &str,
    line: u64,
    column: u64,
) -> DefinitionAtPositionRequest {
    let workspace_fingerprint = definition_workspace_fingerprint(&workspace.context, None)
        .expect("fixture workspace fingerprint");
    DefinitionAtPositionRequest::new(
        17,
        2,
        DefinitionWorkspaceIdentityInput {
            branch: workspace.context.branch.clone(),
            classpath_mode: workspace.context.classpath_mode,
            source_roots: workspace.context.source_roots.clone(),
            classpath_fingerprint: workspace.context.classpath_fingerprint.clone(),
            dependency_index_identity: None,
            workspace_fingerprint,
            workspace_generation: 5,
        },
        DefinitionDocumentInput {
            address: format!("workspace://{}/{}", file.root_id, file.root_relative_path),
            root_id: file.root_id.clone(),
            root_relative_path: file.root_relative_path.clone(),
            report_path: file.report_path.clone(),
            source_set: file.source_set.clone(),
            text: text.to_owned(),
            content_hash: blake3_content_hash(text),
            disk_content_hash: None,
        },
        DefinitionTextPositionInput::from_line_column(text, line, column)
            .expect("fixture position"),
    )
}

#[test]
fn varargs_constructor_keeps_its_array_descriptor_and_resolves_every_type_glyph() {
    let widget = concat!(
        "package p;\n",
        "public class Widget {\n",
        "    public Widget(String key) {}\n",
        "    public Widget(String key, Object... args) {}\n",
        "}\n",
    );
    let use_source = concat!(
        "package q;\n",
        "import p.Widget;\n",
        "class Use {\n",
        "    Widget create(String key, Object[] args) {\n",
        "        return new Widget(key, args);\n",
        "    }\n",
        "}\n",
    );
    let symbol_index = index(vec![
        parsed("source/p/Widget.java", "scenario", widget),
        parsed("source/q/Use.java", "scenario", use_source),
    ]);
    let descriptors = symbol_index
        .definitions
        .iter()
        .filter(|definition| {
            definition.symbol.owner == "p.Widget"
                && definition.symbol.kind == JavaSymbolKind::Constructor
        })
        .map(|definition| definition.symbol.descriptor.as_deref())
        .collect::<Vec<_>>();
    assert_eq!(
        descriptors,
        [
            Some("(Ljava/lang/String;)V"),
            Some("(Ljava/lang/String;[Ljava/lang/Object;)V"),
        ]
    );

    let (_directory, workspace) = position_workspace(&[
        (
            "java/lang/Object.java",
            "package java.lang; public class Object {}\n",
        ),
        (
            "java/lang/String.java",
            "package java.lang; public class String {}\n",
        ),
        ("p/Widget.java", widget),
        ("q/Use.java", use_source),
    ]);
    for column in 20..=25 {
        let request = position_request(&workspace, "q/Use.java", use_source, 5, column);
        let result = analyze_definition_at_position(&workspace, &request, None)
            .expect("varargs constructor position analysis");
        assert_eq!(
            result.outcome,
            DefinitionAtPositionOutcome::Success,
            "column {column}: {:?}",
            result.diagnostics
        );
        assert_eq!(result.definitions.len(), 1, "column {column}");
        assert_eq!(
            result.definitions[0].symbol.descriptor.as_deref(),
            Some("(Ljava/lang/String;[Ljava/lang/Object;)V"),
            "column {column}"
        );
    }
}

#[test]
fn fully_qualified_static_receiver_resolves_owner_and_member_regions() {
    let compat = concat!(
        "package p;\n",
        "public class Compat {\n",
        "    public static boolean ready() { return true; }\n",
        "}\n",
    );
    let use_source = concat!(
        "package q;\n",
        "class Use {\n",
        "    boolean call() {\n",
        "        return p.Compat.ready();\n",
        "    }\n",
        "}\n",
    );
    let (_directory, workspace) =
        position_workspace(&[("p/Compat.java", compat), ("q/Use.java", use_source)]);

    for column in 16..=23 {
        let request = position_request(&workspace, "q/Use.java", use_source, 4, column);
        let result = analyze_definition_at_position(&workspace, &request, None)
            .expect("qualified owner position analysis");
        assert_eq!(result.outcome, DefinitionAtPositionOutcome::Success);
        assert_eq!(result.definitions[0].symbol.qualified_name, "p.Compat");
    }
    for column in 25..=29 {
        let request = position_request(&workspace, "q/Use.java", use_source, 4, column);
        let result = analyze_definition_at_position(&workspace, &request, None)
            .expect("qualified member position analysis");
        assert_eq!(result.outcome, DefinitionAtPositionOutcome::Success);
        assert_eq!(
            result.definitions[0].symbol.qualified_name,
            "p.Compat.ready()Z"
        );
    }
}

#[test]
fn value_root_wins_over_same_spelled_qualified_type_receiver() {
    let compat = concat!(
        "package p;\n",
        "public class Compat {\n",
        "    public static boolean ready() { return true; }\n",
        "}\n",
    );
    let use_source = concat!(
        "package q;\n",
        "class Holder { p.Compat Compat; }\n",
        "class Use {\n",
        "    Holder p;\n",
        "    boolean call() {\n",
        "        return p.Compat.ready();\n",
        "    }\n",
        "}\n",
    );
    let (_directory, workspace) =
        position_workspace(&[("p/Compat.java", compat), ("q/Use.java", use_source)]);
    let request = position_request(&workspace, "q/Use.java", use_source, 6, 18);
    let result = analyze_definition_at_position(&workspace, &request, None)
        .expect("value-root collision analysis");

    assert_eq!(result.outcome, DefinitionAtPositionOutcome::Success);
    assert_eq!(result.definitions.len(), 1);
    assert_eq!(result.definitions[0].symbol.kind, JavaSymbolKind::Field);
    assert_eq!(result.definitions[0].symbol.owner, "q.Holder");
    assert_eq!(result.definitions[0].symbol.name, "Compat");
}

#[test]
fn definition_at_position_uses_current_unicode_crlf_snapshot_and_import_resolution() {
    let (_directory, workspace) = position_workspace(&[
        ("p/Café.java", "package p; public class Café {}\r\n"),
        ("q/Use.java", "package q; class Use {}\r\n"),
    ]);
    let current = concat!(
        "package q;\r\n",
        "import p.Café;\r\n",
        "class Use {\r\n",
        "    Café field;\r\n",
        "}\r\n",
    );
    let request = position_request(&workspace, "q/Use.java", current, 4, 6);
    let result =
        analyze_definition_at_position(&workspace, &request, None).expect("position analysis");

    assert_eq!(result.outcome, DefinitionAtPositionOutcome::Success);
    assert_eq!(result.symbols[0].qualified_name, "p.Café");
    assert_eq!(
        result.definitions[0].identifier_span.report_path,
        "source/p/Café.java"
    );
    assert_eq!(result.position.byte_offset, 47);
}

#[test]
fn definition_at_position_resolves_fields_and_methods_from_usage_collector() {
    let use_source = concat!(
        "package q;\n",
        "import p.A;\n",
        "class Use {\n",
        "    void use(A target) {\n",
        "        int copy = target.value;\n",
        "        target.run(1);\n",
        "    }\n",
        "}\n",
    );
    let (_directory, workspace) = position_workspace(&[
        (
            "p/A.java",
            "package p; public class A { public int value; public void run(int input) {} }\n",
        ),
        ("q/Use.java", use_source),
    ]);

    let field = analyze_definition_at_position(
        &workspace,
        &position_request(&workspace, "q/Use.java", use_source, 5, 28),
        None,
    )
    .expect("field definition");
    assert_eq!(field.outcome, DefinitionAtPositionOutcome::Success);
    assert_eq!(field.symbols[0].canonical_selector(), "p.A value");

    let method = analyze_definition_at_position(
        &workspace,
        &position_request(&workspace, "q/Use.java", use_source, 6, 17),
        None,
    )
    .expect("method definition");
    assert_eq!(method.outcome, DefinitionAtPositionOutcome::Success);
    assert_eq!(method.symbols[0].canonical_selector(), "p.A run(I)V");
}

#[test]
fn definition_at_position_resolves_parameters_and_block_local_variables() {
    let source = concat!(
        "package q;\n",
        "class Use {\n",
        "    void run(String input) {\n",
        "        String fromParameter = input;\n",
        "        {\n",
        "            String value = fromParameter;\n",
        "            String first = value;\n",
        "        }\n",
        "        {\n",
        "            String value = fromParameter;\n",
        "            String second = value;\n",
        "        }\n",
        "    }\n",
        "}\n",
    );
    let (_directory, workspace) = position_workspace(&[("q/Use.java", source)]);

    let parameter = analyze_definition_at_position(
        &workspace,
        &position_request(&workspace, "q/Use.java", source, 4, 32),
        None,
    )
    .expect("parameter definition");
    assert_eq!(parameter.outcome, DefinitionAtPositionOutcome::Success);
    assert_eq!(parameter.symbols[0].kind, JavaSymbolKind::Parameter);
    assert_eq!(parameter.definitions[0].identifier_span.start_line, 3);

    let first_block = analyze_definition_at_position(
        &workspace,
        &position_request(&workspace, "q/Use.java", source, 7, 28),
        None,
    )
    .expect("first block local definition");
    assert_eq!(first_block.outcome, DefinitionAtPositionOutcome::Success);
    assert_eq!(first_block.symbols[0].kind, JavaSymbolKind::LocalVariable);
    assert_eq!(first_block.definitions[0].identifier_span.start_line, 6);

    let second_block = analyze_definition_at_position(
        &workspace,
        &position_request(&workspace, "q/Use.java", source, 11, 29),
        None,
    )
    .expect("second block local definition");
    assert_eq!(second_block.outcome, DefinitionAtPositionOutcome::Success);
    assert_eq!(second_block.symbols[0].kind, JavaSymbolKind::LocalVariable);
    assert_eq!(second_block.definitions[0].identifier_span.start_line, 10);
    assert_ne!(first_block.symbols, second_block.symbols);
}

#[test]
fn definition_at_position_uses_exact_annotation_and_import_subject_spans() {
    let source = concat!(
        "package q;\n",
        "import p.A;\n",
        "import p.Marker;\n",
        "import static p.Tools.VALUE;\n",
        "import static p.Tools.run;\n",
        "@Marker\n",
        "class Use { A value = new A(); int number = VALUE; void call() { run(); } }\n",
    );
    let (_directory, workspace) = position_workspace(&[
        ("p/A.java", "package p; public class A {}\n"),
        ("p/Marker.java", "package p; public @interface Marker {}\n"),
        (
            "p/Tools.java",
            "package p; public class Tools { public static int VALUE; public static void run() {} }\n",
        ),
        ("q/Use.java", source),
    ]);
    let column = |line_number: usize, needle: &str| {
        let line = source.lines().nth(line_number - 1).expect("fixture line");
        u64::try_from(line.find(needle).expect("fixture needle") + 1).expect("column fits u64")
    };

    let imported_type = analyze_definition_at_position(
        &workspace,
        &position_request(&workspace, "q/Use.java", source, 2, column(2, "A")),
        None,
    )
    .expect("direct import definition");
    assert_eq!(imported_type.outcome, DefinitionAtPositionOutcome::Success);
    assert_eq!(imported_type.symbols[0].canonical_selector(), "p.A");

    let static_owner = analyze_definition_at_position(
        &workspace,
        &position_request(&workspace, "q/Use.java", source, 4, column(4, "Tools")),
        None,
    )
    .expect("static import owner definition");
    assert_eq!(static_owner.outcome, DefinitionAtPositionOutcome::Success);
    assert_eq!(static_owner.symbols[0].canonical_selector(), "p.Tools");

    let static_field = analyze_definition_at_position(
        &workspace,
        &position_request(&workspace, "q/Use.java", source, 4, column(4, "VALUE")),
        None,
    )
    .expect("static imported field definition");
    assert_eq!(static_field.outcome, DefinitionAtPositionOutcome::Success);
    assert_eq!(
        static_field.symbols[0].canonical_selector(),
        "p.Tools VALUE"
    );

    let static_method = analyze_definition_at_position(
        &workspace,
        &position_request(&workspace, "q/Use.java", source, 5, column(5, "run")),
        None,
    )
    .expect("static imported method definition");
    assert_eq!(static_method.outcome, DefinitionAtPositionOutcome::Success);
    assert_eq!(
        static_method.symbols[0].canonical_selector(),
        "p.Tools run()V"
    );

    let annotation = analyze_definition_at_position(
        &workspace,
        &position_request(&workspace, "q/Use.java", source, 6, column(6, "Marker")),
        None,
    )
    .expect("annotation definition");
    assert_eq!(annotation.outcome, DefinitionAtPositionOutcome::Success);
    assert_eq!(annotation.symbols[0].canonical_selector(), "p.Marker");
}

#[test]
fn definition_at_position_resolves_wildcard_imported_type_receiver() {
    let use_source = concat!(
        "package q;\n",
        "import p.*;\n",
        "class Use { void call() { Target.run(); } }\n",
    );
    let (_directory, workspace) = position_workspace(&[
        (
            "p/Target.java",
            "package p; public class Target { public static void run() {} }\n",
        ),
        ("q/Use.java", use_source),
    ]);
    let line = use_source.lines().nth(2).expect("usage line");
    let column =
        u64::try_from(line.find("Target").expect("receiver") + 2).expect("receiver column");

    let result = analyze_definition_at_position(
        &workspace,
        &position_request(&workspace, "q/Use.java", use_source, 3, column),
        None,
    )
    .expect("wildcard receiver definition");

    assert_eq!(result.outcome, DefinitionAtPositionOutcome::Success);
    assert_eq!(result.symbols[0].canonical_selector(), "p.Target");
    assert_eq!(
        result.definitions[0].identifier_span.report_path,
        "source/p/Target.java"
    );
}

#[test]
fn definition_at_position_does_not_guess_bare_tokens_in_strings() {
    let source = concat!(
        "package q;\n",
        "class Use {\n",
        "    String text = \"A.value\";\n",
        "}\n",
    );
    let (_directory, workspace) = position_workspace(&[("q/Use.java", source)]);
    let result = analyze_definition_at_position(
        &workspace,
        &position_request(&workspace, "q/Use.java", source, 3, 21),
        None,
    )
    .expect("no-symbol analysis");

    assert_eq!(result.outcome, DefinitionAtPositionOutcome::NoSymbol);
    assert_eq!(result.symbols.len(), 0);
    assert_eq!(result.definitions.len(), 0);
}

#[test]
fn definition_at_position_resolves_nested_types_and_matches_exact_definition() {
    let use_source = concat!(
        "package q;\n",
        "import p.Outer;\n",
        "class Use { Outer.Inner value; }\n",
    );
    let (_directory, workspace) = position_workspace(&[
        (
            "p/Outer.java",
            "package p; public class Outer { public static class Inner {} }\n",
        ),
        ("q/Use.java", use_source),
    ]);
    let result = analyze_definition_at_position(
        &workspace,
        &position_request(&workspace, "q/Use.java", use_source, 3, 21),
        None,
    )
    .expect("nested definition");
    let exact = JavaSymbolIndex::build(&workspace)
        .expect("exact index")
        .definition(&selector(&["p.Outer$Inner"]));

    assert_eq!(result.outcome, DefinitionAtPositionOutcome::Success);
    assert_eq!(result.symbols, vec![exact.definitions[0].symbol.clone()]);
    assert_eq!(
        result.definitions[0].identifier_span.report_path,
        exact.definitions[0].identifier_span.path
    );
}

#[test]
fn definition_at_position_treats_comments_and_whitespace_as_no_symbol() {
    let source = concat!(
        "package q;\n",
        "class Use {\n",
        "    // A value is only commentary\n",
        "    String value;\n",
        "}\n",
    );
    let (_directory, workspace) = position_workspace(&[("q/Use.java", source)]);
    for (line, column) in [(3, 8), (4, 11)] {
        let result = analyze_definition_at_position(
            &workspace,
            &position_request(&workspace, "q/Use.java", source, line, column),
            None,
        )
        .expect("no-symbol location");
        assert_eq!(result.outcome, DefinitionAtPositionOutcome::NoSymbol);
        assert_eq!(result.symbols.len(), 0);
    }
}

#[test]
fn definition_at_position_returns_typed_invalid_position() {
    let source = "package p; class A {}\n";
    let (_directory, workspace) = position_workspace(&[("p/A.java", source)]);
    let mut request = position_request(&workspace, "p/A.java", source, 1, 18);
    request.position.byte_offset += 1;

    let result =
        analyze_definition_at_position(&workspace, &request, None).expect("typed invalid request");
    assert_eq!(result.outcome, DefinitionAtPositionOutcome::InvalidRequest);
    assert!(result.diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "java.definition-position-invalid-request"
            && diagnostic.message.contains("byte")
    }));
}

#[test]
fn definition_at_position_obeys_directed_source_set_visibility() {
    let directory = tempdir().expect("source-set definition workspace");
    let main_root = directory.path().join("source-main");
    let test_root = directory.path().join("source-test");
    fs::create_dir_all(main_root.join("main")).expect("main source directory");
    fs::create_dir_all(test_root.join("hidden")).expect("test source directory");
    let main_source = "package main; import hidden.Hidden; class Consumer { Hidden value; }\n";
    let hidden_source = "package hidden; public class Hidden {}\n";
    fs::write(main_root.join("main/Consumer.java"), main_source).expect("main source");
    fs::write(test_root.join("hidden/Hidden.java"), hidden_source).expect("test source");
    let mut analysis_context = context(&[("main", &["main"]), ("test", &["test", "main"])]);
    analysis_context.source_roots = vec![
        JavaSourceRootOutput {
            id: "main-root".to_owned(),
            source_set: "main".to_owned(),
            path: "source-main".to_owned(),
            kind: JavaSourceRootKind::Custom,
            exists: true,
        },
        JavaSourceRootOutput {
            id: "test-root".to_owned(),
            source_set: "test".to_owned(),
            path: "source-test".to_owned(),
            kind: JavaSourceRootKind::Custom,
            exists: true,
        },
    ];
    let workspace = JavaSourceWorkspace {
        context: analysis_context,
        root_authorities: Vec::new(),
        files: vec![
            JavaSourceFile {
                absolute_path: main_root.join("main/Consumer.java"),
                root_id: "main-root".to_owned(),
                root_relative_path: "main/Consumer.java".to_owned(),
                report_path: "source-main/main/Consumer.java".to_owned(),
                source_set: "main".to_owned(),
                source_override: None,
            },
            JavaSourceFile {
                absolute_path: test_root.join("hidden/Hidden.java"),
                root_id: "test-root".to_owned(),
                root_relative_path: "hidden/Hidden.java".to_owned(),
                report_path: "source-test/hidden/Hidden.java".to_owned(),
                source_set: "test".to_owned(),
                source_override: None,
            },
        ],
        diagnostics: Vec::new(),
        classpath_entries: Vec::new(),
        jdk_sources: JdkSourceDomainState::Disabled,
    };
    let request = position_request_for_file(&workspace, &workspace.files[0], main_source, 1, 55);
    let result = analyze_definition_at_position(&workspace, &request, None)
        .expect("inaccessible source-set query");

    assert_eq!(result.outcome, DefinitionAtPositionOutcome::NoSymbol);
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diagnostic| { diagnostic.code == "java.inaccessible-source-set-reference" })
    );
}

#[test]
fn definition_at_position_rejects_non_workspace_document_identity() {
    let source = "package p; class A {}\n";
    let (_directory, workspace) = position_workspace(&[("p/A.java", source)]);
    let mut request = position_request(&workspace, "p/A.java", source, 1, 18);
    request.document.root_id = "other-root".to_owned();
    let result =
        analyze_definition_at_position(&workspace, &request, None).expect("typed invalid request");

    assert_eq!(result.outcome, DefinitionAtPositionOutcome::InvalidRequest);
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diagnostic| { diagnostic.code == "java.definition-position-invalid-request" })
    );
}

#[test]
fn cached_dependency_types_resolve_live_source_imports_without_reparsing_dependencies() {
    let dependency = dependency_type("net.minecraft.client.gui.components.MultiLineEditBox");
    let index = JavaSymbolIndex::build_from_parsed_mode(
        context(&[("main", &["main"])]),
        vec![parsed(
            "source/main/Editor.java",
            "main",
            r"
                    package example;
                    import net.minecraft.client.gui.components.MultiLineEditBox;
                    class Editor { MultiLineEditBox value; }
                ",
        )],
        BTreeSet::from([
            ("main".to_owned(), "main".to_owned()),
            ("main".to_owned(), "dependency:minecraft:main".to_owned()),
        ]),
        true,
        Some(&dependency),
        None,
        None,
    );

    let report = index.usages(&selector(&[
        "net.minecraft.client.gui.components.MultiLineEditBox",
    ]));
    assert_eq!(report.outcome, SymbolCommandOutcome::Success);
    assert!(report.usages.iter().any(|usage| {
        usage.kind == JavaUsageKind::Import && usage.span.path.ends_with("Editor.java")
    }));
    assert!(report.usages.iter().any(|usage| {
        usage.kind == JavaUsageKind::TypeReference && usage.span.path.ends_with("Editor.java")
    }));
}

#[test]
fn resolution_only_dependencies_resolve_usages_without_becoming_report_definitions() {
    let qualified_name = "net.minecraft.client.gui.components.MultiLineEditBox";
    let resolution = vec![JavaDependencyResolutionDefinition {
        symbol: JavaSymbolIdentityOutput {
            kind: JavaSymbolKind::Class,
            owner: "net.minecraft.client.gui.components".to_owned(),
            name: "MultiLineEditBox".to_owned(),
            descriptor: None,
            qualified_name: qualified_name.to_owned(),
        },
        source_set: "dependency:minecraft:main".to_owned(),
    }];
    let index = JavaSymbolIndex::build_from_parsed_mode(
        context(&[("main", &["main"])]),
        vec![parsed(
            "source/main/Editor.java",
            "main",
            r"
                    package example;
                    import net.minecraft.client.gui.components.MultiLineEditBox;
                    class Editor { MultiLineEditBox value; }
                ",
        )],
        BTreeSet::from([
            ("main".to_owned(), "main".to_owned()),
            ("main".to_owned(), "dependency:minecraft:main".to_owned()),
        ]),
        true,
        None,
        Some(&resolution),
        None,
    );

    let body = index.dependency_body(&[]);
    assert!(
        body.definitions
            .iter()
            .all(|definition| definition.symbol.qualified_name != qualified_name)
    );
    assert!(body.usages.iter().any(|usage| {
        usage.target == resolution[0].symbol
            && usage.kind == JavaUsageKind::Import
            && usage.span.path.ends_with("Editor.java")
    }));
    assert!(body.usages.iter().any(|usage| {
        usage.target == resolution[0].symbol
            && usage.kind == JavaUsageKind::TypeReference
            && usage.span.path.ends_with("Editor.java")
    }));
}

#[test]
fn live_declaration_takes_precedence_over_same_dependency_identity() {
    let dependency = dependency_type("example.Shared");
    let index = JavaSymbolIndex::build_from_parsed_mode(
        context(&[("main", &["main"])]),
        vec![parsed(
            "source/main/example/Shared.java",
            "main",
            "package example; public class Shared {}",
        )],
        BTreeSet::from([
            ("main".to_owned(), "main".to_owned()),
            ("main".to_owned(), "dependency:minecraft:main".to_owned()),
        ]),
        true,
        Some(&dependency),
        None,
        None,
    );

    let report = index.definition(&selector(&["example.Shared"]));
    assert_eq!(report.outcome, SymbolCommandOutcome::Success);
    assert_eq!(report.definitions.len(), 1);
    assert_eq!(
        report.definitions[0].identifier_span.path,
        "source/main/example/Shared.java"
    );
}

#[test]
fn unqualified_selectors_resolve_unique_types_and_member_owners() {
    let index = index(vec![parsed(
        "source/example/DiskItem.java",
        "scenario",
        "package example; public class DiskItem { int color; void open() {} }",
    )]);

    let type_report = index.definition(&selector(&["DiskItem"]));
    assert_eq!(type_report.outcome, SymbolCommandOutcome::Success);
    assert_eq!(
        type_report.definitions[0].symbol.qualified_name,
        "example.DiskItem"
    );

    let field_report = index.definition(&selector(&["DiskItem", "color"]));
    assert_eq!(field_report.outcome, SymbolCommandOutcome::Success);
    assert_eq!(field_report.definitions[0].symbol.owner, "example.DiskItem");

    let method_report = index.definition(&selector(&["DiskItem", "open()V"]));
    assert_eq!(method_report.outcome, SymbolCommandOutcome::Success);
    assert_eq!(
        method_report.definitions[0].symbol.owner,
        "example.DiskItem"
    );
}

#[test]
fn unqualified_selectors_report_ambiguity_but_exact_owners_take_precedence() {
    let index = index(vec![
        parsed(
            "source/example/DiskItem.java",
            "scenario",
            "package example; public class DiskItem {}",
        ),
        parsed(
            "source/other/DiskItem.java",
            "scenario",
            "package other; public class DiskItem {}",
        ),
        parsed(
            "source/prefix/example/DiskItem.java",
            "scenario",
            "package prefix.example; public class DiskItem {}",
        ),
    ]);

    let short_report = index.definition(&selector(&["DiskItem"]));
    assert_eq!(short_report.outcome, SymbolCommandOutcome::Ambiguous);
    assert_eq!(short_report.definitions.len(), 3);

    let exact_report = index.definition(&selector(&["example.DiskItem"]));
    assert_eq!(exact_report.outcome, SymbolCommandOutcome::Success);
    assert_eq!(exact_report.definitions.len(), 1);
    assert_eq!(
        exact_report.definitions[0].symbol.qualified_name,
        "example.DiskItem"
    );
}

#[test]
fn symbol_list_orders_by_canonical_selector_and_preserves_overloads() {
    let index = index(vec![
        parsed(
            "source/example/Z.java",
            "scenario",
            "package example; class Z { void run(String value) {} void run() {} }",
        ),
        parsed(
            "source/example/A.java",
            "scenario",
            "package example; class A { int field; }",
        ),
    ]);
    let report = index.list(&JavaSymbolGlob::default());
    let selectors = report
        .definitions
        .iter()
        .map(|definition| definition.symbol.canonical_selector())
        .collect::<Vec<_>>();
    let mut expected = selectors.clone();
    expected.sort();
    assert_eq!(selectors, expected);
    assert!(selectors.contains(&"example.A field".to_owned()));
    assert!(selectors.contains(&"example.Z run()V".to_owned()));
    assert!(selectors.contains(&"example.Z run(Ljava/lang/String;)V".to_owned()));
}

#[test]
fn java_symbol_index_resolves_imported_types_fields_overloads_and_method_references() {
    let index = index(vec![
        parsed(
            "source/p/A.java",
            "scenario",
            r"
                    package p;
                    public class A {
                        public int value;
                        public void run(int value) {}
                        public void run(String value) {}
                        public void ping() {}
                    }
                ",
        ),
        parsed(
            "source/q/B.java",
            "scenario",
            r#"
                    package q;
                    import p.A;
                    class B {
                        A field;
                        void use(A target) {
                            int copy = target.value;
                            target.run(1);
                            Runnable callback = target::ping;
                            String text = "target.run(1) and target.value";
                            // target.run(1);
                        }
                    }
                "#,
        ),
    ]);

    let type_usages = index.usages(&selector(&["p.A"]));
    assert_eq!(type_usages.outcome, SymbolCommandOutcome::Success);
    assert!(type_usages.usages.iter().any(|usage| {
        usage.kind == JavaUsageKind::Import && usage.span.path.ends_with("q/B.java")
    }));
    assert!(type_usages.usages.iter().any(|usage| {
        usage.kind == JavaUsageKind::TypeReference && usage.span.path.ends_with("q/B.java")
    }));

    let field_usages = index.usages(&selector(&["p.A", "value"]));
    assert!(field_usages.usages.iter().any(|usage| {
        usage.kind == JavaUsageKind::FieldReference && usage.span.path.ends_with("q/B.java")
    }));

    let int_run = index.usages(&selector(&["p.A", "run(I)V"]));
    assert!(
        int_run
            .usages
            .iter()
            .any(|usage| usage.kind == JavaUsageKind::Invocation)
    );
    let string_run = index.usages(&selector(&["p.A", "run(Ljava/lang/String;)V"]));
    assert!(
        !string_run
            .usages
            .iter()
            .any(|usage| usage.kind == JavaUsageKind::Invocation)
    );

    let ping = index.usages(&selector(&["p.A", "ping()V"]));
    assert!(
        ping.usages
            .iter()
            .any(|usage| usage.kind == JavaUsageKind::MethodReference)
    );
}

#[test]
fn java_symbol_index_excludes_same_spelled_unrelated_symbols_comments_and_strings() {
    let index = index(vec![
        parsed(
            "source/p/A.java",
            "scenario",
            "package p; public class A { public int value; }",
        ),
        parsed(
            "source/r/A.java",
            "scenario",
            "package r; public class A { public int value; }",
        ),
        parsed(
            "source/q/Use.java",
            "scenario",
            r#"
                    package q;
                    import p.A;
                    class Use {
                        void use(A target) {
                            int copy = target.value;
                            String text = "r.A value";
                            // r.A.value
                        }
                    }
                "#,
        ),
    ]);

    let p_field = index.usages(&selector(&["p.A", "value"]));
    let r_field = index.usages(&selector(&["r.A", "value"]));
    assert_eq!(
        p_field
            .usages
            .iter()
            .filter(|usage| usage.kind == JavaUsageKind::FieldReference)
            .count(),
        1
    );
    assert_eq!(
        r_field
            .usages
            .iter()
            .filter(|usage| usage.kind == JavaUsageKind::FieldReference)
            .count(),
        0
    );
}

#[test]
fn java_symbol_index_uses_dollar_qualified_nested_type_identity() {
    let index = index(vec![parsed(
        "source/p/Outer.java",
        "scenario",
        "package p; class Outer { static class Inner { void run() {} } Inner value; }",
    )]);
    let definition = index.definition(&selector(&["p.Outer$Inner"]));
    assert_eq!(definition.outcome, SymbolCommandOutcome::Success);
    assert_eq!(definition.definitions[0].symbol.owner, "p.Outer");
    assert_eq!(definition.definitions[0].symbol.name, "Inner");
    assert_eq!(
        index
            .definition(&selector(&["p.Outer$Inner", "run()V"]))
            .outcome,
        SymbolCommandOutcome::Success
    );
}

#[test]
fn java_symbol_index_reports_inaccessible_source_set_edges() {
    let index = JavaSymbolIndex::build_from_parsed(
        context(&[("main", &["main"]), ("test", &["test", "main"])]),
        vec![
            parsed(
                "source/main/Consumer.java",
                "main",
                "package main; import hidden.Hidden; class Consumer { Hidden value; }",
            ),
            parsed(
                "source/test/Hidden.java",
                "test",
                "package hidden; public class Hidden {}",
            ),
        ],
        BTreeSet::from([
            ("main".to_owned(), "main".to_owned()),
            ("test".to_owned(), "test".to_owned()),
            ("test".to_owned(), "main".to_owned()),
        ]),
    );

    let usages = index.usages(&selector(&["hidden.Hidden"]));
    assert!(!usages.usages.iter().any(|usage| {
        usage.kind == JavaUsageKind::TypeReference
            && usage.span.path.ends_with("main/Consumer.java")
    }));
    assert!(usages.diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "java.inaccessible-source-set-reference"
            && diagnostic
                .span
                .as_ref()
                .is_some_and(|span| span.path.ends_with("main/Consumer.java"))
    }));
}

#[test]
fn java_symbol_index_outputs_are_deterministic_for_reordered_inputs() {
    let first = index(vec![
        parsed("source/p/A.java", "scenario", "package p; class A {}"),
        parsed(
            "source/p/B.java",
            "scenario",
            "package p; class B { A value; }",
        ),
    ]);
    let second = index(vec![
        parsed(
            "source/p/B.java",
            "scenario",
            "package p; class B { A value; }",
        ),
        parsed("source/p/A.java", "scenario", "package p; class A {}"),
    ]);
    let selector = selector(&["p.A"]);
    assert_eq!(
        first.context.index_fingerprint,
        second.context.index_fingerprint
    );
    assert_eq!(first.definition(&selector), second.definition(&selector));
    assert_eq!(first.usages(&selector), second.usages(&selector));
}

#[test]
fn java_symbol_index_reports_only_selector_relevant_workspace_diagnostics() {
    let index = index(vec![
        parsed("source/p/A.java", "scenario", "package p; class A {}"),
        parsed(
            "source/q/Unrelated.java",
            "scenario",
            "package q; class Unrelated { Missing value; }",
        ),
    ]);

    let a = index.definition(&selector(&["p.A"]));
    assert!(!a.diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "java.unresolved-type" && diagnostic.message.contains("Missing")
    }));
    assert!(a.diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "java.unrelated-workspace-diagnostics-suppressed"
    }));

    let missing = index.definition(&selector(&["q.Missing"]));
    assert!(missing.diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "java.unresolved-type" && diagnostic.message.contains("Missing")
    }));
}

#[test]
fn symbol_list_reports_only_diagnostics_from_matched_files() {
    let index = index(vec![
        parsed(
            "source/p/Match.java",
            "scenario",
            "package p; class Match { MissingOne value; }",
        ),
        parsed(
            "source/q/Unrelated.java",
            "scenario",
            "package q; class Unrelated { MissingTwo value; }",
        ),
    ]);

    let report = index.list(&JavaSymbolGlob::new(Some("p.Match*".to_owned())));
    assert!(
        report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("MissingOne"))
    );
    assert!(
        report
            .diagnostics
            .iter()
            .all(|diagnostic| !diagnostic.message.contains("MissingTwo"))
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|diagnostic| { diagnostic.code == "java.unrelated-list-diagnostics-suppressed" })
    );
}

#[test]
fn java_symbol_index_preserves_all_located_parse_gaps_for_usage_queries() {
    let index = index(vec![
        parsed("source/p/A.java", "scenario", "package p; class A {}"),
        parsed(
            "source/q/Broken.java",
            "scenario",
            "package q; class Broken { void run( {",
        ),
    ]);

    let report = index.usages(&selector(&["p.A"]));
    assert!(report.diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "java.parse-gap"
            && diagnostic
                .span
                .as_ref()
                .is_some_and(|span| span.path.ends_with("q/Broken.java"))
    }));
}

#[test]
fn java_symbol_index_reports_conflicting_direct_imports_as_ambiguous() {
    let index = index(vec![
        parsed(
            "source/p/A.java",
            "scenario",
            "package p; public class A {}",
        ),
        parsed(
            "source/q/A.java",
            "scenario",
            "package q; public class A {}",
        ),
        parsed(
            "source/r/Consumer.java",
            "scenario",
            "package r; import p.A; import q.A; class Consumer { A value; }",
        ),
    ]);

    assert!(index.diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "java.ambiguous-type" && diagnostic.message.contains("field type `A`")
    }));
    for owner in ["p.A", "q.A"] {
        let report = index.usages(&selector(&[owner]));
        assert!(report.usages.iter().any(|usage| {
            usage.kind == JavaUsageKind::TypeReference
                && usage.span.path.ends_with("r/Consumer.java")
                && usage.confidence == ResolutionConfidence::PartiallyResolved
        }));
    }
}

#[test]
fn java_symbol_index_applies_current_package_before_on_demand_imports() {
    let index = index(vec![
        parsed(
            "source/p/String.java",
            "scenario",
            "package p; public class String {}",
        ),
        parsed(
            "source/p/Use.java",
            "scenario",
            "package p; class Use { String value; }",
        ),
    ]);

    let report = index.definition(&selector(&["p.Use", "value"]));
    assert_eq!(report.outcome, SymbolCommandOutcome::Success);
    assert_eq!(
        report.definitions[0].confidence,
        ResolutionConfidence::Resolved
    );
    assert!(index.diagnostics.iter().all(|diagnostic| {
        diagnostic.code != "java.ambiguous-type"
            || !diagnostic.message.contains("field type `String`")
    }));
}

#[test]
fn java_symbol_index_treats_java_lang_and_wildcards_as_one_on_demand_tier() {
    let index = index(vec![
        parsed(
            "source/p/String.java",
            "scenario",
            "package p; public class String {}",
        ),
        parsed(
            "source/q/Use.java",
            "scenario",
            "package q; import p.*; class Use { String value; }",
        ),
    ]);

    assert!(index.diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "java.ambiguous-type"
            && diagnostic.message.contains("field type `String`")
    }));
}

#[test]
fn java_symbol_index_distinguishes_scalar_and_array_invocation_overloads() {
    let index = index(vec![parsed(
        "source/p/A.java",
        "scenario",
        r"
                package p;
                class A {
                    void run(String value) {}
                    void run(String[] values) {}
                    void use(String[] values) {
                        run(values);
                        run(new String[1]);
                    }
                }
            ",
    )]);

    let scalar = index.usages(&selector(&["p.A", "run(Ljava/lang/String;)V"]));
    let array = index.usages(&selector(&["p.A", "run([Ljava/lang/String;)V"]));
    assert_eq!(scalar.outcome, SymbolCommandOutcome::Success);
    assert_eq!(array.outcome, SymbolCommandOutcome::Success);
    assert_eq!(
        scalar
            .usages
            .iter()
            .filter(|usage| usage.kind == JavaUsageKind::Invocation)
            .count(),
        0
    );
    assert_eq!(
        array
            .usages
            .iter()
            .filter(|usage| usage.kind == JavaUsageKind::Invocation)
            .count(),
        2
    );
}

#[test]
fn java_symbol_index_does_not_guess_external_types_in_any_classpath_mode() {
    let source = || {
        parsed(
            "source/example/Consumer.java",
            "scenario",
            "package example; import java.fake.Missing; class Consumer { Missing value; }",
        )
    };
    let visibility = || BTreeSet::from([("scenario".to_owned(), "scenario".to_owned())]);
    for mode in [JavaClasspathMode::Isolated, JavaClasspathMode::Branch] {
        let mut mode_context = context(&[("scenario", &["scenario"])]);
        mode_context.classpath_mode = mode;
        let index = JavaSymbolIndex::build_from_parsed(mode_context, vec![source()], visibility());
        let report = index.definition(&selector(&["java.fake.Missing"]));
        assert_eq!(report.outcome, SymbolCommandOutcome::NoMatch);
        assert!(report.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == "java.unresolved-type"
                && diagnostic.message.contains("java.fake.Missing")
        }));
    }
}
