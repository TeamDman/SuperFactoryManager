use super::super::JavaClasspathMode;
use super::super::JavaSourceRootKind;
use super::super::JavaSourceSetOutput;
use super::super::JdkSourceDomainState;
use super::analysis_context::context;
use super::java_source_root_authority::JavaSourceRootAuthority;
use super::java_source_workspace::JavaSourceWorkspace;
use super::source_inventory::collect_files_with_prefix;
use super::source_inventory::deduplicate_files;
use super::source_inventory::root_output;
use super::source_paths::normalize_slashes;
use crate::java_source_catalog::JAVA_SOURCE_CATALOG;
use eyre::Context as _;
use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

#[expect(
    clippy::too_many_arguments,
    reason = "custom-root resolution passes one explicit immutable analysis context"
)]
pub(super) fn collect_custom_workspace(
    branch: &str,
    minecraft_version: &str,
    java_release: &str,
    source_roots: &[PathBuf],
    invocation_dir: &Path,
    classpath_mode: JavaClasspathMode,
    classpath_entries: Vec<String>,
    classpath_fingerprint: String,
) -> eyre::Result<JavaSourceWorkspace> {
    let mut roots = Vec::new();
    let mut root_authorities = Vec::new();
    let mut files = Vec::new();
    let mut selected_source_sets = BTreeSet::new();
    let mut seen_roots = BTreeSet::new();
    for (index, source_root) in source_roots.iter().enumerate() {
        let absolute = if source_root.is_absolute() {
            source_root.clone()
        } else {
            invocation_dir.join(source_root)
        };
        let absolute = dunce::canonicalize(&absolute)
            .wrap_err_with(|| format!("Failed to resolve source root {}", absolute.display()))?;
        if !seen_roots.insert(absolute.clone()) {
            continue;
        }
        let display_root = if source_root.is_absolute() {
            format!("custom-{index}")
        } else {
            normalize_slashes(&source_root.to_string_lossy())
        };
        let source_set = custom_root_source_set(source_root);
        selected_source_sets.insert(source_set.clone());
        roots.push(root_output(
            format!("custom-{index}"),
            &source_set,
            display_root.clone(),
            JavaSourceRootKind::Custom,
            true,
        ));
        root_authorities.push(JavaSourceRootAuthority {
            root_id: format!("custom-{index}"),
            source_set: source_set.clone(),
            canonical_absolute_path: absolute.clone(),
            report_root_path: display_root.clone(),
        });
        collect_files_with_prefix(
            &absolute,
            &display_root,
            &format!("custom-{index}"),
            &source_set,
            &[],
            &mut files,
        )?;
    }
    deduplicate_files(&mut files)?;
    root_authorities.sort_by(|left, right| left.root_id.cmp(&right.root_id));
    let source_sets = custom_source_set_outputs(&selected_source_sets);
    let context = context(
        branch,
        minecraft_version,
        java_release,
        roots,
        source_sets,
        Vec::new(),
        classpath_mode,
        classpath_fingerprint,
        &files,
    );
    Ok(JavaSourceWorkspace {
        context,
        root_authorities,
        files,
        diagnostics: Vec::new(),
        classpath_entries,
        jdk_sources: JdkSourceDomainState::Disabled,
    })
}

pub(super) fn custom_root_source_set(root: &Path) -> String {
    let is_java_root = root
        .file_name()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case("java"));
    let candidate = is_java_root
        .then(|| root.parent()?.file_name()?.to_str())
        .flatten();
    candidate
        .and_then(|candidate| {
            JAVA_SOURCE_CATALOG
                .source_sets
                .iter()
                .find(|known| candidate.eq_ignore_ascii_case(known.id))
                .map(|known| known.id.to_owned())
        })
        .unwrap_or_else(|| "custom".to_owned())
}

pub(super) fn custom_source_set_outputs(selected: &BTreeSet<String>) -> Vec<JavaSourceSetOutput> {
    selected
        .iter()
        .map(|id| {
            let visible_source_sets = JAVA_SOURCE_CATALOG.source_set(id).map_or_else(
                || vec![id.clone()],
                |known| {
                    known
                        .visible_source_sets
                        .iter()
                        .filter(|candidate| selected.contains(**candidate))
                        .map(|candidate| (*candidate).to_owned())
                        .collect()
                },
            );
            JavaSourceSetOutput {
                id: id.clone(),
                visible_source_sets,
            }
        })
        .collect()
}
