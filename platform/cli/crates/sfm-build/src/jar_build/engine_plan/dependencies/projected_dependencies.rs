use super::parsed_dependency::ParsedDependency;
use crate::jar_build::engine::MavenCoordinate;
use crate::toolchain_lockfile_schema;
use crate::toolchain_lockfile_schema::version::v3::ArtifactLockfileV3;
use crate::toolchain_lockfile_schema::version::v3::DependencyScopeV3;
use eyre::Context;
use eyre::Result;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

pub(in crate::jar_build::engine) fn project_v3_dependencies(
    lockfile: &ArtifactLockfileV3,
) -> Result<Vec<ParsedDependency>> {
    let mut projected = Vec::new();
    for dependency in &lockfile.dependencies {
        if dependency.id == lockfile.platform.minecraft_dependency {
            continue;
        }
        for component in &dependency.components {
            let coordinate = component
                .derived_checks
                .resolved_coordinate
                .as_deref()
                .ok_or_else(|| {
                    eyre::eyre!(
                        "Dependency component '{}/{}' has no resolved coordinate.",
                        dependency.id,
                        component.id
                    )
                })?;
            let mut coordinate = MavenCoordinate::parse(coordinate)?;
            let loader_component = dependency.id == lockfile.platform.loader_dependency;
            let configurations = if loader_component {
                vec!["minecraft"]
            } else {
                projected_configurations(&component.declaration.scopes, &coordinate)
            };
            if loader_component {
                coordinate.classifier = None;
            }
            for configuration in configurations {
                projected.push(ParsedDependency {
                    configuration: configuration.to_owned(),
                    coordinate: coordinate.clone(),
                    bundle: (configuration == "jarJar")
                        .then(|| component.declaration.bundle.clone())
                        .flatten(),
                    artifact_treatment: component.declaration.artifact_treatment,
                    data_run_policy: component.declaration.data_run_policy,
                });
            }
        }
    }
    projected.sort_by(|left, right| {
        left.configuration.cmp(&right.configuration).then_with(|| {
            left.coordinate
                .to_string()
                .cmp(&right.coordinate.to_string())
        })
    });
    projected.dedup_by(|left, right| {
        left.configuration == right.configuration
            && left.coordinate == right.coordinate
            && left.bundle == right.bundle
            && left.artifact_treatment == right.artifact_treatment
            && left.data_run_policy == right.data_run_policy
    });
    Ok(projected)
}

pub(in crate::jar_build::engine) fn read_projected_dependencies(
    lockfile_path: &Path,
) -> Result<Vec<ParsedDependency>> {
    let input = fs::read_to_string(lockfile_path)
        .wrap_err_with(|| format!("Failed to read {}", lockfile_path.display()))?;
    let lockfile = toolchain_lockfile_schema::read_current(&input).wrap_err_with(|| {
        format!(
            "Failed to load schema v3 lockfile {}",
            lockfile_path.display()
        )
    })?;
    project_v3_dependencies(&lockfile)
}

fn projected_configurations(
    scopes: &[DependencyScopeV3],
    coordinate: &MavenCoordinate,
) -> Vec<&'static str> {
    let scopes: BTreeSet<_> = scopes.iter().copied().collect();
    let mut configurations = Vec::new();
    if scopes.contains(&DependencyScopeV3::AnnotationProcessor) {
        configurations.push("annotationProcessor");
    }
    if scopes.contains(&DependencyScopeV3::Codegen)
        && coordinate.group == "org.antlr"
        && coordinate.artifact == "antlr4"
    {
        configurations.push("antlr");
    }
    if scopes.contains(&DependencyScopeV3::Bundle) {
        configurations.push("jarJar");
    }
    project_scope_pair(
        &scopes,
        DependencyScopeV3::Compile,
        DependencyScopeV3::Runtime,
        "compileOnly",
        "runtimeOnly",
        "implementation",
        &mut configurations,
    );
    project_scope_pair(
        &scopes,
        DependencyScopeV3::GametestCompile,
        DependencyScopeV3::GametestRuntime,
        "gametestCompileOnly",
        "gametestRuntimeOnly",
        "gametestImplementation",
        &mut configurations,
    );
    project_scope_pair(
        &scopes,
        DependencyScopeV3::TestCompile,
        DependencyScopeV3::TestRuntime,
        "testCompileOnly",
        "testRuntimeOnly",
        "testImplementation",
        &mut configurations,
    );
    if scopes.contains(&DependencyScopeV3::TestAnnotationProcessor) {
        configurations.push("testAnnotationProcessor");
    }
    configurations
}

fn project_scope_pair(
    scopes: &BTreeSet<DependencyScopeV3>,
    compile_scope: DependencyScopeV3,
    runtime_scope: DependencyScopeV3,
    compile_only: &'static str,
    runtime_only: &'static str,
    combined: &'static str,
    configurations: &mut Vec<&'static str>,
) {
    match (
        scopes.contains(&compile_scope),
        scopes.contains(&runtime_scope),
    ) {
        (true, true) => configurations.push(combined),
        (true, false) => configurations.push(compile_only),
        (false, true) => configurations.push(runtime_only),
        (false, false) => {}
    }
}
