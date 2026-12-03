use super::super::super::JavaSourceRootKind;
use super::super::java_source_workspace::JavaSourceWorkspace;
use super::named_projects::write_workspace_catalog;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::java_analysis::JavaSymbolGlob;
use crate::java_analysis::JavaSymbolIndex;
use crate::jdk::host_jbrsdk_platform;
use crate::source_projection::projection_environment::ProjectionEnvironment;
use crate::toolchain_lockfile_schema::version::v4::ArtifactLockfileV4;
use crate::toolchain_lockfile_schema::version::v4::JdkArtifactV4;
use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;
use sha2::Digest as _;
use sha2::Sha512;
use std::fs;
use std::io::Cursor;
use std::io::Write as _;
use std::path::PathBuf;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

#[test]
fn generated_project_workspace_resolves_string_from_exact_cached_jdk_pin() {
    let temporary = tempfile::tempdir().expect("temporary generated project");
    let (project_root, jdk_cache_root, source_cache_root) =
        pinned_project_fixture(&temporary, true);
    let workspace = JavaSourceWorkspace::resolve_generated_project_with_cache(
        &MinecraftToolchainEnvironment::default(),
        &project_root,
        &jdk_cache_root,
        &source_cache_root,
        None,
    )
    .expect("generated workspace with cached pinned JDK");

    assert_eq!(workspace.diagnostics.len(), 0);
    assert_eq!(workspace.classpath_entries.len(), 0);
    assert!(workspace.context.source_roots.iter().any(|root| {
        root.kind == JavaSourceRootKind::Jdk && root.exists && root.source_set == "jdk:java-21"
    }));
    assert!(workspace.is_visible("main", "jdk:java-21"));
    let report = JavaSymbolIndex::build_definitions(&workspace)
        .expect("project and JDK declarations")
        .list(&JavaSymbolGlob::new(Some("java.lang.String".to_owned())));
    assert_eq!(report.definitions.len(), 1);
    assert_eq!(
        report.definitions[0].symbol.canonical_selector(),
        "java.lang.String"
    );
    assert!(
        report.definitions[0]
            .identifier_span
            .path
            .starts_with("jdk/java-21/")
    );
}

#[test]
fn generated_project_workspace_missing_cached_pin_does_not_use_ambient_jdk() {
    let temporary = tempfile::tempdir().expect("temporary generated project");
    let (project_root, jdk_cache_root, source_cache_root) =
        pinned_project_fixture(&temporary, false);
    let workspace = JavaSourceWorkspace::resolve_generated_project_with_cache(
        &MinecraftToolchainEnvironment::default(),
        &project_root,
        &jdk_cache_root,
        &source_cache_root,
        None,
    )
    .expect("generated workspace remains usable without cached SDK");

    assert!(
        workspace
            .context
            .source_roots
            .iter()
            .any(|root| { root.kind == JavaSourceRootKind::Jdk && !root.exists })
    );
    assert!(workspace.diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "java.jdk-source-unavailable"
            && diagnostic
                .message
                .contains("offline mode forbids downloading")
    }));
    let report = JavaSymbolIndex::build_definitions(&workspace)
        .expect("project declarations still indexed")
        .list(&JavaSymbolGlob::new(Some("java.lang.String".to_owned())));
    assert_eq!(report.definitions.len(), 0);
}

fn pinned_project_fixture(
    temporary: &tempfile::TempDir,
    cache_archive: bool,
) -> (PathBuf, PathBuf, PathBuf) {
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

    let source_zip = fixture_zip(&[(
        "java.base/java/lang/String.java",
        b"package java.lang; public final class String {}",
    )]);
    let platform = host_jbrsdk_platform().expect("supported test platform");
    let java_name = if platform.starts_with("windows-") {
        "java.exe"
    } else {
        "java"
    };
    let compiler_name = if platform.starts_with("windows-") {
        "javac.exe"
    } else {
        "javac"
    };
    let sdk_java = format!("sdk/bin/{java_name}");
    let sdk_javac = format!("sdk/bin/{compiler_name}");
    let sdk_zip = fixture_zip(&[
        (sdk_java.as_str(), b"java"),
        (sdk_javac.as_str(), b"javac"),
        ("sdk/lib/modules", b"modules"),
        ("sdk/lib/src.zip", source_zip.as_slice()),
    ]);
    let digest = format!("{:x}", Sha512::digest(&sdk_zip));
    let version = "21.0.8";
    let build = "b999.1";
    let pin = JdkPinV4 {
        major: 21,
        vendor: "JetBrains".to_owned(),
        version: version.to_owned(),
        build: build.to_owned(),
        flavor: "jbrsdk".to_owned(),
        artifacts: vec![JdkArtifactV4 {
            platform: platform.to_owned(),
            url: format!(
                "https://cache-redirector.jetbrains.com/intellij-jbr/jbrsdk-{version}-{platform}-{build}.zip"
            ),
            sha512: digest.clone(),
        }],
    };
    let mut lockfile: ArtifactLockfileV4 = facet_json::from_str(include_str!(
        "../../../../../../tests/fixtures/sample-v4-sfm-toolchain.lock.json"
    ))
    .expect("checked-in v4 lockfile");
    lockfile.jdk_pins = Some(vec![pin]);
    fs::write(
        project_root.join("sfm-toolchain.lock.json"),
        lockfile.to_canonical_json().expect("fixture lockfile JSON"),
    )
    .expect("fixture lockfile");

    let jdk_cache_root = temporary.path().join("jdk-cache");
    if cache_archive {
        let archive_dir = jdk_cache_root.join("archives");
        fs::create_dir_all(&archive_dir).expect("archive cache");
        fs::write(archive_dir.join(format!("{digest}.zip")), sdk_zip)
            .expect("cached pinned SDK ZIP");
    }
    let source_cache_root = temporary.path().join("source-cache");
    (project_root, jdk_cache_root, source_cache_root)
}

fn fixture_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, contents) in entries {
        writer
            .start_file(*name, SimpleFileOptions::default())
            .expect("ZIP entry");
        writer.write_all(contents).expect("ZIP content");
    }
    writer.finish().expect("ZIP archive").into_inner()
}
