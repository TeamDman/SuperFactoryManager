use super::super::DefinitionAtPositionEngineLimits;
use super::super::DefinitionDependencySourceRoot;
use super::super::contributed_address;
use super::super::definition_at_position_engine_limits::DEFAULT_DEFINITION_ENGINE_MAX_RESOLUTION_SURFACES;
use super::DefinitionAtPositionEngine;
use crate::cancellation::CancellationToken;
use crate::java_analysis::DefinitionAtPositionOutcome;
use crate::java_analysis::DefinitionAtPositionRequest;
use crate::java_analysis::DefinitionDocumentInput;
use crate::java_analysis::DefinitionRecoveryActionKind;
use crate::java_analysis::DefinitionTextPositionInput;
use crate::java_analysis::DefinitionWorkspaceIdentityInput;
use crate::java_analysis::DependencyJavaSymbolIndexBody;
use crate::java_analysis::DependencySymbolIndexProbeStatus;
use crate::java_analysis::DependencySymbolIndexQueryOutput;
use crate::java_analysis::JavaAnalysisContextOutput;
use crate::java_analysis::JavaClasspathMode;
use crate::java_analysis::JavaInteractionMapOutcome;
use crate::java_analysis::JavaInteractionMapRequest;
use crate::java_analysis::JavaSourceFile;
use crate::java_analysis::JavaSourceRootKind;
use crate::java_analysis::JavaSourceRootOutput;
use crate::java_analysis::JavaSourceSetOutput;
use crate::java_analysis::JavaSourceSpanOutput;
use crate::java_analysis::JavaSourceWorkspace;
use crate::java_analysis::JavaSymbolDefinitionOutput;
use crate::java_analysis::JavaSymbolIdentityOutput;
use crate::java_analysis::JavaSymbolKind;
use crate::java_analysis::JdkSourceDomainState;
use crate::java_analysis::ResolutionConfidence;
use crate::java_analysis::SymbolQueryCompleteness;
use crate::java_analysis::UsageAtPositionOutcome;
use crate::java_analysis::UsageAtPositionRequest;
use crate::java_analysis::analyze_definition_at_position;
use crate::java_analysis::blake3_content_hash;
use crate::java_analysis::definition_workspace_fingerprint;
use crate::java_analysis::sha256_content_hash;
use std::collections::BTreeSet;
use std::fs;
use std::sync::Barrier;
use std::sync::PoisonError;
use std::thread;
use tempfile::TempDir;
use tempfile::tempdir;

fn workspace() -> (TempDir, JavaSourceWorkspace) {
    workspace_from_sources(&[
        ("p/A.java", "package p; public class A {}\n"),
        (
            "q/Use.java",
            "package q; import p.A; class Use { A value; }\n",
        ),
    ])
}

fn workspace_from_sources(sources: &[(&str, &str)]) -> (TempDir, JavaSourceWorkspace) {
    let directory = tempdir().expect("definition engine fixture");
    let root = directory.path().join("source");
    for (relative, source) in sources {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().expect("Java source parent")).expect("source directory");
        fs::write(path, source).expect("Java source");
    }
    let context = JavaAnalysisContextOutput {
        branch: "1.19.2".to_owned(),
        minecraft_version: "1.19.2".to_owned(),
        java_release: "17".to_owned(),
        jdk: "fixture".to_owned(),
        source_roots: vec![JavaSourceRootOutput {
            id: "fixture".to_owned(),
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
        classpath_fingerprint: "isolated".to_owned(),
        parser_fingerprint: String::new(),
        index_fingerprint: String::new(),
    };
    let files = sources
        .iter()
        .map(|(relative, _)| JavaSourceFile {
            absolute_path: root.join(relative),
            root_id: "fixture".to_owned(),
            root_relative_path: (*relative).to_owned(),
            report_path: format!("source/{relative}"),
            source_set: "main".to_owned(),
            source_override: None,
        })
        .collect();
    (
        directory,
        JavaSourceWorkspace {
            context,
            root_authorities: Vec::new(),
            files,
            diagnostics: Vec::new(),
            classpath_entries: Vec::new(),
            jdk_sources: JdkSourceDomainState::Disabled,
        },
    )
}

fn request(
    workspace: &JavaSourceWorkspace,
    text: &str,
    generation: u64,
) -> DefinitionAtPositionRequest {
    request_at_position(workspace, "q/Use.java", text, generation, 1, 36)
}

fn request_at(
    workspace: &JavaSourceWorkspace,
    relative: &str,
    text: &str,
    generation: u64,
    needle: &str,
) -> DefinitionAtPositionRequest {
    let byte_offset = text.find(needle).expect("request needle");
    let prefix = &text[..byte_offset];
    let line = prefix.bytes().filter(|byte| *byte == b'\n').count() + 1;
    let line_prefix = prefix.rsplit_once('\n').map_or(prefix, |(_, tail)| tail);
    let column = line_prefix.chars().count() + 1;
    request_at_position(
        workspace,
        relative,
        text,
        generation,
        line.try_into().expect("fixture line"),
        column.try_into().expect("fixture column"),
    )
}

fn request_at_position(
    workspace: &JavaSourceWorkspace,
    relative: &str,
    text: &str,
    generation: u64,
    line: u64,
    column: u64,
) -> DefinitionAtPositionRequest {
    let workspace_fingerprint = definition_workspace_fingerprint(&workspace.context, None)
        .expect("fixture workspace fingerprint");
    let file = workspace
        .files
        .iter()
        .find(|file| file.root_relative_path == relative)
        .expect("request file");
    DefinitionAtPositionRequest::new(
        1,
        1,
        DefinitionWorkspaceIdentityInput {
            branch: workspace.context.branch.clone(),
            classpath_mode: workspace.context.classpath_mode,
            source_roots: workspace.context.source_roots.clone(),
            classpath_fingerprint: workspace.context.classpath_fingerprint.clone(),
            dependency_index_identity: None,
            workspace_fingerprint,
            workspace_generation: generation,
        },
        DefinitionDocumentInput {
            address: format!("workspace://fixture/{relative}"),
            root_id: file.root_id.clone(),
            root_relative_path: file.root_relative_path.clone(),
            report_path: file.report_path.clone(),
            source_set: file.source_set.clone(),
            text: text.to_owned(),
            content_hash: blake3_content_hash(text),
            disk_content_hash: None,
        },
        DefinitionTextPositionInput::from_line_column(text, line, column).expect("fixture cursor"),
    )
}

fn dependency_request_at(
    workspace: &JavaSourceWorkspace,
    root: &DefinitionDependencySourceRoot,
    relative: &str,
    text: &str,
    generation: u64,
    needle: &str,
) -> DefinitionAtPositionRequest {
    let byte_offset = text.find(needle).expect("dependency request needle");
    let prefix = &text[..byte_offset];
    let line = prefix.bytes().filter(|byte| *byte == b'\n').count() + 1;
    let line_prefix = prefix.rsplit_once('\n').map_or(prefix, |(_, tail)| tail);
    let column = line_prefix.chars().count() + 1;
    let workspace_fingerprint = definition_workspace_fingerprint(&workspace.context, None)
        .expect("fixture workspace fingerprint");
    DefinitionAtPositionRequest::new(
        1,
        1,
        DefinitionWorkspaceIdentityInput {
            branch: workspace.context.branch.clone(),
            classpath_mode: workspace.context.classpath_mode,
            source_roots: workspace.context.source_roots.clone(),
            classpath_fingerprint: workspace.context.classpath_fingerprint.clone(),
            dependency_index_identity: None,
            workspace_fingerprint,
            workspace_generation: generation,
        },
        DefinitionDocumentInput {
            address: contributed_address("dependency-source", &root.root_id, relative),
            root_id: root.root_id.clone(),
            root_relative_path: relative.to_owned(),
            report_path: format!("{}/{relative}", root.report_prefix),
            source_set: root.source_set.clone(),
            text: text.to_owned(),
            content_hash: blake3_content_hash(text),
            disk_content_hash: Some(blake3_content_hash(text)),
        },
        DefinitionTextPositionInput::from_line_column(
            text,
            line.try_into().expect("fixture line"),
            column.try_into().expect("fixture column"),
        )
        .expect("dependency fixture cursor"),
    )
}

fn usage_request(definition: DefinitionAtPositionRequest) -> UsageAtPositionRequest {
    UsageAtPositionRequest::new(
        definition.request_id,
        definition.request_generation,
        definition.workspace,
        definition.document,
        definition.position,
    )
}

fn use_dependency_identity(
    workspace: &JavaSourceWorkspace,
    request: &mut DefinitionAtPositionRequest,
    identity: &str,
) {
    request.workspace.dependency_index_identity = Some(identity.to_owned());
    request.workspace.workspace_fingerprint =
        definition_workspace_fingerprint(&workspace.context, Some(identity))
            .expect("dependency workspace fingerprint");
}

fn dependency_index(
    status: DependencySymbolIndexProbeStatus,
    completeness: SymbolQueryCompleteness,
    identity: &str,
) -> DependencySymbolIndexQueryOutput {
    DependencySymbolIndexQueryOutput {
        status,
        completeness,
        expected_identity: identity.to_owned(),
        portable_path: format!("symbol-index/v3/{identity}"),
        path: format!("C:/fixture/symbol-index/v3/{identity}"),
        reason: format!("fixture status: {status:?}"),
        refresh_command: "sfm-propagate-changes symbol index refresh --branch 1.19.2".to_owned(),
        acquisition_commands: vec![
            "sfm-propagate-changes dependency source acquire minecraft --branch 1.19.2".to_owned(),
        ],
    }
}

#[test]
fn implicit_java_lang_types_resolve_to_source_backed_jdk_definitions() {
    let source = concat!(
        "package q;\n",
        "class Use { String text; Object value; StringBuilder builder; }\n",
    );
    let (_workspace_directory, mut workspace) = workspace_from_sources(&[("q/Use.java", source)]);
    let jdk_directory = tempdir().expect("synthetic JDK source tree");
    for (name, declaration) in [
        ("String", "public final class String {}"),
        ("Object", "public class Object {}"),
        ("StringBuilder", "public final class StringBuilder {}"),
    ] {
        let path = jdk_directory
            .path()
            .join("java.base")
            .join("java")
            .join("lang")
            .join(format!("{name}.java"));
        fs::create_dir_all(path.parent().expect("JDK package")).expect("JDK package");
        fs::write(&path, format!("package java.lang; {declaration}\n")).expect("JDK source");
    }
    workspace.jdk_sources = JdkSourceDomainState::ready_from_tree("17", jdk_directory.path())
        .expect("JDK source domain");
    workspace
        .jdk_sources
        .apply_to_context(&mut workspace.context);
    let engine = DefinitionAtPositionEngine::new(
        workspace.clone(),
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("definition engine");

    for name in ["String", "Object", "StringBuilder"] {
        let result = engine
            .analyze(
                &request_at(&workspace, "q/Use.java", source, 1, name),
                &CancellationToken::new(),
            )
            .expect("JDK definition");

        assert_eq!(result.outcome, DefinitionAtPositionOutcome::Success);
        assert_eq!(
            result.symbols[0].canonical_selector(),
            format!("java.lang.{name}")
        );
        assert_eq!(
            result.definitions[0].identifier_span.resolver_id,
            "jdk-source"
        );
        assert!(
            result.definitions[0]
                .identifier_span
                .root_relative_path
                .ends_with(&format!("java/lang/{name}.java"))
        );
        assert!(
            result.definitions[0]
                .identifier_span
                .source_sha256
                .is_some()
        );
    }
}

#[test]
fn dependency_source_documents_resolve_imported_jdk_types() {
    let (_workspace_directory, mut workspace) = workspace_from_sources(&[]);
    let jdk_directory = tempdir().expect("synthetic JDK source tree");
    let supplier_path = jdk_directory
        .path()
        .join("java.base")
        .join("java")
        .join("util")
        .join("function")
        .join("Supplier.java");
    fs::create_dir_all(supplier_path.parent().expect("JDK package")).expect("JDK package");
    fs::write(
        &supplier_path,
        "package java.util.function; public interface Supplier<T> {}\n",
    )
    .expect("JDK Supplier source");
    workspace.jdk_sources = JdkSourceDomainState::ready_from_tree("17", jdk_directory.path())
        .expect("JDK source domain");
    workspace
        .jdk_sources
        .apply_to_context(&mut workspace.context);

    let dependency_directory = tempdir().expect("dependency source root");
    let relative = "dep/External.java";
    let source = concat!(
        "package dep;\n",
        "import java.util.function.Supplier;\n",
        "public class External { Supplier supplier; }\n",
    );
    let path = dependency_directory.path().join(relative);
    fs::create_dir_all(path.parent().expect("dependency package")).expect("dependency package");
    fs::write(&path, source).expect("dependency source");
    let root = DefinitionDependencySourceRoot {
        root_id: "dependency-source-fixture".to_owned(),
        report_prefix: "dependency/minecraft/main/pipeline".to_owned(),
        source_set: "dependency:minecraft:main".to_owned(),
        canonical_absolute_path: dunce::canonicalize(dependency_directory.path())
            .expect("canonical dependency source root"),
    };
    let request =
        dependency_request_at(&workspace, &root, relative, source, 9, "Supplier supplier");
    let engine = DefinitionAtPositionEngine::new_with_dependency_source_roots(
        workspace,
        Some(dependency_type("dep.External")),
        None,
        vec![root],
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("dependency-source engine");

    let result = engine
        .analyze(&request, &CancellationToken::new())
        .expect("dependency-to-JDK definition");

    assert_eq!(result.outcome, DefinitionAtPositionOutcome::Success);
    assert_eq!(
        result.symbols[0].canonical_selector(),
        "java.util.function.Supplier"
    );
    assert_eq!(
        result.definitions[0].identifier_span.resolver_id,
        "jdk-source"
    );
    assert!(
        !result
            .diagnostics
            .iter()
            .any(|diagnostic| { diagnostic.code == "java.inaccessible-source-set-reference" })
    );
}

#[cfg(windows)]
#[test]
fn dependency_source_request_accepts_a_file_beyond_legacy_windows_max_path() {
    let (_workspace_directory, workspace) = workspace_from_sources(&[]);
    let dependency_directory = tempdir().expect("dependency source root");
    let canonical_root =
        dunce::canonicalize(dependency_directory.path()).expect("canonical dependency source root");
    let directory_part = ["long-dependency-segment"; 12].join("/");
    let relative = format!("{directory_part}/LongDependency.java");
    let source = concat!(
        "package deep;\n",
        "public class LongDependency { LongDependency self; }\n",
    );
    let verbatim_root =
        fs::canonicalize(dependency_directory.path()).expect("verbatim dependency source root");
    let path = verbatim_root.join(&relative);
    assert!(
        path.to_string_lossy().len() > 260,
        "fixture must cross the legacy Windows path boundary: {}",
        path.display()
    );
    fs::create_dir_all(path.parent().expect("long dependency package"))
        .expect("long dependency package");
    fs::write(&path, source).expect("long dependency source");
    let root = DefinitionDependencySourceRoot {
        root_id: "dependency-source-long-path".to_owned(),
        report_prefix: "dependency/fixture".to_owned(),
        source_set: "dependency:fixture".to_owned(),
        canonical_absolute_path: canonical_root,
    };
    let request = dependency_request_at(
        &workspace,
        &root,
        &relative,
        source,
        11,
        "LongDependency self",
    );
    let engine = DefinitionAtPositionEngine::new_with_dependency_source_roots(
        workspace,
        None,
        None,
        vec![root],
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("long dependency-source engine");

    let result = engine
        .analyze(&request, &CancellationToken::new())
        .expect("long dependency-source definition");

    assert_eq!(result.outcome, DefinitionAtPositionOutcome::Success);
    assert_eq!(
        result.symbols[0].canonical_selector(),
        "deep.LongDependency"
    );
}

#[test]
fn interaction_map_accepts_only_exact_acquired_dependency_source_authority() {
    let (_workspace_directory, workspace) = workspace();
    let dependency_directory = tempdir().expect("dependency source root");
    let relative = "dep/External.java";
    let source = "package dep; public class External { int value; }\n";
    let path = dependency_directory.path().join(relative);
    fs::create_dir_all(path.parent().expect("dependency package")).expect("dependency package");
    fs::write(&path, source).expect("dependency source");
    let root = DefinitionDependencySourceRoot {
        root_id: "dependency-source-fixture".to_owned(),
        report_prefix: "dependency/fixture".to_owned(),
        source_set: "dependency:fixture".to_owned(),
        canonical_absolute_path: dunce::canonicalize(dependency_directory.path())
            .expect("canonical dependency source root"),
    };
    let workspace_fingerprint = definition_workspace_fingerprint(&workspace.context, None)
        .expect("fixture workspace fingerprint");
    let document = DefinitionDocumentInput {
        address: contributed_address("dependency-source", &root.root_id, relative),
        root_id: root.root_id.clone(),
        root_relative_path: relative.to_owned(),
        report_path: format!("{}/{relative}", root.report_prefix),
        source_set: root.source_set.clone(),
        text: source.to_owned(),
        content_hash: blake3_content_hash(source),
        disk_content_hash: Some(blake3_content_hash(source)),
    };
    let request = JavaInteractionMapRequest::new(
        71,
        3,
        DefinitionWorkspaceIdentityInput {
            branch: workspace.context.branch.clone(),
            classpath_mode: workspace.context.classpath_mode,
            source_roots: workspace.context.source_roots.clone(),
            classpath_fingerprint: workspace.context.classpath_fingerprint.clone(),
            dependency_index_identity: None,
            workspace_fingerprint,
            workspace_generation: 9,
        },
        document,
    );
    request
        .validate()
        .expect("portable dependency-source request");
    let engine = DefinitionAtPositionEngine::new_with_dependency_source_roots(
        workspace,
        None,
        None,
        vec![root],
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("dependency-source engine");

    let result = engine
        .analyze_interaction_map(&request, &CancellationToken::new())
        .expect("dependency-source interaction map");

    assert_eq!(result.outcome, JavaInteractionMapOutcome::Success);
    assert_eq!(result.document.root_id, "dependency-source-fixture");
    assert!(
        result
            .regions
            .iter()
            .any(|region| region.semantic_kind == "java-class-declaration")
    );

    let mut forged = request;
    forged.request_id += 1;
    forged.document.report_path = "dependency/other/dep/External.java".to_owned();
    let rejected = engine
        .analyze_interaction_map(&forged, &CancellationToken::new())
        .expect("forged request remains a typed result");
    assert_eq!(rejected.outcome, JavaInteractionMapOutcome::InvalidRequest);
    assert!(rejected.diagnostics.iter().any(|diagnostic| {
        diagnostic
            .message
            .contains("report path does not match the resolved source file")
    }));
}

#[test]
fn usage_at_position_returns_persistent_addressable_project_references() {
    let use_source = "package q; import p.A; class Use { A first; A second; }\n";
    let other_source = "package r; import p.A; class Other { A value; }\n";
    let (_directory, workspace) = workspace_from_sources(&[
        ("p/A.java", "package p; public class A {}\n"),
        ("q/Use.java", use_source),
        ("r/Other.java", other_source),
    ]);
    let engine = DefinitionAtPositionEngine::new(
        workspace.clone(),
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("usage engine");
    let mut definition_request = request_at(&workspace, "q/Use.java", use_source, 1, "A first");
    definition_request.document.disk_content_hash =
        Some(definition_request.document.content_hash.clone());
    let usage_request = usage_request(definition_request.clone());

    let definition = engine
        .analyze_with_telemetry(&definition_request, &CancellationToken::new())
        .expect("definition result");
    assert_eq!(
        definition.result.outcome,
        DefinitionAtPositionOutcome::Success
    );
    let usages = engine
        .analyze_usages_with_telemetry(&usage_request, &CancellationToken::new())
        .expect("usage result");

    assert_eq!(usages.result.outcome, UsageAtPositionOutcome::Success);
    assert_eq!(usages.result.targets[0].canonical_selector(), "p.A");
    assert!(usages.telemetry.resolution_cache_hits >= 1);
    assert!(usages.telemetry.usage_index_build_micros > 0);
    assert_eq!(usages.telemetry.usage_index_cache_hits, 0);
    let paths = usages
        .result
        .usages
        .iter()
        .map(|usage| usage.span.report_path.as_str())
        .collect::<BTreeSet<_>>();
    assert!(paths.contains("source/p/A.java"));
    assert!(paths.contains("source/q/Use.java"));
    assert!(paths.contains("source/r/Other.java"));
    assert!(usages.result.usages.iter().all(|usage| {
        usage.span.resolver_id == "workspace"
            && usage.span.address.starts_with("workspace://")
            && usage.span.source_sha256.is_some()
    }));

    let repeated = engine
        .analyze_usages_with_telemetry(&usage_request, &CancellationToken::new())
        .expect("warm usage result");
    assert_eq!(repeated.result, usages.result);
    assert_eq!(repeated.telemetry.reparsed_files, 0);
    assert_eq!(repeated.telemetry.usage_index_build_micros, 0);
    assert_eq!(repeated.telemetry.usage_index_cache_hits, 1);
}

#[test]
fn concurrent_cold_requests_single_flight_one_resolution_surface() {
    let mut owned_sources = vec![
        (
            "p/A.java".to_owned(),
            "package p; public class A {}\n".to_owned(),
        ),
        (
            "q/Use.java".to_owned(),
            "package q; import p.A; class Use { A value; }\n".to_owned(),
        ),
    ];
    // Keep the first build in flight long enough for both request threads
    // to reach the single-flight gate deterministically on ordinary CI
    // machines without adding a test-only production hook.
    for index in 0..128 {
        owned_sources.push((
            format!("bulk/C{index}.java"),
            format!("package bulk; class C{index} {{ int value{index}; }}\n"),
        ));
    }
    let borrowed_sources = owned_sources
        .iter()
        .map(|(path, source)| (path.as_str(), source.as_str()))
        .collect::<Vec<_>>();
    let (_directory, workspace) = workspace_from_sources(&borrowed_sources);
    let engine = DefinitionAtPositionEngine::new(
        workspace.clone(),
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("definition engine");
    let request = request_at(
        &workspace,
        "q/Use.java",
        "package q; import p.A; class Use { A value; }\n",
        1,
        "A value",
    );
    let ready = Barrier::new(3);

    thread::scope(|scope| {
        let first = scope.spawn(|| {
            ready.wait();
            engine.analyze(&request, &CancellationToken::new())
        });
        let second = scope.spawn(|| {
            ready.wait();
            engine.analyze(&request, &CancellationToken::new())
        });
        ready.wait();
        assert_eq!(
            first
                .join()
                .expect("first request thread")
                .expect("first request")
                .outcome,
            DefinitionAtPositionOutcome::Success
        );
        assert_eq!(
            second
                .join()
                .expect("second request thread")
                .expect("second request")
                .outcome,
            DefinitionAtPositionOutcome::Success
        );
    });

    let resolution_cache = engine
        .resolution_cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    assert_eq!(resolution_cache.entries.len(), 1);
    assert_eq!(resolution_cache.misses, 1);
    assert_eq!(resolution_cache.hits, 1);
    drop(resolution_cache);
    let facts = engine.cache_snapshot();
    assert_eq!(facts.misses, u64::try_from(workspace.files.len()).unwrap());
}

#[test]
fn usage_at_position_replaces_only_the_current_disk_file_with_an_unsaved_overlay() {
    let disk_source = "package q; import p.A; class Use { A diskFirst; A diskSecond; }\n";
    let overlay_source = "package q; import p.A; class Use { A overlayOnly; }\n";
    let other_source = "package r; import p.A; class Other { A retained; }\n";
    let (_directory, workspace) = workspace_from_sources(&[
        ("p/A.java", "package p; public class A {}\n"),
        ("q/Use.java", disk_source),
        ("r/Other.java", other_source),
    ]);
    let engine = DefinitionAtPositionEngine::new(
        workspace.clone(),
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("usage engine");
    let mut definition_request =
        request_at(&workspace, "q/Use.java", overlay_source, 1, "A overlayOnly");
    definition_request.document.disk_content_hash = Some(blake3_content_hash(disk_source));
    let usage_request = usage_request(definition_request);

    let usages = engine
        .analyze_usages_with_telemetry(&usage_request, &CancellationToken::new())
        .expect("overlay usage result");

    assert_eq!(usages.result.outcome, UsageAtPositionOutcome::Success);
    assert_eq!(usages.result.targets[0].canonical_selector(), "p.A");
    let overlay_hash = blake3_content_hash(overlay_source);
    let current_document_usages = usages
        .result
        .usages
        .iter()
        .filter(|usage| usage.span.report_path == "source/q/Use.java")
        .collect::<Vec<_>>();
    assert_ne!(current_document_usages.len(), 0);
    assert!(
        current_document_usages
            .iter()
            .all(|usage| usage.span.source_hash == overlay_hash)
    );
    assert!(
        usages
            .result
            .usages
            .iter()
            .any(|usage| usage.span.report_path == "source/r/Other.java")
    );
}

fn dependency_type(qualified_name: &str) -> DependencyJavaSymbolIndexBody {
    let (owner, name) = qualified_name
        .rsplit_once('.')
        .expect("dependency type package");
    let path = format!(
        "dependency/minecraft/main/pipeline/{}.java",
        qualified_name.replace('.', "/")
    );
    let span = JavaSourceSpanOutput {
        path,
        source_set: "dependency:minecraft:main".to_owned(),
        source_hash: "blake3:dependency-source".to_owned(),
        start_byte: 0,
        end_byte: 1,
        start_line: 1,
        start_column: 1,
        end_line: 1,
        end_column: 2,
    };
    DependencyJavaSymbolIndexBody::new(
        vec![JavaSymbolDefinitionOutput {
            symbol: JavaSymbolIdentityOutput {
                kind: JavaSymbolKind::Class,
                owner: owner.to_owned(),
                name: name.to_owned(),
                descriptor: None,
                qualified_name: qualified_name.to_owned(),
            },
            identifier_span: span.clone(),
            declaration_span: span,
            confidence: ResolutionConfidence::Resolved,
        }],
        Vec::new(),
        Vec::new(),
    )
}

#[test]
fn warm_engine_reuses_unchanged_file_facts_and_matches_direct_result() {
    let (_directory, workspace) = workspace();
    let text = fs::read_to_string(&workspace.files[1].absolute_path).expect("usage source");
    let request = request(&workspace, &text, 3);
    let direct = analyze_definition_at_position(&workspace, &request, None).expect("direct result");
    let engine = DefinitionAtPositionEngine::new(
        workspace,
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("engine");
    let cold = engine
        .analyze_with_telemetry(&request, &CancellationToken::new())
        .expect("cold result");
    let warm = engine
        .analyze_with_telemetry(&request, &CancellationToken::new())
        .expect("warm result");

    assert_eq!(cold.result, direct);
    assert_eq!(warm.result, direct);
    assert_eq!(cold.telemetry.reparsed_files, 2);
    assert_eq!(warm.telemetry.reparsed_files, 0);
    assert_eq!(warm.telemetry.fact_cache_hits, 0);
    assert_eq!(warm.telemetry.resolution_cache_hits, 1);
}

#[test]
fn current_overlay_resolves_without_mutating_the_disk_snapshot() {
    let disk_source = "package q; class Use {}\n";
    let overlay_source = "package q; import p.A; class Use { A overlayValue; }\n";
    let (_directory, workspace) = workspace_from_sources(&[
        ("p/A.java", "package p; public class A {}\n"),
        ("q/Use.java", disk_source),
    ]);
    let target = workspace.files[1].absolute_path.clone();
    let disk_before = fs::read(&target).expect("disk snapshot before analysis");
    let mut request = request_at(
        &workspace,
        "q/Use.java",
        overlay_source,
        2,
        "A overlayValue",
    );
    request.document.disk_content_hash = Some(blake3_content_hash(disk_source));
    assert_ne!(
        request.document.content_hash,
        request
            .document
            .disk_content_hash
            .clone()
            .expect("disk hash")
    );
    let engine = DefinitionAtPositionEngine::new(
        workspace,
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("engine");

    let output = engine
        .analyze_with_telemetry(&request, &CancellationToken::new())
        .expect("overlay analysis");

    assert_eq!(output.result.outcome, DefinitionAtPositionOutcome::Success);
    assert_eq!(output.result.symbols[0].canonical_selector(), "p.A");
    assert_eq!(
        output.result.document.content_hash,
        blake3_content_hash(overlay_source)
    );
    assert_eq!(
        output.result.document.disk_content_hash.as_deref(),
        Some(blake3_content_hash(disk_source).as_str())
    );
    assert_eq!(
        fs::read(&target).expect("disk snapshot after analysis"),
        disk_before
    );
}

#[test]
fn stale_disk_hash_is_a_typed_rejection_with_retry_recovery() {
    let (_directory, workspace) = workspace();
    let target = workspace.files[1].absolute_path.clone();
    let captured = fs::read_to_string(&target).expect("captured disk source");
    let mut request = request_at(&workspace, "q/Use.java", &captured, 3, "A value");
    request.document.disk_content_hash = Some(blake3_content_hash(&captured));
    fs::write(&target, "package q; class Use { int changed; }\n")
        .expect("change disk after capture");
    let engine = DefinitionAtPositionEngine::new(
        workspace,
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("engine");

    let output = engine
        .analyze_with_telemetry(&request, &CancellationToken::new())
        .expect("typed stale result");

    assert_eq!(
        output.result.outcome,
        DefinitionAtPositionOutcome::StaleDocument
    );
    assert_eq!(output.result.status(), 4);
    assert_eq!(output.result.symbols.len(), 0);
    assert_eq!(output.result.definitions.len(), 0);
    assert_eq!(output.result.recovery_actions.len(), 1);
    assert_eq!(
        output.result.recovery_actions[0].kind,
        DefinitionRecoveryActionKind::Retry
    );
    assert_eq!(output.telemetry.reparsed_files, 0);
    assert_eq!(output.telemetry.cache.entries, 0);
}

#[test]
fn warm_engine_matches_direct_resolution_for_chained_fields_and_methods() {
    let use_source = concat!(
        "package q;\n",
        "import p.Root;\n",
        "class Use {\n",
        "    void use(Root root) {\n",
        "        int field = root.middle.leaf.value;\n",
        "        int method = root.middle().leaf().finish();\n",
        "    }\n",
        "}\n",
    );
    let (_directory, workspace) = workspace_from_sources(&[
        (
            "p/Leaf.java",
            "package p; public class Leaf { public int value; public int finish() { return 1; } }\n",
        ),
        (
            "p/Middle.java",
            "package p; public class Middle { public Leaf leaf; public Leaf leaf() { return leaf; } }\n",
        ),
        (
            "p/Root.java",
            "package p; public class Root { public Middle middle; public Middle middle() { return middle; } }\n",
        ),
        ("q/Use.java", use_source),
    ]);
    let field_request = request_at(&workspace, "q/Use.java", use_source, 7, "value;");
    let method_request = request_at(&workspace, "q/Use.java", use_source, 7, "finish();");
    let direct_field = analyze_definition_at_position(&workspace, &field_request, None)
        .expect("direct chained field");
    let direct_method = analyze_definition_at_position(&workspace, &method_request, None)
        .expect("direct chained method");
    let engine = DefinitionAtPositionEngine::new(
        workspace,
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("engine");
    let cold_field = engine
        .analyze_with_telemetry(&field_request, &CancellationToken::new())
        .expect("cold chained field");
    let warm_field = engine
        .analyze_with_telemetry(&field_request, &CancellationToken::new())
        .expect("warm chained field");
    let warm_method = engine
        .analyze_with_telemetry(&method_request, &CancellationToken::new())
        .expect("warm chained method");

    assert_eq!(cold_field.result, direct_field);
    assert_eq!(warm_field.result, direct_field);
    assert_eq!(warm_method.result, direct_method);
    assert_eq!(
        warm_field.result.symbols[0].canonical_selector(),
        "p.Leaf value"
    );
    assert_eq!(
        warm_method.result.symbols[0].canonical_selector(),
        "p.Leaf finish()I"
    );
    assert_eq!(warm_field.telemetry.reparsed_files, 0);
    assert_eq!(warm_field.telemetry.fact_cache_hits, 0);
    assert_eq!(warm_field.telemetry.resolution_cache_hits, 1);
    assert_eq!(warm_method.telemetry.reparsed_files, 0);
    assert_eq!(warm_method.telemetry.fact_cache_hits, 0);
    assert_eq!(warm_method.telemetry.resolution_cache_hits, 1);
}

#[test]
fn ready_dependency_definition_is_addressable_and_complete() {
    let source = concat!(
        "package q;\n",
        "import net.minecraft.core.BlockPos;\n",
        "class Use { BlockPos value; }\n",
    );
    let (directory, workspace) = workspace_from_sources(&[("q/Use.java", source)]);
    let identity = "dependency-ready";
    let mut request = request_at(&workspace, "q/Use.java", source, 8, "BlockPos value");
    use_dependency_identity(&workspace, &mut request, identity);
    let dependency_source = "B";
    let dependency_root = directory.path().join("dependency-source");
    let dependency_relative = "net/minecraft/core/BlockPos.java";
    let dependency_path = dependency_root.join(dependency_relative);
    fs::create_dir_all(dependency_path.parent().expect("dependency parent"))
        .expect("dependency parent");
    fs::write(&dependency_path, dependency_source).expect("dependency source");
    let mut dependencies = dependency_type("net.minecraft.core.BlockPos");
    for definition in &mut dependencies.definitions {
        definition.identifier_span.source_hash = blake3_content_hash(dependency_source);
        definition.declaration_span.source_hash = blake3_content_hash(dependency_source);
    }
    let engine = DefinitionAtPositionEngine::new_with_dependency_source_roots(
        workspace,
        Some(dependencies),
        Some(dependency_index(
            DependencySymbolIndexProbeStatus::Ready,
            SymbolQueryCompleteness::Complete,
            identity,
        )),
        vec![DefinitionDependencySourceRoot {
            root_id: "dependency-source-0".to_owned(),
            report_prefix: "dependency/minecraft/main/pipeline".to_owned(),
            source_set: "dependency:minecraft:main".to_owned(),
            canonical_absolute_path: dependency_root,
        }],
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("engine");

    let result = engine
        .analyze(&request, &CancellationToken::new())
        .expect("dependency definition");

    assert_eq!(result.outcome, DefinitionAtPositionOutcome::Success);
    assert_eq!(result.status(), 0);
    assert_eq!(
        result.symbols[0].canonical_selector(),
        "net.minecraft.core.BlockPos"
    );
    assert_eq!(
        result.definitions[0].identifier_span.resolver_id,
        "dependency-source"
    );
    assert_eq!(
        result.definitions[0].identifier_span.root_id,
        "dependency-source-0"
    );
    assert_eq!(
        result.definitions[0].identifier_span.root_relative_path,
        dependency_relative
    );
    assert_eq!(
        result.definitions[0].identifier_span.address,
        "dependency-source://dependency-source-0/net/minecraft/core/BlockPos.java"
    );
    assert_eq!(
        result.definitions[0].identifier_span.source_sha256,
        Some(sha256_content_hash(dependency_source))
    );
    assert_eq!(result.completeness, SymbolQueryCompleteness::Complete);
    assert_eq!(result.recovery_actions.len(), 0);
    assert_eq!(
        result.dependency_index.as_ref().map(|index| index.status),
        Some(DependencySymbolIndexProbeStatus::Ready)
    );
}

#[test]
fn missing_and_stale_dependency_indexes_preserve_local_results_and_recovery() {
    for status in [
        DependencySymbolIndexProbeStatus::Missing,
        DependencySymbolIndexProbeStatus::Stale,
    ] {
        let (_directory, workspace) = workspace();
        let text = fs::read_to_string(&workspace.files[1].absolute_path).expect("usage source");
        let identity = format!("dependency-{status:?}");
        let mut request = request_at(&workspace, "q/Use.java", &text, 9, "A value");
        use_dependency_identity(&workspace, &mut request, &identity);
        let engine = DefinitionAtPositionEngine::new(
            workspace,
            None,
            Some(dependency_index(
                status,
                SymbolQueryCompleteness::Incomplete,
                &identity,
            )),
            DefinitionAtPositionEngineLimits::default(),
        )
        .expect("engine");

        let result = engine
            .analyze(&request, &CancellationToken::new())
            .expect("incomplete dependency result");

        assert_eq!(result.outcome, DefinitionAtPositionOutcome::Success);
        assert_eq!(result.symbols[0].canonical_selector(), "p.A");
        assert_eq!(result.completeness, SymbolQueryCompleteness::Incomplete);
        assert_eq!(result.status(), 5);
        assert_eq!(
            result.dependency_index.as_ref().map(|index| index.status),
            Some(status)
        );
        assert!(
            result.recovery_actions.iter().any(|action| {
                action.kind == DefinitionRecoveryActionKind::RefreshDependencyIndex
            })
        );
        assert!(result.recovery_actions.iter().any(|action| {
            action.kind == DefinitionRecoveryActionKind::AcquireDependencySources
        }));
    }
}

#[test]
fn changed_file_invalidates_only_its_fact_and_generation_clears_all() {
    let (_directory, workspace) = workspace();
    let text = fs::read_to_string(&workspace.files[1].absolute_path).expect("usage source");
    let first = request(&workspace, &text, 4);
    let engine = DefinitionAtPositionEngine::new(
        workspace.clone(),
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("engine");
    engine
        .analyze(&first, &CancellationToken::new())
        .expect("prime cache");
    fs::write(
        &workspace.files[0].absolute_path,
        "package p; public class A { int changed; }\n",
    )
    .expect("change one source");
    let changed = engine
        .analyze_with_telemetry(&first, &CancellationToken::new())
        .expect("changed analysis");
    assert_eq!(changed.telemetry.reparsed_files, 1);
    assert_eq!(changed.telemetry.fact_cache_hits, 1);

    assert!(
        engine
            .replace_workspace_generation(5)
            .expect("new generation")
    );
    let next = request(&workspace, &text, 5);
    let replaced = engine
        .analyze_with_telemetry(&next, &CancellationToken::new())
        .expect("replacement analysis");
    assert_eq!(replaced.telemetry.reparsed_files, 2);
}

#[test]
fn cache_limits_evict_without_losing_correctness() {
    let (_directory, workspace) = workspace();
    let text = fs::read_to_string(&workspace.files[1].absolute_path).expect("usage source");
    let request = request(&workspace, &text, 1);
    let engine = DefinitionAtPositionEngine::new(
        workspace,
        None,
        None,
        DefinitionAtPositionEngineLimits {
            max_fact_entries: 1,
            max_fact_bytes: 1024 * 1024,
        },
    )
    .expect("engine");
    let result = engine
        .analyze_with_telemetry(&request, &CancellationToken::new())
        .expect("bounded analysis");
    assert_eq!(result.result.outcome, DefinitionAtPositionOutcome::Success);
    assert_eq!(result.telemetry.cache.entries, 1);
    assert!(result.telemetry.cache.evictions >= 1);
}

#[test]
fn resolution_surface_cache_is_content_keyed_and_bounded() {
    let (_directory, workspace) = workspace_from_sources(&[
        ("p/A.java", "package p; public class A {}\n"),
        ("q/Use.java", "package q; class Use {}\n"),
    ]);
    let overlays = [
        "package q; import p.A; class Use { A value0; }\n",
        "package q; import p.A; class Use { A value1; }\n",
        "package q; import p.A; class Use { A value2; }\n",
    ];
    let requests = overlays
        .iter()
        .enumerate()
        .map(|(index, text)| {
            request_at(
                &workspace,
                "q/Use.java",
                text,
                12,
                &format!("A value{index}"),
            )
        })
        .collect::<Vec<_>>();
    let engine = DefinitionAtPositionEngine::new(
        workspace,
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("engine");

    for request in &requests {
        let output = engine
            .analyze_with_telemetry(request, &CancellationToken::new())
            .expect("overlay analysis");
        assert_eq!(output.result.outcome, DefinitionAtPositionOutcome::Success);
        assert!(
            output.telemetry.resolution_cache_entries
                <= DEFAULT_DEFINITION_ENGINE_MAX_RESOLUTION_SURFACES as u64
        );
    }
    let evicted = engine
        .analyze_with_telemetry(&requests[0], &CancellationToken::new())
        .expect("evicted overlay analysis");

    assert_eq!(evicted.telemetry.resolution_cache_hits, 0);
    assert_eq!(evicted.telemetry.resolution_cache_misses, 1);
    assert_eq!(
        evicted.telemetry.resolution_cache_entries,
        DEFAULT_DEFINITION_ENGINE_MAX_RESOLUTION_SURFACES as u64
    );
}
