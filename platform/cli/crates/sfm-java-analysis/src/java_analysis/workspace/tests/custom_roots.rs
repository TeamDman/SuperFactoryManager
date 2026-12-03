use super::super::super::JavaClasspathMode;
use super::super::super::JdkSourceDomainState;
use super::super::analysis_context::context;
use super::super::analysis_context::fingerprint;
use super::super::branch_workspace::normalize_source_set_id;
use super::super::catalog_roots::declared_source_set_outputs;
use super::super::custom_workspace::collect_custom_workspace;
use super::super::custom_workspace::custom_root_source_set;
use super::super::custom_workspace::custom_source_set_outputs;
use super::super::java_source_workspace::JavaSourceWorkspace;
use crate::java_source_catalog::JAVA_SOURCE_CATALOG;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

#[test]
fn java_analysis_workspace_visibility_is_directed() {
    let workspace = JavaSourceWorkspace {
        context: context(
            "1.19.2",
            "1.19.2",
            "17",
            Vec::new(),
            declared_source_set_outputs(JAVA_SOURCE_CATALOG),
            Vec::new(),
            JavaClasspathMode::Isolated,
            fingerprint(["isolated"]),
            &[],
        ),
        root_authorities: Vec::new(),
        files: Vec::new(),
        diagnostics: Vec::new(),
        classpath_entries: Vec::new(),
        jdk_sources: JdkSourceDomainState::Disabled,
    };
    assert!(workspace.is_visible("test", "main"));
    assert!(!workspace.is_visible("main", "test"));
    assert!(workspace.is_visible("gametest", "main"));
}

#[test]
fn java_analysis_workspace_custom_roots_are_sorted_and_isolated() {
    let directory = tempfile::tempdir().expect("temporary scenario");
    let source = directory.path().join("source");
    fs::create_dir_all(source.join("z")).expect("source directory");
    fs::create_dir_all(source.join("a")).expect("source directory");
    fs::write(source.join("z/Z.java"), "package z; class Z {}").expect("source file");
    fs::write(source.join("a/A.java"), "package a; class A {}").expect("source file");

    let workspace = collect_custom_workspace(
        "1.19.2",
        "1.19.2",
        "17",
        &[PathBuf::from("source")],
        directory.path(),
        JavaClasspathMode::Isolated,
        Vec::new(),
        fingerprint(["isolated"]),
    )
    .expect("custom workspace");
    let paths = workspace
        .files
        .iter()
        .map(|file| file.report_path.as_str())
        .collect::<Vec<_>>();
    assert_eq!(paths, ["source/a/A.java", "source/z/Z.java"]);
    assert_eq!(workspace.classpath_entries.len(), 0);
    assert_eq!(
        workspace.context.classpath_mode,
        JavaClasspathMode::Isolated
    );
}

#[test]
fn java_analysis_workspace_rejects_unknown_feature_source_sets() {
    let _error =
        normalize_source_set_id("mystery-java").expect_err("unknown source set must be rejected");
    assert_eq!(normalize_source_set_id("main-java").expect("known"), "main");
}

#[test]
fn java_analysis_workspace_custom_gradle_roots_retain_source_set_visibility() {
    let selected = BTreeSet::from(["main".to_owned(), "test".to_owned()]);
    let sets = custom_source_set_outputs(&selected);
    let main = sets.iter().find(|set| set.id == "main").expect("main");
    let test = sets.iter().find(|set| set.id == "test").expect("test");
    assert_eq!(main.visible_source_sets, ["main"]);
    assert_eq!(test.visible_source_sets, ["test", "main"]);
    assert_eq!(
        custom_root_source_set(Path::new("source/main/java")),
        "main"
    );
    assert_eq!(
        custom_root_source_set(Path::new("source/arbitrary")),
        "custom"
    );
}

#[test]
fn java_analysis_workspace_deduplicates_repeated_custom_roots() {
    let directory = tempfile::tempdir().expect("temporary scenario");
    let source = directory.path().join("source");
    fs::create_dir_all(source.join("example")).expect("source directory");
    fs::write(source.join("example/A.java"), "package example; class A {}").expect("source file");
    let workspace = collect_custom_workspace(
        "1.19.2",
        "1.19.2",
        "17",
        &[PathBuf::from("source"), PathBuf::from("source")],
        directory.path(),
        JavaClasspathMode::Isolated,
        Vec::new(),
        fingerprint(["isolated"]),
    )
    .expect("duplicate roots should be idempotent");
    assert_eq!(workspace.files.len(), 1);
    assert_eq!(workspace.context.source_roots.len(), 1);
}

#[test]
fn java_analysis_workspace_resolves_exact_or_unique_document_paths() {
    let directory = tempfile::tempdir().expect("temporary scenario");
    for root in ["source-a", "source-b"] {
        let package = directory.path().join(root).join("example");
        fs::create_dir_all(&package).expect("source directory");
        fs::write(package.join("A.java"), "package example; class A {}").expect("source file");
    }
    let workspace = collect_custom_workspace(
        "1.19.2",
        "1.19.2",
        "17",
        &[PathBuf::from("source-a"), PathBuf::from("source-b")],
        directory.path(),
        JavaClasspathMode::Isolated,
        Vec::new(),
        fingerprint(["isolated"]),
    )
    .expect("custom workspace");

    let _ = workspace.source_file("example/A.java").unwrap_err();
    let _ = workspace
        .source_file_at(None, "example/A.java")
        .unwrap_err();
    let exact = workspace
        .source_file("source-a/example/A.java")
        .expect("exact report path");
    assert_eq!(exact.root_id, "custom-0");
    assert_eq!(exact.root_relative_path, "example/A.java");
    let rooted = workspace
        .source_file_at(Some("custom-1"), "example/A.java")
        .expect("root-qualified relative path");
    assert_eq!(rooted.report_path, "source-b/example/A.java");
    let _ = workspace.source_file("../example/A.java").unwrap_err();
}
