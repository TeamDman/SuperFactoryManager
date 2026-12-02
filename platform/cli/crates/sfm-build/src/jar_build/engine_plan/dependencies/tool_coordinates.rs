use super::parsed_dependency::ParsedDependency;
use crate::jar_build::ArtifactId;
use crate::jar_build::ArtifactPurpose;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::PROJECT_COMPILE_ANNOTATION_COORDINATES;
use crate::jar_build::engine::engine_sources::antlr_classpath_coordinates;
use eyre::Result;

pub(in crate::jar_build::engine) fn add_project_tool_coordinates(
    coordinates: &mut Vec<(ArtifactId, MavenCoordinate, ArtifactPurpose)>,
    dependencies: &[ParsedDependency],
) -> Result<()> {
    add_project_compile_annotation_coordinates(coordinates)?;
    for dependency in dependencies {
        if dependency.configuration == "annotationProcessor" {
            coordinates.push((
                ArtifactId::from("mixin-annotation-processor"),
                dependency.coordinate.clone(),
                ArtifactPurpose::from("Mixin refmap generation"),
            ));
        }
    }
    for (index, coordinate) in antlr_classpath_coordinates(antlr_tool_version(dependencies))?
        .into_iter()
        .enumerate()
    {
        let artifact_id = if index == 0 {
            "antlr-tool".to_string()
        } else {
            format!("antlr-tool-dependency-{index}")
        };
        coordinates.push((
            ArtifactId::from(artifact_id),
            MavenCoordinate::parse(&coordinate)?,
            ArtifactPurpose::from("ANTLR grammar generation"),
        ));
    }
    Ok(())
}

pub(in crate::jar_build::engine) fn antlr_tool_version(dependencies: &[ParsedDependency]) -> &str {
    dependencies
        .iter()
        .find(|dependency| dependency.configuration == "antlr")
        .map_or("4.9.1", |dependency| dependency.coordinate.version.as_str())
}

fn add_project_compile_annotation_coordinates(
    coordinates: &mut Vec<(ArtifactId, MavenCoordinate, ArtifactPurpose)>,
) -> Result<()> {
    for (artifact_id, coordinate) in PROJECT_COMPILE_ANNOTATION_COORDINATES {
        coordinates.push((
            ArtifactId::from(artifact_id),
            MavenCoordinate::parse(coordinate)?,
            ArtifactPurpose::from("Project compile annotations"),
        ));
    }
    Ok(())
}
