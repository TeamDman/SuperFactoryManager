use super::super::super::JavaSourceRootKind;
use super::super::super::JavaSourceWorkspace;
use super::super::symbol_server_workspace_output::SymbolServerWorkspaceOutput;
use crate::java_analysis::JavaAnalysisContextOutput;
use crate::java_analysis::JavaClasspathMode;
use crate::java_analysis::JavaSourceRootAuthority;
use crate::java_analysis::JavaSourceRootOutput;
use crate::java_analysis::JdkSourceDomainState;
use std::fs;

#[test]
fn workspace_projection_maps_source_backed_jdk_without_a_workspace_authority() {
    let temporary = tempfile::tempdir().expect("managed source fixture");
    let workspace_root = temporary.path().join("workspace");
    let jdk_root = temporary.path().join("jdk-source");
    fs::create_dir_all(&workspace_root).expect("workspace root");
    fs::create_dir_all(jdk_root.join("java.base/java/lang")).expect("JDK source root");
    fs::write(
        jdk_root.join("java.base/java/lang/String.java"),
        "package java.lang; public final class String {}\n",
    )
    .expect("JDK source fixture");
    let canonical_workspace = dunce::canonicalize(&workspace_root).expect("canonical workspace");
    let canonical_jdk = dunce::canonicalize(&jdk_root).expect("canonical JDK source");
    let canonical_jdk_text = canonical_jdk.to_string_lossy().into_owned();
    let workspace_root_output = JavaSourceRootOutput {
        id: "custom-0".to_owned(),
        source_set: "custom".to_owned(),
        path: "source".to_owned(),
        kind: JavaSourceRootKind::Custom,
        exists: true,
    };
    let jdk_root_output = JavaSourceRootOutput {
        id: "jdk-java-17-fixture".to_owned(),
        source_set: "jdk:java-17".to_owned(),
        path: canonical_jdk_text.clone(),
        kind: JavaSourceRootKind::Jdk,
        exists: true,
    };
    let workspace = JavaSourceWorkspace {
        context: JavaAnalysisContextOutput {
            branch: "1.19.2".to_owned(),
            minecraft_version: "1.19.2".to_owned(),
            java_release: "17".to_owned(),
            jdk: "fixture".to_owned(),
            source_roots: vec![workspace_root_output, jdk_root_output],
            source_sets: Vec::new(),
            source_exclusions: Vec::new(),
            classpath_mode: JavaClasspathMode::Isolated,
            classpath_fingerprint: "blake3:workspace".to_owned(),
            parser_fingerprint: "fixture-parser".to_owned(),
            index_fingerprint: "fixture-index".to_owned(),
        },
        root_authorities: vec![JavaSourceRootAuthority {
            root_id: "custom-0".to_owned(),
            source_set: "custom".to_owned(),
            canonical_absolute_path: canonical_workspace,
            report_root_path: "source".to_owned(),
        }],
        files: Vec::new(),
        diagnostics: Vec::new(),
        classpath_entries: Vec::new(),
        jdk_sources: JdkSourceDomainState::Disabled,
    };

    let projected = SymbolServerWorkspaceOutput::from_workspace(&workspace, None, 5)
        .expect("workspace projection with managed JDK source");

    assert_eq!(projected.request_workspace.source_roots.len(), 2);
    assert_eq!(projected.roots.len(), 2);
    assert_eq!(projected.roots[1].root_id, "jdk-java-17-fixture");
    assert_eq!(
        projected.roots[1].canonical_absolute_path,
        canonical_jdk_text
    );
    assert_eq!(projected.managed_source_roots.len(), 1);
    let mapping = &projected.managed_source_roots[0];
    assert_eq!(mapping.resolver_id, "jdk-source");
    assert_eq!(mapping.address_scheme, "jdk-source");
    assert_eq!(mapping.root_address, "jdk-source://jdk-java-17-fixture/");
    assert_eq!(mapping.resolver_identity, canonical_jdk_text);
    assert_eq!(mapping.root_id, "jdk-java-17-fixture");
    assert_eq!(mapping.source_set, "jdk:java-17");
    assert_eq!(mapping.canonical_absolute_path, canonical_jdk_text);
    assert_eq!(
        mapping.portable_root_path.as_deref(),
        Some(canonical_jdk_text.as_str())
    );
    assert!(mapping.report_prefix.is_none());
    projected.validate().expect("projected workspace validates");

    // A portable cache address must be projected from the resolved domain,
    // never from a process-global cache path that can name another checkout.
    let mut portable_workspace = workspace.clone();
    portable_workspace
        .context
        .source_roots
        .retain(|root| root.kind != JavaSourceRootKind::Jdk);
    let ready =
        JdkSourceDomainState::ready_from_tree("17", &jdk_root).expect("ready JDK source domain");
    ready.apply_to_context(&mut portable_workspace.context);
    let portable_root = portable_workspace
        .context
        .source_roots
        .iter_mut()
        .find(|root| root.kind == JavaSourceRootKind::Jdk)
        .expect("JDK root");
    portable_root.path = "$sfm-cache/sources/jdk/other-checkout".to_owned();
    portable_workspace.jdk_sources = ready;
    let portable_projection =
        SymbolServerWorkspaceOutput::from_workspace(&portable_workspace, None, 5)
            .expect("portable JDK source projection");
    assert_eq!(
        portable_projection.managed_source_roots[0].canonical_absolute_path,
        canonical_jdk_text
    );
}
