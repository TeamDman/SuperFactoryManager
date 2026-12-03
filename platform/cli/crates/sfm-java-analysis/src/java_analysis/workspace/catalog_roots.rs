use super::super::JavaSourceRootKind;
use super::super::JavaSourceRootOutput;
use super::super::JavaSourceSetOutput;
use super::java_source_file::JavaSourceFile;
use super::java_source_root_authority::JavaSourceRootAuthority;
use super::source_inventory::collect_files;
use super::source_inventory::root_output;
use super::source_paths::canonical_absolute_path;
use super::source_paths::worktree_relative;
use crate::java_source_catalog::CatalogJavaSourceRootKind;
use crate::java_source_catalog::JavaSourceCatalog;
use crate::java_source_catalog::JavaSourceRootDeclaration;
use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;

pub(super) fn collect_catalog_roots_with_resolver(
    catalog: JavaSourceCatalog,
    report_base: &Path,
    excludes_by_set: &BTreeMap<String, Vec<String>>,
    roots: &mut Vec<JavaSourceRootOutput>,
    root_authorities: &mut Vec<JavaSourceRootAuthority>,
    files: &mut Vec<JavaSourceFile>,
    resolve_root: impl Fn(JavaSourceRootDeclaration) -> PathBuf,
) -> eyre::Result<()> {
    for declaration in catalog.roots {
        let root = resolve_root(*declaration);
        let report_root_path = worktree_relative(report_base, &root);
        root_authorities.push(JavaSourceRootAuthority {
            root_id: declaration.id.to_owned(),
            source_set: declaration.source_set.to_owned(),
            canonical_absolute_path: canonical_absolute_path(&root)?,
            report_root_path: report_root_path.clone(),
        });
        roots.push(root_output(
            declaration.id.to_owned(),
            declaration.source_set,
            report_root_path,
            match declaration.kind {
                CatalogJavaSourceRootKind::Declared => JavaSourceRootKind::Declared,
                CatalogJavaSourceRootKind::Generated => JavaSourceRootKind::Generated,
            },
            root.is_dir(),
        ));
        let excludes = declaration
            .honors_source_excludes
            .then(|| excludes_by_set.get(declaration.source_set))
            .flatten()
            .map_or(&[][..], Vec::as_slice);
        collect_files(
            &root,
            report_base,
            declaration.id,
            declaration.source_set,
            excludes,
            files,
        )?;
    }
    Ok(())
}

pub(super) fn declared_source_set_outputs(catalog: JavaSourceCatalog) -> Vec<JavaSourceSetOutput> {
    catalog
        .source_sets
        .iter()
        .map(|source_set| JavaSourceSetOutput {
            id: source_set.id.to_owned(),
            visible_source_sets: source_set
                .visible_source_sets
                .iter()
                .map(|value| (*value).to_owned())
                .collect(),
        })
        .collect()
}
