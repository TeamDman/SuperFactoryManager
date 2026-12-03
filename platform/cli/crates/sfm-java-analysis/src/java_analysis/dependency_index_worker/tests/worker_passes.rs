use super::super::super::JavaSymbolKind;
use super::super::super::JdkSourceDomainState;
use super::super::super::ResolutionConfidence;
use super::super::worker_entrypoint::run_worker_request;
use super::super::worker_pass::WorkerPass;
use super::super::worker_request::WORKER_SCHEMA;
use super::super::worker_request::WorkerRequest;
use super::super::worker_source_file::WorkerSourceFile;
use super::fixtures::context;
use super::fixtures::read_body;
use super::fixtures::write_resolution_body;
use crate::java_analysis::JavaSourceSetOutput;
use std::fs;
use std::path::Path;

#[test]
fn private_worker_writes_only_requested_local_pass_records() {
    let temporary = tempfile::tempdir().expect("temporary worker directory");
    let source = temporary.path().join("A.java");
    let output = temporary.path().join("output.json");
    fs::write(
        &source,
        "package example; public class A { public int value; public void run() {} }",
    )
    .expect("write Java source");
    run_worker_request(WorkerRequest {
        schema: WORKER_SCHEMA.to_owned(),
        pass: WorkerPass::Types,
        context: context(),
        files: vec![WorkerSourceFile {
            path: source.display().to_string(),
            report_path: "dependency/example/A.java".to_owned(),
            source_set: "dependency:example".to_owned(),
        }],
        jdk_context_path: None,
        resolution_body_path: None,
        output_path: output.display().to_string(),
    })
    .expect("worker pass");

    let body = read_body(output).expect("typed worker output");
    assert_eq!(body.definitions.len(), 1);
    assert_eq!(body.definitions[0].symbol.qualified_name, "example.A");
    assert_eq!(body.usages.len(), 0);
    assert!(
        body.definitions
            .iter()
            .all(|definition| { definition.identifier_span.path == "dependency/example/A.java" })
    );
}

#[test]
fn cross_shard_type_pass_does_not_leak_transient_member_resolution_diagnostics() {
    let temporary = tempfile::tempdir().expect("temporary worker directory");
    let helper_source = temporary.path().join("SFMGameTestHelper.java");
    let test_source = temporary
        .path()
        .join("MoveWithoutTagConjunctionGameTest.java");
    let helper_output = temporary.path().join("helper-types.ndjson");
    let test_types_output = temporary.path().join("test-types.ndjson");
    let test_members_output = temporary.path().join("test-members.ndjson");
    let types_path = temporary.path().join("types.tsv");
    fs::write(
        &helper_source,
        "package ca.teamdman.sfm.gametest; public class SFMGameTestHelper {}",
    )
    .expect("write helper source");
    fs::write(
        &test_source,
        concat!(
            "package ca.teamdman.sfm.gametest.tests.migrated; ",
            "import ca.teamdman.sfm.gametest.SFMGameTestHelper; ",
            "public class MoveWithoutTagConjunctionGameTest { ",
            "public void run(SFMGameTestHelper helper) {} ",
            "}",
        ),
    )
    .expect("write test source");
    let worker_file = |path: &Path, report_path: &str| WorkerSourceFile {
        path: path.display().to_string(),
        report_path: report_path.to_owned(),
        source_set: "gametest".to_owned(),
    };

    run_worker_request(WorkerRequest {
        schema: WORKER_SCHEMA.to_owned(),
        pass: WorkerPass::Types,
        context: context(),
        files: vec![worker_file(
            &helper_source,
            "platform/minecraft/src/gametest/java/ca/teamdman/sfm/gametest/SFMGameTestHelper.java",
        )],
        jdk_context_path: None,
        resolution_body_path: None,
        output_path: helper_output.display().to_string(),
    })
    .expect("helper type shard");
    run_worker_request(WorkerRequest {
        schema: WORKER_SCHEMA.to_owned(),
        pass: WorkerPass::Types,
        context: context(),
        files: vec![worker_file(
            &test_source,
            "platform/minecraft/src/gametest/java/ca/teamdman/sfm/gametest/tests/migrated/MoveWithoutTagConjunctionGameTest.java",
        )],
        jdk_context_path: None,
        resolution_body_path: None,
        output_path: test_types_output.display().to_string(),
    })
    .expect("test type shard");

    let helper_types = read_body(&helper_output).expect("read helper type shard");
    let test_types = read_body(&test_types_output).expect("read test type shard");
    assert!(
        test_types
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "java.unresolved-type"),
        "the type-only pass must not publish member-resolution diagnostics: {:#?}",
        test_types.diagnostics
    );

    let mut type_definitions = helper_types.definitions;
    type_definitions.extend(test_types.definitions);
    write_resolution_body(&types_path, &type_definitions).expect("write combined type index");
    run_worker_request(WorkerRequest {
        schema: WORKER_SCHEMA.to_owned(),
        pass: WorkerPass::Members,
        context: context(),
        files: vec![worker_file(
            &test_source,
            "platform/minecraft/src/gametest/java/ca/teamdman/sfm/gametest/tests/migrated/MoveWithoutTagConjunctionGameTest.java",
        )],
        jdk_context_path: None,
        resolution_body_path: Some(types_path.display().to_string()),
        output_path: test_members_output.display().to_string(),
    })
    .expect("test member shard");

    let test_members = read_body(test_members_output).expect("read test member shard");
    let run = test_members
        .definitions
        .iter()
        .find(|definition| definition.symbol.name == "run")
        .expect("resolved run method");
    assert_eq!(
        run.symbol.descriptor.as_deref(),
        Some("(Lca/teamdman/sfm/gametest/SFMGameTestHelper;)V")
    );
    assert_eq!(run.confidence, ResolutionConfidence::Resolved);
    assert!(
        test_members
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "java.unresolved-type")
    );
}

#[test]
fn member_pass_resolves_varargs_constructor_with_pinned_jdk_worker_context() {
    let temporary = tempfile::tempdir().expect("temporary worker directory");
    let jdk_tree = temporary.path().join("jdk");
    let java_lang = jdk_tree.join("java.base/java/lang");
    fs::create_dir_all(&java_lang).expect("JDK java.lang directory");
    fs::write(
        java_lang.join("Object.java"),
        "package java.lang; public class Object {}\n",
    )
    .expect("JDK Object source");
    fs::write(
        java_lang.join("String.java"),
        "package java.lang; public final class String extends Object {}\n",
    )
    .expect("JDK String source");
    let jdk_sources =
        JdkSourceDomainState::ready_from_tree("17", &jdk_tree).expect("JDK source domain");
    let jdk_context_path = temporary.path().join("jdk-context.json");
    assert!(
        jdk_sources
            .write_worker_context(&jdk_context_path)
            .expect("JDK worker context")
    );

    let mut worker_context = context();
    jdk_sources.apply_to_context(&mut worker_context);
    worker_context.source_sets.push(JavaSourceSetOutput {
        id: "dependency:fixture".to_owned(),
        visible_source_sets: vec!["dependency:fixture".to_owned(), "jdk:java-17".to_owned()],
    });
    worker_context
        .source_sets
        .sort_by(|left, right| left.id.cmp(&right.id));

    let source_path = temporary.path().join("Widget.java");
    let source = concat!(
        "package p;\n",
        "public class Widget {\n",
        "    public Widget(String key) {}\n",
        "    public Widget(String key, Object... args) {}\n",
        "}\n",
    );
    fs::write(&source_path, source).expect("Widget source");
    let worker_file = WorkerSourceFile {
        path: source_path.display().to_string(),
        report_path: "dependency/fixture/p/Widget.java".to_owned(),
        source_set: "dependency:fixture".to_owned(),
    };
    let types_output = temporary.path().join("widget-types.ndjson");
    let members_output = temporary.path().join("widget-members.ndjson");
    let types_path = temporary.path().join("types.tsv");

    run_worker_request(WorkerRequest {
        schema: WORKER_SCHEMA.to_owned(),
        pass: WorkerPass::Types,
        context: worker_context.clone(),
        files: vec![worker_file.clone()],
        jdk_context_path: Some(jdk_context_path.display().to_string()),
        resolution_body_path: None,
        output_path: types_output.display().to_string(),
    })
    .expect("Widget type pass");
    let types = read_body(&types_output).expect("Widget type body");
    write_resolution_body(&types_path, &types.definitions).expect("Widget type resolution");

    run_worker_request(WorkerRequest {
        schema: WORKER_SCHEMA.to_owned(),
        pass: WorkerPass::Members,
        context: worker_context,
        files: vec![worker_file],
        jdk_context_path: Some(jdk_context_path.display().to_string()),
        resolution_body_path: Some(types_path.display().to_string()),
        output_path: members_output.display().to_string(),
    })
    .expect("Widget member pass");

    let members = read_body(members_output).expect("Widget member body");
    let descriptors = members
        .definitions
        .iter()
        .filter(|definition| definition.symbol.kind == JavaSymbolKind::Constructor)
        .map(|definition| {
            (
                definition.symbol.descriptor.as_deref(),
                definition.confidence,
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        descriptors,
        [
            (
                Some("(Ljava/lang/String;)V"),
                ResolutionConfidence::Resolved
            ),
            (
                Some("(Ljava/lang/String;[Ljava/lang/Object;)V"),
                ResolutionConfidence::Resolved,
            ),
        ]
    );
}

#[test]
fn types_pass_preserves_authoritative_parse_diagnostics() {
    let temporary = tempfile::tempdir().expect("temporary worker directory");
    let source = temporary.path().join("Broken.java");
    let output = temporary.path().join("types.ndjson");
    fs::write(
        &source,
        "package example; public class Broken { void run( {",
    )
    .expect("write malformed Java source");

    run_worker_request(WorkerRequest {
        schema: WORKER_SCHEMA.to_owned(),
        pass: WorkerPass::Types,
        context: context(),
        files: vec![WorkerSourceFile {
            path: source.display().to_string(),
            report_path: "source/example/Broken.java".to_owned(),
            source_set: "main".to_owned(),
        }],
        jdk_context_path: None,
        resolution_body_path: None,
        output_path: output.display().to_string(),
    })
    .expect("malformed type shard");

    let body = read_body(output).expect("read malformed type shard");
    assert!(
        body.diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "java.parse-gap"),
        "type shards must preserve parser evidence: {:#?}",
        body.diagnostics
    );
    assert!(
        body.diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code.starts_with("java.parse-"))
    );
}
