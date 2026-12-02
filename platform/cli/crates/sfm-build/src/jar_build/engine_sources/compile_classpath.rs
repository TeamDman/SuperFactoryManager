use super::java_sources::collect_jars;
use super::minecraft_libraries::resolve_current_minecraft_libraries;
use crate::jar_build::ArtifactId;
use crate::jar_build::ArtifactPurpose;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::ForgeUserdevConfig;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::PROJECT_COMPILE_ANNOTATION_COORDINATES;
use crate::jar_build::engine::engine_execute::loader_dev_compile_jar;
use crate::jar_build::engine::engine_mappings_compare_artifacts::read_zip_json_entry;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::resolve::Resolver;
use eyre::Result;
use std::collections::BTreeSet;
use std::path::PathBuf;

#[expect(
    clippy::needless_pass_by_value,
    reason = "The purpose is cloned once per coordinate while call sites pass freshly built labels."
)]
pub(super) fn resolve_coordinates_for_classpath(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
    coordinates: &[&str],
    required_for: ArtifactPurpose,
) -> Result<Vec<PathBuf>> {
    let mut artifacts = Vec::new();
    for (index, coordinate) in coordinates.iter().copied().enumerate() {
        context.bail_if_cancelled()?;
        let coordinate = MavenCoordinate::parse(coordinate)?;
        artifacts.push((
            ArtifactId::from(format!("classpath-{index}")),
            coordinate,
            required_for.clone(),
        ));
    }
    let _span = tracing::debug_span!(
        target: ENGINE_TRACE_TARGET,
        "resolve_coordinates_for_classpath",
        coordinates = artifacts.len(),
        required_for = %required_for,
    )
    .entered();
    Ok(resolver
        .resolve_artifacts(artifacts)?
        .into_iter()
        .map(|artifact| artifact.cache_path)
        .collect())
}

pub(in crate::jar_build::engine) fn resolve_project_compile_classpath(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
    antlr_classpath: &[PathBuf],
) -> Result<Vec<PathBuf>> {
    let _classpath_span =
        tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_project_compile_classpath")
            .entered();
    context.bail_if_cancelled()?;
    let mut classpath = Vec::new();
    {
        let _span =
            tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_project_compile_loader_jar")
                .entered();
        classpath.push(loader_dev_compile_jar(context)?);
    };
    context.bail_if_cancelled()?;
    {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_project_compile_minecraft_libraries").entered();
        classpath.extend(resolve_current_minecraft_libraries(
            context,
            &resolver.client,
        )?);
    };
    context.bail_if_cancelled()?;
    {
        let _span =
            tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_project_compile_forge_userdev_libraries").entered();
        classpath.extend(resolve_forge_userdev_libraries(context, resolver)?);
    };
    context.bail_if_cancelled()?;
    {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_project_compile_declared_dependencies").entered();
        classpath.extend(resolve_compile_dependencies(context, resolver)?);
    };
    context.bail_if_cancelled()?;
    {
        let dependency_deobf_dir = context.plan.cache_dir.join("dependencies");
        let _span = tracing::debug_span!(
            target: ENGINE_TRACE_TARGET,
            "resolve_project_compile_deobf_dependency_jars",
            root = %dependency_deobf_dir.display()
        )
        .entered();
        let selected = context
            .selected_dependency_remaps
            .lock()
            .map_err(|_poisoned| eyre::eyre!("Selected remap paths poisoned"))?;
        if let Some(paths) = selected.as_ref() {
            classpath.extend(paths.iter().cloned());
        } else {
            classpath.extend(collect_jars(context, &dependency_deobf_dir)?);
        }
    };
    context.bail_if_cancelled()?;
    let annotation_coordinates = PROJECT_COMPILE_ANNOTATION_COORDINATES
        .iter()
        .map(|(_, coordinate)| *coordinate)
        .collect::<Vec<_>>();
    {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_project_compile_annotations").entered();
        classpath.extend(resolve_coordinates_for_classpath(
            context,
            resolver,
            &annotation_coordinates,
            ArtifactPurpose::from("Project compile annotations"),
        )?);
    };
    context.bail_if_cancelled()?;
    {
        let _span =
            tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_project_compile_append_antlr_classpath").entered();
        classpath.extend(antlr_classpath.iter().cloned());
    };
    let classpath = {
        let _span = tracing::debug_span!(
            target: ENGINE_TRACE_TARGET,
            "resolve_project_compile_dedup_classpath",
            entries = classpath.len()
        )
        .entered();
        dedup_paths_preserve_order(classpath)
    };
    Ok(classpath)
}

pub(in crate::jar_build::engine) fn dedup_paths_preserve_order(
    paths: Vec<PathBuf>,
) -> Vec<PathBuf> {
    let mut seen = BTreeSet::new();
    let mut deduped = Vec::new();
    for path in paths {
        let key = path
            .to_string_lossy()
            .replace('\\', "/")
            .to_ascii_lowercase();
        if seen.insert(key) {
            deduped.push(path);
        }
    }
    deduped
}

pub(in crate::jar_build::engine) fn resolve_forge_userdev_libraries(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
) -> Result<Vec<PathBuf>> {
    context.bail_if_cancelled()?;
    let config: ForgeUserdevConfig = {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_forge_userdev_libraries_read_config").entered();
        read_zip_json_entry(
            &context
                .artifact(ArtifactId::from("forge-userdev"))?
                .cache_path,
            "config.json",
        )?
    };
    context.bail_if_cancelled()?;
    let mut coordinates = Vec::new();
    coordinates.extend(config.libraries);
    coordinates.extend(config.modules);
    coordinates.sort();
    coordinates.dedup();

    let mut artifacts = Vec::new();
    for (index, coordinate) in coordinates.into_iter().enumerate() {
        context.bail_if_cancelled()?;
        artifacts.push((
            ArtifactId::from(format!("forge-userdev-library-{index}")),
            MavenCoordinate::parse(&coordinate)?,
            ArtifactPurpose::from("Forge userdev compile classpath"),
        ));
    }
    let _span = tracing::debug_span!(
        target: ENGINE_TRACE_TARGET,
        "resolve_forge_userdev_libraries",
        libraries = artifacts.len()
    )
    .entered();
    Ok(resolver
        .resolve_artifacts(artifacts)?
        .into_iter()
        .map(|artifact| artifact.cache_path)
        .collect())
}

pub(in crate::jar_build::engine) fn resolve_forge_userdev_test_libraries(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
) -> Result<Vec<PathBuf>> {
    context.bail_if_cancelled()?;
    let config: ForgeUserdevConfig = {
        let _span =
            tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_forge_userdev_test_libraries_read_config").entered();
        read_zip_json_entry(
            &context
                .artifact(ArtifactId::from("forge-userdev"))?
                .cache_path,
            "config.json",
        )?
    };
    context.bail_if_cancelled()?;

    let mut artifacts = Vec::new();
    for (index, coordinate) in config.test_libraries.into_iter().enumerate() {
        context.bail_if_cancelled()?;
        artifacts.push((
            ArtifactId::from(format!("forge-userdev-test-library-{index}")),
            MavenCoordinate::parse(&coordinate)?,
            ArtifactPurpose::from("Forge userdev game-test runtime classpath"),
        ));
    }
    let _span = tracing::debug_span!(
        target: ENGINE_TRACE_TARGET,
        "resolve_forge_userdev_test_libraries_resolve_artifacts",
        libraries = artifacts.len()
    )
    .entered();
    Ok(resolver
        .resolve_artifacts(artifacts)?
        .into_iter()
        .map(|artifact| artifact.cache_path)
        .collect())
}

fn resolve_compile_dependencies(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
) -> Result<Vec<PathBuf>> {
    context.bail_if_cancelled()?;
    let dependencies = context.plan.parsed_dependencies()?;
    context.bail_if_cancelled()?;
    let mut artifacts = Vec::new();
    for dependency in dependencies
        .iter()
        .filter(|dependency| {
            !dependency.loader_managed()
                && matches!(
                    dependency.configuration.as_str(),
                    "implementation" | "compileOnly" | "annotationProcessor"
                )
                && (context.plan.loader_toolchain.kind != LoaderToolchainKind::NeoGradleUserdev
                    || dependency.configuration == "annotationProcessor")
        })
        .enumerate()
    {
        context.bail_if_cancelled()?;
        let (index, dependency) = dependency;
        artifacts.push((
            ArtifactId::from(format!("compile-dependency-{index}")),
            dependency.coordinate.clone(),
            ArtifactPurpose::from("Project compile classpath"),
        ));
    }
    let _span = tracing::debug_span!(
        target: ENGINE_TRACE_TARGET,
        "resolve_compile_dependencies",
        dependencies = artifacts.len()
    )
    .entered();
    Ok(resolver
        .resolve_artifacts(artifacts)?
        .into_iter()
        .map(|artifact| artifact.cache_path)
        .collect())
}
