use crate::jar_build::engine::ArtifactPlan;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::safe_path_segment;
use crate::jar_build::hash::ContentHash;
use std::path::Path;
use std::path::PathBuf;

pub(in crate::jar_build::engine) fn copied_neogradle_dependency_output_path(
    output_dir: &Path,
    configuration: &str,
    coordinate: &MavenCoordinate,
) -> PathBuf {
    output_dir.join(format!(
        "{}-{}",
        safe_path_segment(configuration),
        coordinate.file_name()
    ))
}

pub(in crate::jar_build::engine) fn remapped_dependency_output_path(
    output_dir: &Path,
    input_hash: &ContentHash,
    mapping_hash: &ContentHash,
    coordinate: &MavenCoordinate,
) -> PathBuf {
    output_dir.join(format!(
        "{}-{}-named-mixin-{}",
        input_hash.short_hex(12),
        mapping_hash.short_hex(12),
        coordinate.file_name()
    ))
}

pub(in crate::jar_build::engine) fn specialsource_dependency_output_path(
    output_dir: &Path,
    input_hash: &ContentHash,
    mapping_hash: &ContentHash,
    coordinate: &MavenCoordinate,
) -> PathBuf {
    output_dir.join("specialsource").join(format!(
        "{}-{}-specialsource-{}",
        input_hash.short_hex(12),
        mapping_hash.short_hex(12),
        coordinate.file_name()
    ))
}

pub(in crate::jar_build::engine) fn resolved_artifact_hash(
    artifact: &ArtifactPlan,
) -> eyre::Result<ContentHash> {
    artifact.sha1.ok_or_else(|| {
        eyre::eyre!(
            "Resolved artifact {} did not record a content hash",
            artifact.cache_path.display()
        )
    })
}
