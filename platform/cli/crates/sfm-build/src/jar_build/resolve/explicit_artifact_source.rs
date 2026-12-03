use super::local_cached_artifact::LocalCachedArtifact;
use crate::jar_build::engine::ArtifactSource;
use crate::jar_build::engine::MavenCoordinate;
use std::path::Path;
use std::path::PathBuf;

pub(super) fn find_explicit_source_artifact(
    coordinate: &MavenCoordinate,
    artifact_sources: &[PathBuf],
) -> Option<LocalCachedArtifact> {
    artifact_sources.iter().find_map(|artifact_source| {
        explicit_artifact_source_candidates(artifact_source, coordinate)
            .into_iter()
            .find(|candidate| candidate.is_file())
            .map(|path| LocalCachedArtifact {
                path,
                source: ArtifactSource::ExplicitSource,
                repository: "explicit-artifact-source".to_string(),
            })
    })
}

fn explicit_artifact_source_candidates(
    artifact_source: &Path,
    coordinate: &MavenCoordinate,
) -> Vec<PathBuf> {
    let file_name = coordinate.file_name();
    if artifact_source.is_file() {
        return artifact_source
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| *name == file_name)
            .map_or_else(Vec::new, |_| vec![artifact_source.to_path_buf()]);
    }

    let maven_relative = PathBuf::from(coordinate.group.replace('.', "/"))
        .join(&coordinate.artifact)
        .join(&coordinate.version)
        .join(&file_name);
    vec![
        artifact_source.join(maven_relative),
        artifact_source.join(&file_name),
        artifact_source.join("build").join("libs").join(file_name),
    ]
}
