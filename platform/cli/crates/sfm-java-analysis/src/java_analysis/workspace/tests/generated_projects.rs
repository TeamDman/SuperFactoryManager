use super::super::super::JavaClasspathMode;
use super::super::super::JavaSourceRootKind;
use super::super::java_source_workspace::JavaSourceWorkspace;
use super::named_projects::write_workspace_catalog;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::java_analysis::JavaSymbolGlob;
use crate::java_analysis::JavaSymbolIndex;
use crate::source_projection::projection_environment::ProjectionEnvironment;
use std::fs;

#[test]
fn generated_project_workspace_lists_projected_symbols_without_branch_context() {
    let temporary = tempfile::tempdir().expect("temporary generated project");
    let project_root = temporary
        .path()
        .join("platform/minecraft/projections/fixture");
    let main_root = project_root.join("src/main/java/example");
    let test_root = project_root.join("src/test/java/example");
    let antlr_root = project_root.join("build/generated-src/antlr/main/example");
    let toolchain_root = project_root.join("gradle");
    fs::create_dir_all(&main_root).expect("main source root");
    fs::create_dir_all(&test_root).expect("test source root");
    fs::create_dir_all(&antlr_root).expect("generated ANTLR source root");
    fs::create_dir_all(&toolchain_root).expect("Java toolchain directory");
    fs::write(
        project_root.join("settings.gradle"),
        "rootProject.name = 'sfm'\n",
    )
    .expect("Gradle settings");
    write_workspace_catalog(
        temporary.path(),
        "fixture",
        "1.21",
        ProjectionEnvironment::Release,
        false,
    )
    .expect("checkout catalog");
    fs::write(
        toolchain_root.join("java-toolchain.gradle"),
        "JavaLanguageVersion.of(21)\n",
    )
    .expect("Java release declaration");
    fs::write(
        main_root.join("Example.java"),
        "package example; public class Example { public int value; }",
    )
    .expect("main Java source");
    fs::write(
        main_root.join("Skip.java"),
        "package example; public class Skip {}",
    )
    .expect("excluded Java source");
    fs::write(
        test_root.join("ExampleTest.java"),
        "package example; public class ExampleTest {}",
    )
    .expect("test Java source");
    fs::write(
        antlr_root.join("GeneratedLexer.java"),
        "package example; public class GeneratedLexer {}",
    )
    .expect("generated ANTLR Java source");
    let excludes_path = project_root.join("gradle/source-excludes/main-java.txt");
    fs::create_dir_all(excludes_path.parent().expect("excludes parent"))
        .expect("source excludes directory");
    fs::write(excludes_path, "example/Skip.java\n").expect("version source excludes");

    let workspace = JavaSourceWorkspace::resolve_generated_project(
        &MinecraftToolchainEnvironment::default(),
        &project_root,
    )
    .expect("generated workspace");
    assert_eq!(workspace.context.branch, "project:fixture");
    assert_eq!(workspace.context.minecraft_version, "1.21");
    assert_eq!(workspace.context.java_release, "21");
    assert_eq!(
        workspace.context.classpath_mode,
        JavaClasspathMode::Isolated
    );
    assert_eq!(workspace.classpath_entries.len(), 0);
    assert!(workspace.context.source_roots.iter().any(|root| {
        root.id == "generated-antlr-main"
            && root.path == "build/generated-src/antlr/main"
            && root.exists
    }));
    assert_eq!(workspace.files.len(), 3);
    assert_eq!(
        workspace
            .files
            .iter()
            .map(|file| file.report_path.as_str())
            .collect::<Vec<_>>(),
        [
            "build/generated-src/antlr/main/example/GeneratedLexer.java",
            "src/main/java/example/Example.java",
            "src/test/java/example/ExampleTest.java",
        ]
    );
    let report = JavaSymbolIndex::build_definitions(&workspace)
        .expect("projected Java declarations")
        .list(&JavaSymbolGlob::new(Some("example.Example".to_owned())));
    assert_eq!(report.definitions.len(), 1);
    assert_eq!(
        report.definitions[0].symbol.canonical_selector(),
        "example.Example"
    );
}

#[test]
fn generated_project_workspace_reports_unavailable_jdk_sources() {
    let temporary = tempfile::tempdir().expect("temporary generated project");
    let project_root = temporary
        .path()
        .join("platform/minecraft/projections/fixture");
    let main_root = project_root.join("src/main/java/example");
    let toolchain_root = project_root.join("gradle");
    fs::create_dir_all(&main_root).expect("main source root");
    fs::create_dir_all(&toolchain_root).expect("Java toolchain directory");
    fs::write(
        project_root.join("settings.gradle"),
        "rootProject.name = 'sfm'\n",
    )
    .expect("Gradle settings");
    write_workspace_catalog(
        temporary.path(),
        "fixture",
        "1.21",
        ProjectionEnvironment::Release,
        false,
    )
    .expect("checkout catalog");
    fs::write(
        toolchain_root.join("java-toolchain.gradle"),
        "JavaLanguageVersion.of(21)\n",
    )
    .expect("Java release declaration");
    fs::write(
        main_root.join("Example.java"),
        "package example; public class Example { String name; }",
    )
    .expect("main Java source");

    let workspace = JavaSourceWorkspace::resolve_generated_project(
        &MinecraftToolchainEnvironment::default(),
        &project_root,
    )
    .expect("generated workspace remains usable without cached JDK sources");
    assert!(
        workspace
            .context
            .source_roots
            .iter()
            .any(|root| { root.kind == JavaSourceRootKind::Jdk && !root.exists })
    );
    assert!(
        workspace
            .diagnostics
            .iter()
            .any(|diagnostic| { diagnostic.code == "java.jdk-source-unavailable" })
    );
}
