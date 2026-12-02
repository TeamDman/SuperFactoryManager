use super::parsed_dependency::ParsedDependency;
use crate::jar_build::engine::DependencyPlan;
use crate::jar_build::engine::LoaderToolchainPlan;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::resolve::Resolver;
use crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3;
use eyre::Result;
use std::collections::BTreeSet;

pub(in crate::jar_build::engine) fn should_plan_project_dependency(
    loader_toolchain: &LoaderToolchainPlan,
    dependency: &ParsedDependency,
) -> bool {
    if dependency.coordinate.to_string() == loader_toolchain.base_coordinate {
        return false;
    }

    if !is_planned_project_dependency_configuration(&dependency.configuration) {
        return false;
    }

    true
}

fn is_planned_project_dependency_configuration(configuration: &str) -> bool {
    matches!(
        configuration,
        "implementation"
            | "compileOnly"
            | "runtimeOnly"
            | "jarJar"
            | "annotationProcessor"
            | "gametestImplementation"
            | "gametestCompileOnly"
            | "gametestRuntimeOnly"
    )
}

pub(in crate::jar_build::engine) fn add_transitive_runtime_dependency_plans(
    resolver: &Resolver,
    mut dependencies: Vec<DependencyPlan>,
) -> Result<Vec<DependencyPlan>> {
    let mut seen = dependencies
        .iter()
        .map(|dependency| dependency.resolved_notation.clone())
        .collect::<BTreeSet<_>>();
    let mut queue = dependencies
        .iter()
        // Loader-managed mods retain their declared artifact and loader metadata.
        // Only plain libraries use per-root Maven closure discovery. The strict
        // frozen global runtime closure above keeps its original root sequence.
        .filter(|dependency| {
            is_runtime_transitive_root(&dependency.configuration)
                && dependency.artifact_treatment != ArtifactTreatmentV3::LoaderManagedMod
        })
        .filter_map(|dependency| MavenCoordinate::parse(&dependency.resolved_notation).ok())
        .collect::<Vec<_>>();

    while let Some(root) = queue.pop() {
        resolver.cancellation_token.bail_if_cancelled()?;
        for coordinate in resolver.resolve_pom_runtime_dependencies(&root)? {
            let key = coordinate.to_string();
            if !seen.insert(key) {
                continue;
            }
            let dependency = resolver.resolve_dependency("transitiveRuntime", &coordinate)?;
            queue.push(MavenCoordinate::parse(&dependency.resolved_notation)?);
            dependencies.push(dependency);
        }
    }

    Ok(dependencies)
}

fn is_runtime_transitive_root(configuration: &str) -> bool {
    matches!(
        configuration,
        "implementation" | "runtimeOnly" | "gametestImplementation" | "gametestRuntimeOnly"
    )
}
