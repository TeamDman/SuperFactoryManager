use super::java_imports::JavaImports;
use super::java_imports::find_imports;
use super::projection_operation::checked_projection_identity;
use super::projection_operation::execute_projection_targets;
use super::projection_operation::projection_label;
use super::static_java_catalog_entry::StaticJavaCatalogEntry;
use super::static_java_catalog_entry::format_static_catalog_entry;
use crate::branch_targets::WorktreeTarget;
use crate::cancellation::CancellationToken;
use crate::jar_build::BuildSelection;
use crate::jar_build::InvocationContext;
use crate::jar_build::ProjectTargets;
use crate::jar_build::SourceCatalogAction;
use crate::jar_build::SourceCatalogCategory;
use crate::jar_build::SourceCatalogQuery;
use crate::jar_build::engine::engine_mappings_compare_artifacts::relative_zip_name;
use crate::jar_build::engine::engine_plan::resolve_build_targets;
use crate::source_projection;
use crate::source_projection::catalog_owned_project::ProjectionPreparationPhase;
use arborium_java::language as java_language;
use eyre::Context;
use sfm_core::source_excludes::is_excluded_java_source as is_excluded_source;
use sfm_core::source_excludes::read_version_source_excludes as read_source_excludes_for_minecraft_dir;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Mutex;
use tree_sitter_patched_arborium::Node;
use tree_sitter_patched_arborium::Parser;

/// # Errors
///
/// Returns an error when the requested source catalog cannot be resolved or queried.
pub(crate) fn invoke_source_catalog(
    targets: &ProjectTargets,
    invocation: &InvocationContext,
    query: &SourceCatalogQuery,
    cancellation_token: &CancellationToken,
    output: &mut (impl Write + Send),
) -> eyre::Result<()> {
    if matches!(targets.selection, BuildSelection::Projection { .. }) {
        let phase =
            ProjectionPreparationPhase::start(projection_label(targets)?, "projection_operation");
        let output = Mutex::new(output);
        execute_projection_targets(
            targets,
            cancellation_token,
            |_| Ok(()),
            |metadata, projection| {
                let key = projection.as_str();
                let identity =
                    checked_projection_identity(metadata, key, targets.skip_source_checks)?;
                let phase = ProjectionPreparationPhase::start(key, "prepare_native_operation");
                let entries =
                    static_java_catalog_for_project(&identity.minecraft_dir(), query.category)?;
                let mut writer = output
                    .lock()
                    .map_err(|error| eyre::eyre!("Cannot lock source output writer: {error}"))?;
                write_static_java_catalog_entries(entries, query, &mut **writer)?;
                drop(writer);
                identity.recheck()?;
                phase.complete();
                Ok(None)
            },
        )?;
        phase.complete();
        return Ok(());
    }
    cancellation_token.bail_if_cancelled()?;
    let targets = resolve_build_targets(&targets.selection, &invocation.app_home)?;
    cancellation_token.bail_if_cancelled()?;
    for target in targets {
        cancellation_token.bail_if_cancelled()?;
        write_static_java_catalog_for_target(&target, query, output)?;
    }
    Ok(())
}

/// # Errors
///
/// Returns an error when a generated project root or its static catalog cannot be read.
pub(crate) fn invoke_project_source_catalog(
    project_root: &Path,
    query: &SourceCatalogQuery,
    cancellation_token: &CancellationToken,
    output: &mut impl Write,
) -> eyre::Result<()> {
    cancellation_token.bail_if_cancelled()?;
    let entries = static_java_catalog_for_project(project_root, query.category)?;
    write_static_java_catalog_entries(entries, query, output)
}

const SFM_GAME_TEST_ANNOTATION: &str = "ca.teamdman.sfm.gametest.SFMGameTest";

const SFM_GAME_TEST_GENERATOR_ANNOTATION: &str = "ca.teamdman.sfm.gametest.SFMGameTestGenerator";

const SFM_GAME_PUPPET_ANNOTATION: &str = "ca.teamdman.sfm.gametest.puppet.SFMGamePuppet";

const JUNIT_ANNOTATIONS: &[&str] = &[
    "org.junit.jupiter.api.Test",
    "org.junit.jupiter.params.ParameterizedTest",
    "org.junit.jupiter.api.RepeatedTest",
    "org.junit.jupiter.api.TestFactory",
    "org.junit.jupiter.api.TestTemplate",
];

fn write_static_java_catalog_for_target(
    target: &WorktreeTarget,
    query: &SourceCatalogQuery,
    output: &mut impl Write,
) -> eyre::Result<()> {
    let (minecraft_dir, minecraft_version) = static_catalog_target_parts(target)?;
    let entries = static_java_catalog(&minecraft_dir, minecraft_version, query.category)?;
    write_static_java_catalog_entries(entries, query, output)
}

pub(in crate::jar_build::engine) fn write_static_java_catalog_entries(
    entries: Vec<StaticJavaCatalogEntry>,
    query: &SourceCatalogQuery,
    output: &mut (impl Write + ?Sized),
) -> eyre::Result<()> {
    match &query.action {
        SourceCatalogAction::List => {
            for entry in entries {
                writeln!(output, "{}", format_static_catalog_entry(&entry))?;
            }
        }
        SourceCatalogAction::Show { id } => {
            let matches = entries
                .into_iter()
                .filter(|entry| entry.id == *id)
                .collect::<Vec<_>>();
            if matches.is_empty() {
                eyre::bail!(
                    "No {} entry named {id:?}.",
                    catalog_category_label(query.category)
                );
            }
            for entry in matches {
                writeln!(output, "{}", format_static_catalog_entry(&entry))?;
            }
        }
    }
    Ok(())
}

pub(in crate::jar_build::engine) fn static_java_catalog_for_project(
    project_root: &Path,
    category: SourceCatalogCategory,
) -> eyre::Result<Vec<StaticJavaCatalogEntry>> {
    let project_root = dunce::canonicalize(project_root).wrap_err_with(|| {
        format!(
            "Failed to resolve generated project root {}",
            project_root.display()
        )
    })?;
    let (catalog, key) = source_projection::core_catalog::CoreCatalog::for_project(&project_root)?;
    eyre::ensure!(
        project_root.join("settings.gradle").is_file(),
        "Generated project root {} has no settings.gradle",
        project_root.display(),
    );
    static_java_catalog(
        &project_root,
        &catalog.catalog.entry(&key)?.minecraft_version,
        category,
    )
}

pub(in crate::jar_build::engine) fn validate_static_puppet_selection_for_target(
    target: &WorktreeTarget,
    raw_selection: &str,
) -> eyre::Result<()> {
    let selectors = raw_selection
        .split(',')
        .map(str::trim)
        .filter(|selector| !selector.is_empty())
        .map(normalize_sfm_selector)
        .collect::<Vec<_>>();
    if selectors.is_empty() {
        eyre::bail!("SFM game puppet selection must contain at least one nonblank selector.");
    }
    let (minecraft_dir, minecraft_version) = static_catalog_target_parts(target)?;
    let entries = static_java_catalog(
        &minecraft_dir,
        minecraft_version,
        SourceCatalogCategory::Puppet,
    )?;
    let matches = entries.iter().filter(|entry| {
        selectors
            .iter()
            .any(|selector| wildcard_matches(&entry.id, selector))
    });
    if matches.count() == 0 {
        eyre::bail!(
            "SFM game puppet selection {raw_selection:?} matched zero static puppets before build. Run `sfm puppet list --branch {}` to inspect available ids.",
            target.branch
        );
    }
    Ok(())
}

fn static_java_catalog(
    minecraft_dir: &Path,
    minecraft_version: &str,
    category: SourceCatalogCategory,
) -> eyre::Result<Vec<StaticJavaCatalogEntry>> {
    let source_set = match category {
        SourceCatalogCategory::Test => "test",
        SourceCatalogCategory::GameTest | SourceCatalogCategory::Puppet => "gametest",
    };
    let mut parser = Parser::new();
    let language = java_language().into();
    parser
        .set_language(&language)
        .map_err(|error| eyre::eyre!("Failed to load Arborium Java grammar: {error}"))?;
    let mut entries = BTreeSet::new();
    for source_path in collect_catalog_java_sources(minecraft_dir, minecraft_version, source_set)? {
        let source = fs::read_to_string(&source_path)
            .wrap_err_with(|| format!("Failed to read Java source {}", source_path.display()))?;
        let tree = parser.parse(&source, None).ok_or_else(|| {
            eyre::eyre!(
                "Arborium did not produce a parse tree for {}",
                source_path.display()
            )
        })?;
        if tree.root_node().has_error() {
            eyre::bail!(
                "Arborium could not parse Java source {}",
                source_path.display()
            );
        }
        let package_name = find_package_name(tree.root_node(), &source).unwrap_or_default();
        let imports = find_imports(tree.root_node(), &source);
        collect_catalog_entries(
            tree.root_node(),
            &source,
            &package_name,
            &imports,
            &source_path,
            category,
            None,
            &mut entries,
        );
    }
    validate_unique_catalog_ids(&entries, category)?;
    Ok(entries.into_iter().collect())
}

fn validate_unique_catalog_ids(
    entries: &BTreeSet<StaticJavaCatalogEntry>,
    category: SourceCatalogCategory,
) -> eyre::Result<()> {
    let mut entries_by_id = BTreeMap::new();
    for entry in entries {
        if let Some(existing) = entries_by_id.insert(&entry.id, entry) {
            eyre::bail!(
                "Duplicate static {} id {:?}: {}:{} and {}:{}.",
                catalog_category_label(category),
                entry.id,
                existing.source_path.display(),
                existing.source_line,
                entry.source_path.display(),
                entry.source_line,
            );
        }
    }
    Ok(())
}

fn static_catalog_target_parts(target: &WorktreeTarget) -> eyre::Result<(PathBuf, &str)> {
    let minecraft_version = target.mc_version.as_ref().ok_or_else(|| {
        eyre::eyre!(
            "Branch {} does not declare a Minecraft version.",
            target.branch
        )
    })?;
    Ok((
        target
            .worktree_path
            .as_path()
            .join("platform")
            .join("minecraft"),
        minecraft_version.as_str(),
    ))
}

fn collect_catalog_java_sources(
    minecraft_dir: &Path,
    minecraft_version: &str,
    source_set: &str,
) -> eyre::Result<Vec<PathBuf>> {
    let source_root = minecraft_dir.join("src").join(source_set).join("java");
    let excludes =
        read_source_excludes_for_minecraft_dir(minecraft_dir, minecraft_version, source_set)?;
    let mut sources = Vec::new();
    collect_catalog_java_sources_under(&source_root, &source_root, &excludes, &mut sources)?;
    sources.sort();
    Ok(sources)
}

fn collect_catalog_java_sources_under(
    root: &Path,
    current: &Path,
    excludes: &[String],
    sources: &mut Vec<PathBuf>,
) -> eyre::Result<()> {
    if !current.exists() {
        return Ok(());
    }
    for entry in
        fs::read_dir(current).wrap_err_with(|| format!("Failed to read {}", current.display()))?
    {
        let entry = entry.wrap_err_with(|| format!("Failed to inspect {}", current.display()))?;
        let path = entry.path();
        if path.is_dir() {
            collect_catalog_java_sources_under(root, &path, excludes, sources)?;
        } else if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("java"))
        {
            let relative = relative_zip_name(root, &path).unwrap_or_default();
            if !is_excluded_source(&relative, excludes) {
                sources.push(path);
            }
        }
    }
    Ok(())
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "Tree traversal keeps its immutable parse context explicit and recurses without shared mutable state except the result set."
)]
fn collect_catalog_entries(
    node: Node<'_>,
    source: &str,
    package_name: &str,
    imports: &JavaImports,
    source_path: &Path,
    category: SourceCatalogCategory,
    owner_class: Option<&str>,
    entries: &mut BTreeSet<StaticJavaCatalogEntry>,
) {
    if is_type_declaration(node.kind()) {
        let Some(simple_name) = declaration_name(node, source) else {
            return;
        };
        let class_name = owner_class.map_or_else(
            || qualify_java_name(package_name, &simple_name),
            |owner| format!("{owner}${simple_name}"),
        );
        let annotations = declaration_annotations(node, source);
        match category {
            SourceCatalogCategory::GameTest
                if has_annotation(
                    &annotations,
                    SFM_GAME_TEST_ANNOTATION,
                    package_name,
                    imports,
                ) =>
            {
                entries.insert(StaticJavaCatalogEntry {
                    category,
                    id: qualify_sfm_id(&snake_case(
                        simple_name.strip_suffix("GameTest").unwrap_or(&simple_name),
                    )),
                    class_name: class_name.clone(),
                    method_name: None,
                    source_path: source_path.to_path_buf(),
                    source_line: node.start_position().row + 1,
                    dynamic: false,
                });
            }
            SourceCatalogCategory::GameTest
                if has_annotation(
                    &annotations,
                    SFM_GAME_TEST_GENERATOR_ANNOTATION,
                    package_name,
                    imports,
                ) =>
            {
                entries.insert(StaticJavaCatalogEntry {
                    category,
                    id: format!("dynamic:{class_name}"),
                    class_name: class_name.clone(),
                    method_name: None,
                    source_path: source_path.to_path_buf(),
                    source_line: node.start_position().row + 1,
                    dynamic: true,
                });
            }
            SourceCatalogCategory::Puppet
                if has_annotation(
                    &annotations,
                    SFM_GAME_PUPPET_ANNOTATION,
                    package_name,
                    imports,
                ) =>
            {
                entries.insert(StaticJavaCatalogEntry {
                    category,
                    id: qualify_sfm_id(&snake_case(
                        simple_name
                            .strip_suffix("GamePuppet")
                            .unwrap_or(&simple_name),
                    )),
                    class_name: class_name.clone(),
                    method_name: None,
                    source_path: source_path.to_path_buf(),
                    source_line: node.start_position().row + 1,
                    dynamic: false,
                });
            }
            _ => {}
        }
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            collect_catalog_entries(
                child,
                source,
                package_name,
                imports,
                source_path,
                category,
                Some(&class_name),
                entries,
            );
        }
        return;
    }

    if node.kind() == "method_declaration" {
        if category == SourceCatalogCategory::Test
            && let (Some(class_name), Some(method_name)) =
                (owner_class, declaration_name(node, source))
        {
            let annotations = declaration_annotations(node, source);
            let dynamic = has_annotation(
                &annotations,
                "org.junit.jupiter.api.TestFactory",
                package_name,
                imports,
            );
            if JUNIT_ANNOTATIONS
                .iter()
                .any(|annotation| has_annotation(&annotations, annotation, package_name, imports))
            {
                entries.insert(StaticJavaCatalogEntry {
                    category,
                    id: format!("{class_name}#{method_name}"),
                    class_name: class_name.to_string(),
                    method_name: Some(method_name),
                    source_path: source_path.to_path_buf(),
                    source_line: node.start_position().row + 1,
                    dynamic,
                });
            }
        }
        return;
    }

    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect_catalog_entries(
            child,
            source,
            package_name,
            imports,
            source_path,
            category,
            owner_class,
            entries,
        );
    }
}

fn find_package_name(root: Node<'_>, source: &str) -> Option<String> {
    let mut cursor = root.walk();
    root.named_children(&mut cursor)
        .find(|child| child.kind() == "package_declaration")
        .and_then(|node| node_text(node, source))
        .map(|text| {
            text.trim_start_matches("package")
                .trim_end_matches(';')
                .trim()
                .to_string()
        })
}

fn declaration_annotations(node: Node<'_>, source: &str) -> Vec<String> {
    let mut annotations = Vec::new();
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if child.kind() != "modifiers" {
            continue;
        }
        let mut modifier_cursor = child.walk();
        for modifier in child.named_children(&mut modifier_cursor) {
            if modifier.kind().contains("annotation")
                && let Some(text) = node_text(modifier, source)
            {
                annotations.push(
                    text.trim()
                        .trim_start_matches('@')
                        .split('(')
                        .next()
                        .unwrap_or_default()
                        .trim()
                        .to_string(),
                );
            }
        }
    }
    annotations
}

fn has_annotation(
    annotations: &[String],
    expected: &str,
    package_name: &str,
    imports: &JavaImports,
) -> bool {
    let expected_simple = expected.rsplit('.').next().unwrap_or(expected);
    let expected_package = expected
        .strip_suffix(expected_simple)
        .unwrap_or_default()
        .trim_end_matches('.');
    annotations.iter().any(|annotation| {
        if annotation == expected {
            return true;
        }
        if annotation.contains('.') {
            return false;
        }
        annotation == expected_simple
            && (imports.direct.contains(expected)
                || imports.wildcards.contains(expected_package)
                || package_name == expected_package)
    })
}

fn is_type_declaration(kind: &str) -> bool {
    matches!(
        kind,
        "class_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "annotation_type_declaration"
    )
}

fn declaration_name(node: Node<'_>, source: &str) -> Option<String> {
    node.child_by_field_name("name")
        .and_then(|name| node_text(name, source))
        .map(ToOwned::to_owned)
}

pub(in crate::jar_build::engine) fn node_text<'a>(
    node: Node<'_>,
    source: &'a str,
) -> Option<&'a str> {
    source.get(node.byte_range())
}

fn qualify_java_name(package_name: &str, simple_name: &str) -> String {
    if package_name.is_empty() {
        simple_name.to_string()
    } else {
        format!("{package_name}.{simple_name}")
    }
}

fn qualify_sfm_id(name: &str) -> String {
    format!("sfm:{name}")
}

fn normalize_sfm_selector(selector: &str) -> String {
    if selector.contains(':') {
        selector.to_string()
    } else {
        qualify_sfm_id(selector)
    }
}

fn wildcard_matches(candidate: &str, selector: &str) -> bool {
    let candidate = candidate.as_bytes();
    let selector = selector.as_bytes();
    let mut candidate_index = 0;
    let mut selector_index = 0;
    let mut star_index = None;
    let mut candidate_after_star = 0;

    while candidate_index < candidate.len() {
        if selector_index < selector.len()
            && (selector[selector_index] == b'?'
                || selector[selector_index] == candidate[candidate_index])
        {
            candidate_index += 1;
            selector_index += 1;
        } else if selector_index < selector.len() && selector[selector_index] == b'*' {
            star_index = Some(selector_index);
            selector_index += 1;
            candidate_after_star = candidate_index;
        } else if let Some(star) = star_index {
            selector_index = star + 1;
            candidate_after_star += 1;
            candidate_index = candidate_after_star;
        } else {
            return false;
        }
    }

    while selector_index < selector.len() && selector[selector_index] == b'*' {
        selector_index += 1;
    }
    selector_index == selector.len()
}

fn snake_case(input: &str) -> String {
    let mut output = String::new();
    let mut previous_was_lower_or_digit = false;
    let mut previous_was_digit = false;
    for character in input.chars() {
        let is_digit = character.is_ascii_digit();
        let is_upper = character.is_ascii_uppercase();
        if !output.is_empty()
            && ((is_upper && previous_was_lower_or_digit) || (is_digit && !previous_was_digit))
        {
            output.push('_');
        }
        output.extend(character.to_lowercase());
        previous_was_lower_or_digit = character.is_ascii_lowercase() || is_digit;
        previous_was_digit = is_digit;
    }
    output
}

fn catalog_category_label(category: SourceCatalogCategory) -> &'static str {
    match category {
        SourceCatalogCategory::Test => "test",
        SourceCatalogCategory::GameTest => "game-test",
        SourceCatalogCategory::Puppet => "puppet",
    }
}

#[cfg(test)]
mod static_java_catalog_tests {
    use super::SourceCatalogCategory;
    use super::snake_case;
    use super::static_java_catalog;
    use super::static_java_catalog_for_project;
    use super::wildcard_matches;
    use crate::source_projection::core_catalog::fixture_catalog_json;
    use crate::source_projection::projection_definitions::CATALOG_PATH;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn generated_project_catalog_uses_checkout_version_and_project_sources() {
        let temporary = tempdir().expect("temporary generated project should be created");
        let project_root = temporary
            .path()
            .join("platform/minecraft/projections/example/arbitrary-name");
        let source_root = project_root.join("src/test/java/example");
        fs::create_dir_all(&source_root).expect("generated test source root should be created");
        fs::write(
            project_root.join("settings.gradle"),
            "rootProject.name = 'sfm-1.21.0'\n",
        )
        .expect("generated Gradle settings should be written");
        fs::write(
            temporary.path().join(CATALOG_PATH),
            fixture_catalog_json(
                r#"{"example/arbitrary-name":{"minecraft_version":"1.21","mod_version":"4.34.0","environment":"release","features":[]}}"#,
                r#"{"example":{"supported_targets":["1.21.0"],"requires":[]}}"#,
            ),
        )
        .expect("checkout catalog should be written");
        for name in ["IncludedTests", "ExcludedTests"] {
            fs::write(
                source_root.join(format!("{name}.java")),
                format!(
                    "package example;\nimport org.junit.jupiter.api.Test;\npublic class {name} {{ @Test void works() {{}} }}\n"
                ),
            )
            .expect("generated test source should be written");
        }
        let excludes_path = project_root.join("gradle/source-excludes/test-java.txt");
        fs::create_dir_all(
            excludes_path
                .parent()
                .expect("excludes parent should exist"),
        )
        .expect("generated excludes directory should be created");
        fs::write(excludes_path, "example/ExcludedTests.java\n")
            .expect("generated version excludes should be written");

        let entries = static_java_catalog_for_project(&project_root, SourceCatalogCategory::Test)
            .expect("generated project catalog should parse");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "example.IncludedTests#works");
        assert!(entries[0].source_path.starts_with(&project_root));
    }

    #[test]
    fn snake_case_matches_runtime_conventions() {
        assert_eq!(snake_case("Move1StackDirect"), "move_1_stack_direct");
        assert_eq!(snake_case("AE2Energy"), "ae_2_energy");
    }

    #[test]
    fn wildcard_matching_matches_puppet_selection_grammar() {
        assert!(wildcard_matches(
            "sfm:move_1_stack_direct_walkthrough",
            "sfm:*_walkthrough"
        ));
        assert!(wildcard_matches(
            "sfm:move_1_stack_direct_walkthrough",
            "sfm:move_?_stack_*"
        ));
        assert!(!wildcard_matches(
            "sfm:move_1_stack_direct_walkthrough",
            "sfm:other_*"
        ));
        assert!(!wildcard_matches(
            "sfm:move_1_stack_direct_walkthrough",
            "sfm:move_[1]_stack_*"
        ));
    }

    #[test]
    fn catalog_resolves_annotations_and_honors_source_exclusions() {
        let temporary = tempdir().expect("temporary source tree should be created");
        let minecraft_dir = temporary.path().join("minecraft");
        let source_root = minecraft_dir.join("src/gametest/java/example");
        fs::create_dir_all(&source_root).expect("source root should be created");
        fs::write(
            source_root.join("IncludedGamePuppet.java"),
            r"
                package example;
                import ca.teamdman.sfm.gametest.puppet.SFMGamePuppet;
                @SFMGamePuppet
                public final class IncludedGamePuppet {}
            ",
        )
        .expect("included source should be written");
        fs::write(
            source_root.join("ExcludedGamePuppet.java"),
            r"
                package example;
                import ca.teamdman.sfm.gametest.puppet.SFMGamePuppet;
                @SFMGamePuppet
                public final class ExcludedGamePuppet {}
            ",
        )
        .expect("excluded source should be written");
        fs::write(
            source_root.join("MentionOnly.java"),
            r#"
                package example;
                final class MentionOnly {
                    private static final String ANNOTATION = "@SFMGamePuppet";
                }
            "#,
        )
        .expect("unannotated source should be written");
        let excludes_path = minecraft_dir.join("gradle/source-excludes/1.19.2/gametest-java.txt");
        fs::create_dir_all(
            excludes_path
                .parent()
                .expect("excludes parent should exist"),
        )
        .expect("excludes parent should be created");
        fs::write(excludes_path, "example/ExcludedGamePuppet.java\n")
            .expect("excludes should be written");

        let entries = static_java_catalog(&minecraft_dir, "1.19.2", SourceCatalogCategory::Puppet)
            .expect("catalog should parse included source");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "sfm:included");
        assert_eq!(entries[0].class_name, "example.IncludedGamePuppet");
    }

    #[test]
    fn catalog_rejects_malformed_or_duplicate_static_definitions() {
        let temporary = tempdir().expect("temporary source tree should be created");
        let minecraft_dir = temporary.path().join("minecraft");
        let source_root = minecraft_dir.join("src/gametest/java/example");
        fs::create_dir_all(&source_root).expect("source root should be created");
        fs::write(
            source_root.join("FirstGamePuppet.java"),
            r"
                package example;
                import ca.teamdman.sfm.gametest.puppet.SFMGamePuppet;
                @SFMGamePuppet
                public final class FirstGamePuppet {}
            ",
        )
        .expect("first source should be written");
        fs::write(
            source_root.join("First.java"),
            r"
                package example;
                import ca.teamdman.sfm.gametest.puppet.SFMGamePuppet;
                @SFMGamePuppet
                public final class First {}
            ",
        )
        .expect("duplicate source should be written");

        let error = static_java_catalog(&minecraft_dir, "1.19.2", SourceCatalogCategory::Puppet)
            .expect_err("duplicate id should be rejected");
        assert!(error.to_string().contains("Duplicate static puppet id"));

        fs::remove_file(source_root.join("First.java"))
            .expect("duplicate source should be removed");
        fs::write(
            source_root.join("Malformed.java"),
            "public class Malformed {",
        )
        .expect("malformed source should be written");
        let error = static_java_catalog(&minecraft_dir, "1.19.2", SourceCatalogCategory::Puppet)
            .expect_err("malformed Java should be rejected");
        assert!(error.to_string().contains("could not parse Java source"));
    }
}
