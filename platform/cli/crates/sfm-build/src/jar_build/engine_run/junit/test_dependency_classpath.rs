use super::super::build_execution::execution_context::ExecutionContext;
use super::test_classpath_kind::TestClasspathKind;
use crate::jar_build::ArtifactId;
use crate::jar_build::ArtifactPurpose;
use crate::jar_build::engine::ArtifactPlan;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::ParsedDependency;
use crate::jar_build::engine::resolve::Resolver;
use std::collections::BTreeSet;
use std::collections::VecDeque;
use std::path::PathBuf;

pub(super) fn resolve_test_dependency_classpath(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
    kind: TestClasspathKind,
) -> eyre::Result<Vec<PathBuf>> {
    context.bail_if_cancelled()?;
    let dependencies = context.plan.parsed_dependencies()?;
    let configurations: &[&str] = match kind {
        TestClasspathKind::Compile => &["testImplementation", "testCompileOnly"],
        TestClasspathKind::Runtime => &["testImplementation", "testRuntimeOnly"],
    };
    let roots = dependencies
        .iter()
        .filter(|dependency| {
            !dependency.loader_managed()
                && configurations.contains(&dependency.configuration.as_str())
        })
        .map(|dependency| {
            (
                dependency.configuration.as_str(),
                dependency.coordinate.clone(),
            )
        })
        .collect::<Vec<_>>();
    resolve_dependency_artifact_closure(context, resolver, "test-dependency", roots)
}

fn resolve_dependency_artifact_closure(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
    artifact_prefix: &str,
    roots: Vec<(&str, MavenCoordinate)>,
) -> eyre::Result<Vec<PathBuf>> {
    let mut seen = BTreeSet::new();
    let mut queue = VecDeque::new();
    let mut paths = Vec::new();

    for (configuration, coordinate) in roots {
        context.bail_if_cancelled()?;
        let dependency = resolver.resolve_dependency(configuration, &coordinate)?;
        let resolved_coordinate = MavenCoordinate::parse(&dependency.resolved_notation)?;
        if seen.insert(resolved_coordinate.to_string()) {
            paths.push(dependency.cache_path);
            queue.push_back(resolved_coordinate);
        }
    }

    while let Some(parent) = queue.pop_front() {
        context.bail_if_cancelled()?;
        for coordinate in resolver.resolve_pom_runtime_dependencies(&parent)? {
            context.bail_if_cancelled()?;
            if !seen.insert(coordinate.to_string()) {
                continue;
            }
            let artifact = resolver.resolve_artifact(
                ArtifactId::from(format!("{artifact_prefix}-{}", paths.len())),
                &coordinate,
                ArtifactPurpose::from("JUnit test classpath"),
            )?;
            paths.push(artifact.cache_path);
            queue.push_back(coordinate);
        }
    }

    Ok(paths)
}

pub(super) fn resolve_junit_console_standalone(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
) -> eyre::Result<ArtifactPlan> {
    let dependencies = context.plan.parsed_dependencies()?;
    let platform_version = junit_platform_version(&dependencies)?;
    let coordinate = MavenCoordinate::parse(&format!(
        "org.junit.platform:junit-platform-console-standalone:{platform_version}"
    ))?;
    resolver.resolve_artifact(
        ArtifactId::from("junit-platform-console-standalone"),
        &coordinate,
        ArtifactPurpose::from("JUnit Platform ConsoleLauncher"),
    )
}

fn junit_platform_version(dependencies: &[ParsedDependency]) -> eyre::Result<String> {
    for artifact in [
        "junit-platform-console-standalone",
        "junit-platform-launcher",
        "junit-platform-engine",
        "junit-platform-commons",
    ] {
        if let Some(dependency) = dependencies.iter().find(|dependency| {
            dependency.coordinate.group == "org.junit.platform"
                && dependency.coordinate.artifact == artifact
        }) {
            return Ok(dependency.coordinate.version.clone());
        }
    }
    if let Some(dependency) = dependencies.iter().find(|dependency| {
        dependency.coordinate.group == "org.junit.jupiter"
            && dependency.coordinate.artifact.starts_with("junit-jupiter")
    }) {
        return platform_version_from_jupiter_version(&dependency.coordinate.version);
    }
    eyre::bail!("Could not infer a JUnit Platform version from test dependencies");
}

fn platform_version_from_jupiter_version(version: &str) -> eyre::Result<String> {
    let Some(rest) = version.strip_prefix("5.") else {
        eyre::bail!("Unsupported JUnit Jupiter version for platform inference: {version}");
    };
    Ok(format!("1.{rest}"))
}
