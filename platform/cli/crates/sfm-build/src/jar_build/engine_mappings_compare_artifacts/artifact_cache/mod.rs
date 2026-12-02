mod artifact_copy;
mod artifact_download;
mod artifact_paths;
mod artifact_reuse;
mod guarded_artifact_lock;
mod guarded_artifact_read_lock;
mod maven_versions;
mod remote_artifact_metadata;
mod version_part;
#[cfg(test)]
pub(in crate::jar_build::engine) use artifact_copy::copy_file_to_path_checked;
pub(in crate::jar_build::engine) use artifact_copy::copy_file_to_path_checked_locked;
pub(in crate::jar_build::engine) use artifact_download::download_to_path;
pub(in crate::jar_build::engine) use artifact_download::download_to_path_overwrite_locked;
pub(in crate::jar_build::engine) use artifact_download::download_to_path_overwrite_with_expected_hash;
#[cfg(test)]
pub(in crate::jar_build::engine) use artifact_paths::artifact_lock_path;
#[cfg(test)]
pub(in crate::jar_build::engine) use artifact_paths::replace_artifact_file;
pub(in crate::jar_build::engine) use artifact_paths::write_unique_temp_file;
pub(in crate::jar_build::engine) use artifact_reuse::existing_file_matches_hash;
pub(in crate::jar_build::engine) use artifact_reuse::prepare_existing_artifact_for_reuse;
pub(in crate::jar_build::engine) use guarded_artifact_lock::acquire_artifact_path_lock_cancellable;
pub(in crate::jar_build::engine) use guarded_artifact_read_lock::GuardedArtifactReadLock;
pub(in crate::jar_build::engine) use guarded_artifact_read_lock::acquire_artifact_path_read_lock_cancellable;
pub(in crate::jar_build::engine) use maven_versions::compare_version_text;
pub(in crate::jar_build::engine) use maven_versions::parse_maven_versions;
pub(in crate::jar_build::engine) use remote_artifact_metadata::download_text_optional;
pub(in crate::jar_build::engine) use remote_artifact_metadata::remote_exists;
