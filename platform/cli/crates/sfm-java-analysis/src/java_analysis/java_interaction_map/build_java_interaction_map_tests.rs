use super::super::JAVA_INTERACTION_MAP_DEFAULT_MAX_ENCODED_BYTES;
use super::super::JAVA_INTERACTION_MAP_DEFAULT_MAX_INVENTORY_FILES;
use super::super::JAVA_INTERACTION_MAP_SCHEMA;
use super::super::JavaInteractionClassificationStatus;
use super::super::JavaInteractionExceptionEffect;
use super::super::JavaInteractionFileState;
use super::super::JavaInteractionMapOutcome;
use super::super::JavaInteractionMapRequest;
use super::super::JavaInteractionMapResult;
use super::super::JavaInteractionReciprocityStatus;
use super::super::locate_interaction_region::region_text;
use super::super::test_fixtures::fixture;
use crate::cancellation::CancellationToken;
use crate::java_analysis::DefinitionAtPositionEngine;
use crate::java_analysis::DefinitionAtPositionEngineLimits;
use crate::java_analysis::DefinitionAtPositionOutcome;
use crate::java_analysis::DefinitionAtPositionRequest;
use crate::java_analysis::DefinitionDocumentInput;
use crate::java_analysis::DefinitionTextPositionInput;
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
use crate::java_analysis::SymbolServerWorkspaceOutput;
use crate::java_analysis::UsageAtPositionOutcome;
use crate::java_analysis::UsageAtPositionRequest;
use crate::java_analysis::blake3_content_hash;
use crate::java_analysis::contributed_address;
use crate::java_analysis::definition_workspace_fingerprint;
use crate::java_analysis::sha256_content_hash;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::path::MAIN_SEPARATOR_STR;
use std::path::PathBuf;
use tempfile::TempDir;
use tempfile::tempdir;

fn semantic_matrix_fixture() -> (TempDir, JavaSourceWorkspace, JavaInteractionMapRequest) {
    let source_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../sfm")
        .join("tests")
        .join("java_analysis")
        .join("interaction_map_scenarios")
        .join("semantic_matrix")
        .join("source");
    let canonical_root = dunce::canonicalize(&source_root).expect("semantic matrix root");
    let relative_paths = [
        "ca/teamdman/sfm/LexerAdapter.java",
        "ca/teamdman/sfm/LocalizationEntry.java",
        "ca/teamdman/sfm/Mod.java",
    ];
    let files = relative_paths
        .into_iter()
        .map(|relative| JavaSourceFile {
            absolute_path: canonical_root.join(relative.replace('/', MAIN_SEPARATOR_STR)),
            root_id: "semantic-matrix".to_owned(),
            root_relative_path: relative.to_owned(),
            report_path: format!("scenario/{relative}"),
            source_set: "main".to_owned(),
            source_override: None,
        })
        .collect::<Vec<_>>();
    let jdk_directory = write_semantic_matrix_jdk_sources();
    let mut context = JavaAnalysisContextOutput {
        branch: "1.19.2".to_owned(),
        minecraft_version: "1.19.2".to_owned(),
        java_release: "17".to_owned(),
        jdk: "fixture".to_owned(),
        source_roots: vec![JavaSourceRootOutput {
            id: "semantic-matrix".to_owned(),
            source_set: "main".to_owned(),
            path: "scenario".to_owned(),
            kind: JavaSourceRootKind::Custom,
            exists: true,
        }],
        source_sets: vec![JavaSourceSetOutput {
            id: "main".to_owned(),
            visible_source_sets: vec!["main".to_owned()],
        }],
        source_exclusions: Vec::new(),
        classpath_mode: JavaClasspathMode::Isolated,
        classpath_fingerprint: format!("blake3:{}", "3".repeat(64)),
        parser_fingerprint: "arborium-java/2.18.1".to_owned(),
        index_fingerprint: format!("blake3:{}", "4".repeat(64)),
    };
    let jdk_sources = JdkSourceDomainState::ready_from_tree("17", jdk_directory.path())
        .expect("fixture JDK source domain");
    jdk_sources.apply_to_context(&mut context);
    let workspace_fingerprint =
        definition_workspace_fingerprint(&context, None).expect("workspace fingerprint");
    let workspace_identity = DefinitionWorkspaceIdentityInput {
        branch: context.branch.clone(),
        classpath_mode: context.classpath_mode,
        source_roots: context.source_roots.clone(),
        classpath_fingerprint: context.classpath_fingerprint.clone(),
        dependency_index_identity: None,
        workspace_fingerprint,
        workspace_generation: 12,
    };
    let document_file = files
        .iter()
        .find(|file| file.root_relative_path.ends_with("LexerAdapter.java"))
        .expect("LexerAdapter fixture");
    let text = fs::read_to_string(&document_file.absolute_path).expect("LexerAdapter fixture text");
    let request = JavaInteractionMapRequest::new(
        41,
        7,
        workspace_identity,
        DefinitionDocumentInput {
            address: contributed_address(
                "workspace",
                &document_file.root_id,
                &document_file.root_relative_path,
            ),
            root_id: document_file.root_id.clone(),
            root_relative_path: document_file.root_relative_path.clone(),
            report_path: document_file.report_path.clone(),
            source_set: document_file.source_set.clone(),
            text: text.clone(),
            content_hash: sha256_content_hash(&text),
            disk_content_hash: Some(blake3_content_hash(&text)),
        },
    );
    let workspace = JavaSourceWorkspace {
        context,
        root_authorities: vec![JavaSourceRootAuthority {
            root_id: "semantic-matrix".to_owned(),
            source_set: "main".to_owned(),
            canonical_absolute_path: canonical_root,
            report_root_path: "scenario".to_owned(),
        }],
        files,
        diagnostics: Vec::new(),
        classpath_entries: Vec::new(),
        jdk_sources,
    };
    (jdk_directory, workspace, request)
}

fn write_semantic_matrix_jdk_sources() -> TempDir {
    let jdk_directory = tempdir().expect("fixture JDK source tree");
    for (relative, source) in [
        (
            "java.base/java/lang/String.java",
            "package java.lang; public final class String {}\n",
        ),
        (
            "java.base/java/io/Serializable.java",
            "package java.io; public interface Serializable {}\n",
        ),
        (
            "java.base/java/io/Serial.java",
            "package java.io; public @interface Serial {}\n",
        ),
        (
            "java.base/java/io/IOException.java",
            "package java.io; public class IOException {}\n",
        ),
        (
            "java.base/java/lang/StringBuilder.java",
            concat!(
                "package java.lang;\n",
                "import java.io.IOException;\n",
                "public final class StringBuilder { IOException value; }\n",
            ),
        ),
    ] {
        let path = jdk_directory
            .path()
            .join(relative.replace('/', MAIN_SEPARATOR_STR));
        fs::create_dir_all(path.parent().expect("JDK source parent")).expect("JDK source parent");
        fs::write(path, source).expect("JDK source fixture");
    }
    jdk_directory
}

#[test]
fn encoded_budget_preserves_document_regions_before_inventory() {
    let (_jdk_directory, workspace, mut request) = semantic_matrix_fixture();
    let engine = DefinitionAtPositionEngine::new(
        workspace,
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("semantic matrix engine");

    request.window.max_inventory_files = 1;
    let one_inventory = engine
        .analyze_interaction_map(&request, &CancellationToken::new())
        .expect("one-inventory interaction map");
    assert!(one_inventory.page.next_region_offset.is_none());
    assert!(one_inventory.page.next_inventory_offset.is_some());

    request.window.max_inventory_files = JAVA_INTERACTION_MAP_DEFAULT_MAX_INVENTORY_FILES;
    request.window.max_encoded_bytes = one_inventory.page.encoded_bytes;
    let bounded = engine
        .analyze_interaction_map(&request, &CancellationToken::new())
        .expect("inventory-bounded interaction map");
    assert_eq!(bounded.regions, one_inventory.regions);
    assert!(bounded.page.next_region_offset.is_none());
    assert_eq!(bounded.files.len(), 1);
    assert!(bounded.page.next_inventory_offset.is_some());
}

#[test]
fn semantic_map_classifies_fixture_syntax_and_reciprocal_symbols() {
    let (_directory, workspace, request) = fixture();
    let engine = DefinitionAtPositionEngine::new(
        workspace,
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("engine");
    let output = engine
        .analyze_interaction_map_with_telemetry(&request, &CancellationToken::new())
        .expect("interaction map");
    let result = output.result;
    assert_eq!(result.schema, JAVA_INTERACTION_MAP_SCHEMA);
    assert_eq!(result.outcome, JavaInteractionMapOutcome::Success);
    let kinds = result
        .regions
        .iter()
        .map(|region| region.semantic_kind.as_str())
        .collect::<BTreeSet<_>>();
    for required in [
        "java-import",
        "java-annotation",
        "java-modifiers",
        "java-class-declaration",
        "java-field-declaration",
        "java-method-declaration",
        "java-parameter-declaration",
        "java-signature",
        "java-body",
        "java-delimiter",
        "java-statement",
        "java-punctuation",
        "java-operator",
        "java-literal",
        "java-comment",
        "java-qualified-name",
    ] {
        assert!(kinds.contains(required), "missing semantic kind {required}");
    }
    assert!(
        result
            .outlinks
            .iter()
            .any(|link| link.relation_kind == "matching-delimiter")
    );
    for relation in [
        "containing-region",
        "child-region",
        "signature",
        "body",
        "statement",
        "path",
    ] {
        assert!(
            result
                .outlinks
                .iter()
                .any(|link| link.relation_kind == relation),
            "missing structural relation {relation}"
        );
    }
    assert!(
        result
            .outlinks
            .iter()
            .any(|link| link.relation_kind == "definition")
    );
    assert_ne!(result.reciprocity.len(), 0);
    assert!(
        result
            .reciprocity
            .iter()
            .all(|edge| edge.status == JavaInteractionReciprocityStatus::Verified)
    );
    assert!(
        result
            .classifications
            .iter()
            .all(|classification| classification.status
                != JavaInteractionClassificationStatus::Unclassified)
    );
    assert!(result.page.encoded_bytes <= JAVA_INTERACTION_MAP_DEFAULT_MAX_ENCODED_BYTES);
}

#[test]
fn semantic_map_accepts_an_addressed_jdk_document_without_eager_workspace_admission() {
    let (_jdk_directory, workspace, base_request) = semantic_matrix_fixture();
    let jdk_root = workspace
        .context
        .source_roots
        .iter()
        .find(|root| root.kind == JavaSourceRootKind::Jdk && root.exists)
        .expect("managed JDK source root");
    let relative = "java.base/java/lang/String.java";
    let file = workspace
        .jdk_sources
        .addressed_source_file(&jdk_root.id, relative)
        .expect("addressed JDK source lookup")
        .expect("addressed JDK source");
    let served = SymbolServerWorkspaceOutput::from_workspace(&workspace, None, 12)
        .expect("served workspace with managed JDK root");
    let served_root = served
        .managed_source_roots
        .iter()
        .find(|root| root.root_id == file.root_id)
        .expect("served managed JDK root");
    assert_eq!(
        served_root.report_prefix.as_deref(),
        file.report_path.strip_suffix(&format!("/{relative}"))
    );
    assert!(
        workspace.files.iter().all(|workspace_file| {
            workspace_file.root_id != file.root_id
                || workspace_file.root_relative_path != file.root_relative_path
        }),
        "managed JDK source must remain outside the eager workspace inventory"
    );
    let text = fs::read_to_string(&file.absolute_path).expect("JDK source text");
    let request = JavaInteractionMapRequest::new(
        42,
        8,
        base_request.workspace,
        DefinitionDocumentInput {
            address: contributed_address("jdk-source", &file.root_id, relative),
            root_id: file.root_id.clone(),
            root_relative_path: relative.to_owned(),
            report_path: file.report_path.clone(),
            source_set: file.source_set.clone(),
            text: text.clone(),
            content_hash: blake3_content_hash(&text),
            disk_content_hash: Some(blake3_content_hash(&text)),
        },
    );
    let engine = DefinitionAtPositionEngine::new(
        workspace,
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("semantic matrix engine");

    let result = engine
        .analyze_interaction_map(&request, &CancellationToken::new())
        .expect("JDK interaction map");

    assert_eq!(result.outcome, JavaInteractionMapOutcome::Success);
    assert_eq!(result.document.root_id, file.root_id);
    assert_eq!(result.document.root_relative_path, relative);
    assert!(
        result
            .regions
            .iter()
            .any(|region| region.semantic_kind == "java-class-declaration")
    );
    assert!(
        result
            .outlinks
            .iter()
            .any(|outlink| outlink.relation_kind == "definition")
    );

    assert_jdk_definition_and_references(&engine, &request, &text);
}

fn assert_jdk_definition_and_references(
    engine: &DefinitionAtPositionEngine,
    request: &JavaInteractionMapRequest,
    text: &str,
) {
    let string_offset = text.find("String").expect("String declaration");
    let string_column = text[..string_offset].chars().count() + 1;
    let definition_request = DefinitionAtPositionRequest::new(
        43,
        9,
        request.workspace.clone(),
        request.document.clone(),
        DefinitionTextPositionInput::from_line_column(
            text,
            1,
            string_column.try_into().expect("String column"),
        )
        .expect("String cursor"),
    );
    let definition = engine
        .analyze(&definition_request, &CancellationToken::new())
        .expect("JDK definition lookup");
    assert_eq!(definition.outcome, DefinitionAtPositionOutcome::Success);
    let references = engine
        .analyze_usages(
            &UsageAtPositionRequest::new(
                44,
                10,
                definition_request.workspace,
                definition_request.document,
                definition_request.position,
            ),
            &CancellationToken::new(),
        )
        .expect("JDK reference lookup");
    assert_eq!(references.outcome, UsageAtPositionOutcome::Success);
}

#[test]
fn addressed_jdk_document_seeds_its_own_unseen_import_definitions() {
    let (_jdk_directory, workspace, base_request) = semantic_matrix_fixture();
    let jdk_root = workspace
        .context
        .source_roots
        .iter()
        .find(|root| root.kind == JavaSourceRootKind::Jdk && root.exists)
        .expect("managed JDK source root");
    let relative = "java.base/java/lang/StringBuilder.java";
    let file = workspace
        .jdk_sources
        .addressed_source_file(&jdk_root.id, relative)
        .expect("addressed JDK source lookup")
        .expect("addressed JDK source");
    let text = fs::read_to_string(&file.absolute_path).expect("JDK source text");
    let request = JavaInteractionMapRequest::new(
        45,
        11,
        base_request.workspace,
        DefinitionDocumentInput {
            address: contributed_address("jdk-source", &file.root_id, relative),
            root_id: file.root_id.clone(),
            root_relative_path: relative.to_owned(),
            report_path: file.report_path.clone(),
            source_set: file.source_set.clone(),
            text: text.clone(),
            content_hash: blake3_content_hash(&text),
            disk_content_hash: Some(blake3_content_hash(&text)),
        },
    );
    let engine = DefinitionAtPositionEngine::new(
        workspace,
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("semantic matrix engine");

    let result = engine
        .analyze_interaction_map(&request, &CancellationToken::new())
        .expect("JDK interaction map");

    assert_eq!(result.outcome, JavaInteractionMapOutcome::Success);
    let import = result
        .regions
        .iter()
        .find(|region| region_text(&text, region) == Some("java.io.IOException"))
        .expect("full qualified import region");
    assert!(result.outlinks.iter().any(|outlink| {
        outlink.source_region_id == import.id && outlink.relation_kind == "definition"
    }));
    assert!(result.files.iter().any(|candidate| {
        candidate.resolver_id == "jdk-source"
            && candidate.root_relative_path == "java.base/java/io/IOException.java"
            && candidate.state == JavaInteractionFileState::Covered
    }));
    assert!(result.files.iter().any(|candidate| {
        candidate.resolver_id == "jdk-source"
            && candidate.root_id == file.root_id
            && candidate.root_relative_path == relative
            && candidate.state == JavaInteractionFileState::Covered
    }));
}

#[test]
fn semantic_matrix_has_strict_glyph_routes_exact_regressions_and_reciprocal_edges() {
    let (_jdk_directory, workspace, request) = semantic_matrix_fixture();
    let source = request.document.text.clone();
    let engine = DefinitionAtPositionEngine::new(
        workspace,
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("semantic matrix engine");
    let result = engine
        .analyze_interaction_map(&request, &CancellationToken::new())
        .expect("semantic matrix interaction map");
    assert_eq!(result.outcome, JavaInteractionMapOutcome::Success);
    assert!(result.page.next_region_offset.is_none());
    assert!(result.page.next_inventory_offset.is_none());

    let classifications = result
        .classifications
        .iter()
        .map(|classification| (classification.region_id.as_str(), classification))
        .collect::<BTreeMap<_, _>>();
    let exceptions = result
        .exceptions
        .iter()
        .map(|exception| exception.region_id.as_str())
        .collect::<BTreeSet<_>>();
    for (byte_offset, character) in source.char_indices() {
        if character.is_whitespace() {
            continue;
        }
        let witnesses = result
            .regions
            .iter()
            .filter(|region| {
                region.start_byte() <= byte_offset as u64
                    && (byte_offset as u64) < region.end_byte()
            })
            .collect::<Vec<_>>();
        assert!(
            !witnesses.is_empty(),
            "non-whitespace glyph at byte {byte_offset} has no semantic region"
        );
        assert!(
            witnesses.iter().any(|region| {
                classifications
                    .get(region.id.as_str())
                    .is_some_and(|classification| {
                        classification.status == JavaInteractionClassificationStatus::Actionable
                            && !classification.navigation_outlink_ids.is_empty()
                    })
                    || exceptions.contains(region.id.as_str())
            }),
            "non-whitespace glyph at byte {byte_offset} has neither navigation nor a typed exception"
        );
    }

    let region_has_definition = |needle: &str| {
        result.regions.iter().any(|region| {
            region_text(&source, region).is_some_and(|text| text == needle)
                && result.outlinks.iter().any(|outlink| {
                    outlink.source_region_id == region.id && outlink.relation_kind == "definition"
                })
        })
    };
    for regression in [
        "LexerAdapter",
        "Mod",
        "LocalizationEntry",
        "String",
        "java.io.Serializable",
        "Serial",
        "serialVersionUID",
    ] {
        assert!(
            region_has_definition(regression),
            "exact regression `{regression}` has no definition outlink"
        );
    }

    assert_semantic_reciprocity_and_inventory(&result);
}

fn assert_semantic_reciprocity_and_inventory(result: &JavaInteractionMapResult) {
    let outlinks = result
        .outlinks
        .iter()
        .map(|outlink| (outlink.id.as_str(), outlink))
        .collect::<BTreeMap<_, _>>();
    assert_ne!(result.reciprocity.len(), 0);
    for evidence in &result.reciprocity {
        let definition = outlinks
            .get(evidence.definition_outlink_id.as_str())
            .expect("definition reciprocity outlink");
        let reference = outlinks
            .get(evidence.reference_outlink_id.as_str())
            .expect("reference reciprocity outlink");
        assert_eq!(definition.relation_kind, "definition");
        assert_eq!(reference.relation_kind, "reference");
        assert_eq!(definition.source_region_id, reference.destination_region_id);
        assert_eq!(definition.destination_region_id, reference.source_region_id);
        assert_eq!(evidence.status, JavaInteractionReciprocityStatus::Verified);
    }

    for relative in [
        "java.base/java/lang/String.java",
        "java.base/java/io/Serializable.java",
        "java.base/java/io/Serial.java",
    ] {
        assert!(result.files.iter().any(|file| {
            file.resolver_id == "jdk-source"
                && file.root_relative_path == relative
                && file.state == JavaInteractionFileState::Covered
        }));
    }
    assert!(
        result
            .files
            .iter()
            .filter(|file| file.resolver_id == "workspace")
            .count()
            >= 3
    );
}

#[test]
fn semantic_map_pages_regions_and_inventory_without_identity_drift() {
    let (_directory, workspace, mut request) = fixture();
    request.window.max_regions = 8;
    request.window.max_inventory_files = 1;
    let engine = DefinitionAtPositionEngine::new(
        workspace,
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("engine");
    let first = engine
        .analyze_interaction_map_with_telemetry(&request, &CancellationToken::new())
        .expect("first page")
        .result;
    assert_eq!(first.regions.len(), 8);
    let next = first.page.next_region_offset.expect("next region page");
    request.window.region_offset = next;
    let second = engine
        .analyze_interaction_map_with_telemetry(&request, &CancellationToken::new())
        .expect("second page")
        .result;
    assert_eq!(first.semantic_fingerprint, second.semantic_fingerprint);
    assert_eq!(first.semantic_generation, second.semantic_generation);
    assert!(
        first
            .regions
            .iter()
            .all(|left| second.regions.iter().all(|right| left.id != right.id))
    );
}

#[test]
fn semantic_map_not_modified_and_encoded_budget_are_incremental_and_bounded() {
    let (_directory, workspace, mut request) = fixture();
    let engine = DefinitionAtPositionEngine::new(
        workspace,
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("engine");
    let full = engine
        .analyze_interaction_map(&request, &CancellationToken::new())
        .expect("full interaction map");
    let budget = full.page.encoded_bytes.saturating_div(2).max(4_096);
    assert!(budget < full.page.encoded_bytes);
    request.window.max_encoded_bytes = budget;
    let bounded = engine
        .analyze_interaction_map(&request, &CancellationToken::new())
        .expect("bounded interaction map");
    assert!(bounded.page.encoded_bytes <= budget);
    assert_ne!(bounded.regions.len(), 0);
    assert_ne!(bounded.files.len(), 0);
    assert!(
        bounded
            .page
            .next_region_offset
            .is_none_or(|next| next > bounded.page.region_offset)
    );
    assert!(
        bounded
            .page
            .next_inventory_offset
            .is_none_or(|next| next > bounded.page.inventory_offset)
    );
    assert!(
        bounded.page.next_region_offset.is_some() || bounded.page.next_inventory_offset.is_some()
    );
    assert_eq!(bounded.semantic_fingerprint, full.semantic_fingerprint);
    assert_eq!(bounded.semantic_generation, full.semantic_generation);

    request.known_semantic_fingerprint = Some(full.semantic_fingerprint.clone());
    let unchanged = engine
        .analyze_interaction_map(&request, &CancellationToken::new())
        .expect("not-modified interaction map");
    assert_eq!(unchanged.outcome, JavaInteractionMapOutcome::NotModified);
    assert_eq!(unchanged.semantic_fingerprint, full.semantic_fingerprint);
    assert_eq!(unchanged.semantic_generation, full.semantic_generation);
    assert_eq!(unchanged.regions.len(), 0);
    assert_eq!(unchanged.outlinks.len(), 0);
}

#[test]
fn non_document_source_change_invalidates_the_semantic_fingerprint() {
    let (_directory, mut workspace, mut request) = fixture();
    let helper_path = workspace.files[0]
        .absolute_path
        .parent()
        .expect("fixture package directory")
        .join("Helper.java");
    fs::write(&helper_path, "package example; final class Helper {}\n")
        .expect("helper fixture source");
    workspace.files.push(JavaSourceFile {
        absolute_path: dunce::canonicalize(&helper_path).expect("canonical helper path"),
        root_id: "source".to_owned(),
        root_relative_path: "example/Helper.java".to_owned(),
        report_path: "source/example/Helper.java".to_owned(),
        source_set: "main".to_owned(),
        source_override: None,
    });
    let engine = DefinitionAtPositionEngine::new(
        workspace,
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("engine");
    let first = engine
        .analyze_interaction_map(&request, &CancellationToken::new())
        .expect("first interaction map");
    request.known_semantic_fingerprint = Some(first.semantic_fingerprint.clone());

    fs::write(
        &helper_path,
        "package example; final class Helper { int changed; }\n",
    )
    .expect("changed helper fixture source");
    let changed = engine
        .analyze_interaction_map(&request, &CancellationToken::new())
        .expect("changed interaction map");
    assert_eq!(changed.outcome, JavaInteractionMapOutcome::Success);
    assert_ne!(changed.semantic_fingerprint, first.semantic_fingerprint);
    assert_ne!(changed.semantic_generation, first.semantic_generation);
}

#[test]
fn inventory_covers_every_selected_source_set_and_missing_root() {
    let (_directory, mut workspace, mut request) = fixture();
    add_source_sets_to_inventory_fixture(&mut workspace);
    let source_sets = ["main", "test", "gametest", "generated"]
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    workspace.context.source_sets = source_sets
        .iter()
        .map(|source_set| JavaSourceSetOutput {
            id: source_set.clone(),
            visible_source_sets: source_sets.clone(),
        })
        .collect();
    request.workspace.source_roots = workspace.context.source_roots.clone();
    request.workspace.workspace_fingerprint =
        definition_workspace_fingerprint(&workspace.context, None)
            .expect("multi-source-set workspace fingerprint");

    let engine = DefinitionAtPositionEngine::new(
        workspace,
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("engine");
    let result = engine
        .analyze_interaction_map(&request, &CancellationToken::new())
        .expect("multi-source-set interaction map");
    let covered_source_sets = result
        .files
        .iter()
        .filter(|file| {
            file.resolver_id == "workspace" && file.state == JavaInteractionFileState::Covered
        })
        .map(|file| file.source_set.as_str())
        .collect::<BTreeSet<_>>();
    assert_eq!(
        covered_source_sets,
        BTreeSet::from(["main", "test", "gametest"])
    );
    assert!(result.files.iter().any(|file| {
        file.root_id == "missing-generated"
            && file.source_set == "generated"
            && file.state == JavaInteractionFileState::Missing
    }));
}

fn add_source_sets_to_inventory_fixture(workspace: &mut JavaSourceWorkspace) {
    let fixture_root = workspace.root_authorities[0]
        .canonical_absolute_path
        .parent()
        .expect("fixture directory")
        .to_path_buf();
    for (root_id, source_set, root_name, file_name) in [
        (
            "test-source",
            "test",
            "test-source",
            "SpatialFixtureTest.java",
        ),
        (
            "gametest-source",
            "gametest",
            "gametest-source",
            "SpatialFixtureGameTest.java",
        ),
    ] {
        let root = fixture_root.join(root_name);
        let package = root.join("example");
        fs::create_dir_all(&package).expect("source-set package directory");
        let path = package.join(file_name);
        fs::write(
            &path,
            format!(
                "package example; final class {} {{}}\n",
                file_name.trim_end_matches(".java")
            ),
        )
        .expect("source-set fixture");
        workspace.context.source_roots.push(JavaSourceRootOutput {
            id: root_id.to_owned(),
            source_set: source_set.to_owned(),
            path: root_name.to_owned(),
            kind: JavaSourceRootKind::Custom,
            exists: true,
        });
        workspace.root_authorities.push(JavaSourceRootAuthority {
            root_id: root_id.to_owned(),
            source_set: source_set.to_owned(),
            canonical_absolute_path: dunce::canonicalize(&root).expect("canonical source-set root"),
            report_root_path: root_name.to_owned(),
        });
        workspace.files.push(JavaSourceFile {
            absolute_path: dunce::canonicalize(&path).expect("canonical source-set file"),
            root_id: root_id.to_owned(),
            root_relative_path: format!("example/{file_name}"),
            report_path: format!("{root_name}/example/{file_name}"),
            source_set: source_set.to_owned(),
            source_override: None,
        });
    }
    workspace.context.source_roots.push(JavaSourceRootOutput {
        id: "missing-generated".to_owned(),
        source_set: "generated".to_owned(),
        path: "missing-generated".to_owned(),
        kind: JavaSourceRootKind::Custom,
        exists: false,
    });
}

#[test]
fn stale_document_is_a_typed_map_outcome() {
    let (_directory, workspace, mut request) = fixture();
    let target = workspace.files[0].absolute_path.clone();
    request.document.disk_content_hash = Some(request.document.content_hash.clone());
    fs::write(&target, "package example; class Changed {}\n")
        .expect("change fixture after capture");
    let engine = DefinitionAtPositionEngine::new(
        workspace,
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("engine");
    let result = engine
        .analyze_interaction_map(&request, &CancellationToken::new())
        .expect("typed stale result");
    assert_eq!(result.outcome, JavaInteractionMapOutcome::StaleDocument);
    assert_eq!(result.regions.len(), 0);
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diagnostic| { diagnostic.code == "java.interaction-map-stale-document" })
    );
}

#[test]
fn malformed_non_whitespace_is_never_silent_or_nearest_token_fallback() {
    let (_directory, workspace, mut request) = fixture();
    request.document.text =
        "package example; final class Broken { void run( { int value = ; }".to_owned();
    request.document.content_hash = blake3_content_hash(&request.document.text);
    let engine = DefinitionAtPositionEngine::new(
        workspace,
        None,
        None,
        DefinitionAtPositionEngineLimits::default(),
    )
    .expect("engine");
    let result = engine
        .analyze_interaction_map_with_telemetry(&request, &CancellationToken::new())
        .expect("malformed map")
        .result;
    assert!(
        result
            .regions
            .iter()
            .any(|region| region.semantic_kind == "java-malformed-recovery"
                || region.semantic_kind == "java-missing-syntax")
    );
    assert!(result.exceptions.iter().any(
            |exception| exception.effect == JavaInteractionExceptionEffect::FailsStrictProfile
        ));
    assert!(
        result
            .classifications
            .iter()
            .all(|classification| classification.status
                != JavaInteractionClassificationStatus::Unclassified)
    );
}
