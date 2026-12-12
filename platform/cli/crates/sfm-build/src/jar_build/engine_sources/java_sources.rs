use crate::jar_build::engine::engine_mappings_compare_artifacts::relative_zip_name;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::java_source_catalog;
use crate::java_source_catalog::JAVA_SOURCE_CATALOG;
use crate::java_source_catalog::JavaBuildSourceGroup;
use eyre::Context;
use eyre::Result;
use sfm_core::gradle_inputs::source_exclude_list_path;
use sfm_core::source_excludes::is_excluded_java_source as is_excluded_source;
use sfm_core::source_excludes::read_version_source_excludes as read_source_excludes_for_minecraft_dir;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

pub(in crate::jar_build::engine) fn collect_project_java_sources(
    context: &ExecutionContext<'_>,
    generated_sources: &Path,
) -> Result<Vec<PathBuf>> {
    context.bail_if_cancelled()?;
    let mut sources = Vec::new();
    for root in JAVA_SOURCE_CATALOG.build_roots(JavaBuildSourceGroup::Main) {
        // ANTLR writes into this plan's owned cache, which is identity-scoped for
        // named projects. The catalog's fixed path is only the legacy location;
        // collecting it here would omit the new parsers or import stale ones.
        if root.id == "generated-antlr-main" {
            sources.extend(collect_java_sources_under(context, generated_sources)?);
        } else {
            sources.extend(collect_catalog_root_java_sources(context, root)?);
        }
    }
    sources.sort();
    sources.dedup();
    Ok(sources)
}

pub(in crate::jar_build::engine) fn project_main_java_source_roots(
    context: &ExecutionContext<'_>,
    generated_antlr_root: &Path,
) -> Vec<PathBuf> {
    JAVA_SOURCE_CATALOG
        .build_roots(JavaBuildSourceGroup::Main)
        .map(|root| {
            if root.id == "generated-antlr-main" {
                generated_antlr_root.to_path_buf()
            } else {
                root.resolve(&context.plan.minecraft_dir)
            }
        })
        .collect()
}

pub(in crate::jar_build::engine) fn source_set_java_source_roots(
    context: &ExecutionContext<'_>,
    source_set: &str,
) -> Vec<PathBuf> {
    JAVA_SOURCE_CATALOG
        .roots_for_source_set(source_set)
        .map(|root| root.resolve(&context.plan.minecraft_dir))
        .collect()
}

pub(in crate::jar_build::engine) fn collect_source_set_java_sources(
    context: &ExecutionContext<'_>,
    source_set: &str,
) -> Result<Vec<PathBuf>> {
    context.bail_if_cancelled()?;
    let mut sources = Vec::new();
    for root in JAVA_SOURCE_CATALOG.roots_for_source_set(source_set) {
        sources.extend(collect_catalog_root_java_sources(context, root)?);
    }
    sources.sort();
    sources.dedup();
    Ok(sources)
}

fn collect_catalog_root_java_sources(
    context: &ExecutionContext<'_>,
    declaration: java_source_catalog::JavaSourceRootDeclaration,
) -> Result<Vec<PathBuf>> {
    context.bail_if_cancelled()?;
    let source_root = declaration.resolve(&context.plan.minecraft_dir);
    let excludes = if declaration.honors_source_excludes {
        read_source_excludes(context, declaration.source_set)?
    } else {
        Vec::new()
    };
    let mut sources = Vec::new();
    for path in collect_java_sources_under(context, &source_root)? {
        context.bail_if_cancelled()?;
        let relative = relative_zip_name(&source_root, &path).unwrap_or_default();
        if !is_excluded_source(&relative, &excludes) {
            sources.push(path);
        }
    }
    Ok(sources)
}

pub(in crate::jar_build::engine) fn read_source_excludes(
    context: &ExecutionContext<'_>,
    source_set: &str,
) -> Result<Vec<String>> {
    context.bail_if_cancelled()?;
    let excludes = read_source_excludes_for_minecraft_dir(
        &context.plan.minecraft_dir,
        context.plan.minecraft_version.as_str(),
        source_set,
    )?;
    context.bail_if_cancelled()?;
    Ok(excludes)
}

pub(in crate::jar_build::engine) fn source_exclusion_fingerprint_path(
    context: &ExecutionContext<'_>,
    source_set: &str,
) -> Result<Option<PathBuf>> {
    context.bail_if_cancelled()?;
    let path = source_exclude_list_path(
        &context.plan.minecraft_dir,
        context.plan.minecraft_version.as_str(),
        source_set,
    )?;
    Ok(path.is_file().then_some(path))
}

pub(in crate::jar_build::engine) fn collect_java_sources_under(
    context: &ExecutionContext<'_>,
    root: &Path,
) -> Result<Vec<PathBuf>> {
    context.bail_if_cancelled()?;
    let mut sources = Vec::new();
    if !root.exists() {
        return Ok(sources);
    }
    for entry in
        fs::read_dir(root).wrap_err_with(|| format!("Failed to read {}", root.display()))?
    {
        context.bail_if_cancelled()?;
        let entry = entry.wrap_err_with(|| format!("Failed to read {}", root.display()))?;
        let path = entry.path();
        if path.is_dir() {
            sources.extend(collect_java_sources_under(context, &path)?);
        } else if path.extension().and_then(|extension| extension.to_str()) == Some("java") {
            sources.push(path);
        }
    }
    Ok(sources)
}

pub(in crate::jar_build::engine) fn collect_jars(
    context: &ExecutionContext<'_>,
    root: &Path,
) -> Result<Vec<PathBuf>> {
    context.bail_if_cancelled()?;
    let mut jars = Vec::new();
    if !root.exists() {
        return Ok(jars);
    }
    for entry in
        fs::read_dir(root).wrap_err_with(|| format!("Failed to read {}", root.display()))?
    {
        context.bail_if_cancelled()?;
        let entry = entry.wrap_err_with(|| format!("Failed to read {}", root.display()))?;
        let path = entry.path();
        if path.is_dir() {
            jars.extend(collect_jars(context, &path)?);
        } else if path.extension().and_then(|extension| extension.to_str()) == Some("jar") {
            jars.push(path);
        }
    }
    Ok(jars)
}
