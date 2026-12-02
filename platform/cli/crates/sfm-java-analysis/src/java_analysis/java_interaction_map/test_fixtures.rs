use super::JavaInteractionMapRequest;
use crate::java_analysis::DefinitionDocumentInput;
use crate::java_analysis::DefinitionWorkspaceIdentityInput;
use crate::java_analysis::JavaAnalysisContextOutput;
use crate::java_analysis::JavaClasspathMode;
use crate::java_analysis::JavaSourceFile;
use crate::java_analysis::JavaSourceRootAuthority;
use crate::java_analysis::JavaSourceRootKind;
use crate::java_analysis::JavaSourceRootOutput;
use crate::java_analysis::JavaSourceSetOutput;
use crate::java_analysis::JavaSourceWorkspace;
use crate::java_analysis::JdkSourceDomainState;
use crate::java_analysis::blake3_content_hash;
use crate::java_analysis::definition_workspace_fingerprint;
use std::fs;
use tempfile::TempDir;
use tempfile::tempdir;

pub(super) fn fixture() -> (TempDir, JavaSourceWorkspace, JavaInteractionMapRequest) {
    let directory = tempdir().expect("temp directory");
    let root = directory.path().join("source");
    fs::create_dir_all(root.join("example")).expect("source directory");
    let source = concat!(
        "package example;\r\n",
        "import java.util.List;\r\n",
        "@Deprecated public final class SpatialFixture {\r\n",
        "  private final int café = 7;\r\n",
        "  String render(List<String> values) {\r\n",
        "    String local = \"wide: 界\"; // comment\r\n",
        "    if (values.isEmpty() || café > 0) { return local + values.get(0); }\r\n",
        "    return \"none\";\r\n",
        "  }\r\n",
        "  static final class Nested {}\r\n",
        "}\r\n",
    );
    let path = root.join("example").join("SpatialFixture.java");
    fs::write(&path, source).expect("fixture source");
    let canonical_root = dunce::canonicalize(&root).expect("canonical root");
    let canonical_path = dunce::canonicalize(&path).expect("canonical path");
    let context = JavaAnalysisContextOutput {
        branch: "1.19.2".to_owned(),
        minecraft_version: "1.19.2".to_owned(),
        java_release: "17".to_owned(),
        jdk: "fixture".to_owned(),
        source_roots: vec![JavaSourceRootOutput {
            id: "source".to_owned(),
            source_set: "main".to_owned(),
            path: "source".to_owned(),
            kind: JavaSourceRootKind::Custom,
            exists: true,
        }],
        source_sets: vec![JavaSourceSetOutput {
            id: "main".to_owned(),
            visible_source_sets: vec!["main".to_owned()],
        }],
        source_exclusions: Vec::new(),
        classpath_mode: JavaClasspathMode::Isolated,
        classpath_fingerprint: format!("blake3:{}", "1".repeat(64)),
        parser_fingerprint: "arborium-java/2.18.1".to_owned(),
        index_fingerprint: format!("blake3:{}", "2".repeat(64)),
    };
    let workspace_fingerprint =
        definition_workspace_fingerprint(&context, None).expect("workspace fingerprint");
    let workspace_identity = DefinitionWorkspaceIdentityInput {
        branch: context.branch.clone(),
        classpath_mode: context.classpath_mode,
        source_roots: context.source_roots.clone(),
        classpath_fingerprint: context.classpath_fingerprint.clone(),
        dependency_index_identity: None,
        workspace_fingerprint,
        workspace_generation: 3,
    };
    let workspace = JavaSourceWorkspace {
        context,
        root_authorities: vec![JavaSourceRootAuthority {
            root_id: "source".to_owned(),
            source_set: "main".to_owned(),
            canonical_absolute_path: canonical_root,
            report_root_path: "source".to_owned(),
        }],
        files: vec![JavaSourceFile {
            absolute_path: canonical_path,
            root_id: "source".to_owned(),
            root_relative_path: "example/SpatialFixture.java".to_owned(),
            report_path: "source/example/SpatialFixture.java".to_owned(),
            source_set: "main".to_owned(),
            source_override: None,
        }],
        diagnostics: Vec::new(),
        classpath_entries: Vec::new(),
        jdk_sources: JdkSourceDomainState::Disabled,
    };
    let request = JavaInteractionMapRequest::new(
        1,
        9,
        workspace_identity,
        DefinitionDocumentInput {
            address: "workspace://source/example/SpatialFixture.java".to_owned(),
            root_id: "source".to_owned(),
            root_relative_path: "example/SpatialFixture.java".to_owned(),
            report_path: "source/example/SpatialFixture.java".to_owned(),
            source_set: "main".to_owned(),
            text: source.to_owned(),
            content_hash: blake3_content_hash(source),
            disk_content_hash: None,
        },
    );
    (directory, workspace, request)
}
