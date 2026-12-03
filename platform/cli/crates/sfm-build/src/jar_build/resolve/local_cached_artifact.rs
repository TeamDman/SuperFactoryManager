use crate::jar_build::engine::ArtifactSource;
use crate::jar_build::engine::MavenCoordinate;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

#[derive(Debug)]
pub(super) struct LocalCachedArtifact {
    pub(super) path: PathBuf,
    pub(super) source: ArtifactSource,
    pub(super) repository: String,
}

pub(super) fn find_local_cached_artifact(
    coordinate: &MavenCoordinate,
    home: Option<&Path>,
) -> Option<LocalCachedArtifact> {
    let relative = PathBuf::from(coordinate.group.replace('.', "/"))
        .join(&coordinate.artifact)
        .join(&coordinate.version)
        .join(coordinate.file_name());
    if let Some(home) = home {
        let m2 = home.join(".m2").join("repository").join(&relative);
        if m2.is_file() {
            return Some(LocalCachedArtifact {
                path: m2,
                source: ArtifactSource::LocalM2Cache,
                repository: "local-artifact-cache".to_string(),
            });
        }

        let gradle_module = home
            .join(".gradle")
            .join("caches")
            .join("modules-2")
            .join("files-2.1")
            .join(&coordinate.group)
            .join(&coordinate.artifact)
            .join(&coordinate.version);
        if let Ok(hash_dirs) = fs::read_dir(gradle_module) {
            for hash_dir in hash_dirs.flatten() {
                let candidate = hash_dir.path().join(coordinate.file_name());
                if candidate.is_file() {
                    return Some(LocalCachedArtifact {
                        path: candidate,
                        source: ArtifactSource::LocalGradleModuleCache,
                        repository: "local-artifact-cache".to_string(),
                    });
                }
            }
        }
    }

    None
}
