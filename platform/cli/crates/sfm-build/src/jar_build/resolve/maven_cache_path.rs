use crate::jar_build::engine::MavenCoordinate;
use std::path::Path;
use std::path::PathBuf;

pub(in crate::jar_build::engine) fn maven_cache_path_for(
    cache_dir: &Path,
    coordinate: &MavenCoordinate,
) -> PathBuf {
    let mut path = cache_dir.to_path_buf();
    for segment in coordinate.group.split('.') {
        path.push(segment);
    }
    path.join(&coordinate.artifact)
        .join(&coordinate.version)
        .join(coordinate.file_name())
}
