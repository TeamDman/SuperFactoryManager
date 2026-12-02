use super::dependency_output_paths::copied_neogradle_dependency_output_path;
use crate::jar_build::ArtifactId;
use crate::jar_build::ArtifactPurpose;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::resolve::Resolver;
use eyre::Context as _;
use std::fs;
use std::path::Path;

pub(super) fn copy_neogradle_dependency_jars(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
    output: &Path,
) -> eyre::Result<()> {
    let mut outputs = Vec::new();
    for dependency in &context.plan.dependencies {
        let coordinate = MavenCoordinate::parse(&dependency.resolved_notation)?;
        let artifact = resolver.resolve_artifact(
            ArtifactId::from(format!("dependency-{}", outputs.len())),
            &coordinate,
            ArtifactPurpose::from(format!("{} dependency", dependency.configuration)),
        )?;
        context.assert_allowed_input(&artifact.cache_path)?;
        let copied =
            copied_neogradle_dependency_output_path(output, &dependency.configuration, &coordinate);
        fs::copy(&artifact.cache_path, &copied).wrap_err_with(|| {
            format!(
                "Failed to copy {} to {}",
                artifact.cache_path.display(),
                copied.display()
            )
        })?;
        outputs.push(copied);
    }
    context.write_node_state(
        "deobfuscate-mod-dependencies",
        &["active NeoGradle dependency jars"],
        &outputs,
        "complete",
    )?;
    Ok(())
}
