use crate::jar_build::ArtifactSource;
use crate::toolchain_lockfile_schema;
use crate::toolchain_lockfile_schema::version::v3::ArtifactLockfileV3;
use crate::toolchain_lockfile_schema::version::v3::ArtifactProvenanceV3;
use crate::toolchain_lockfile_schema::version::v3::ComponentAcquisitionV3;
use sfm_lockfile::ArtifactLockEntry;
use sfm_lockfile::ArtifactLockfile;
use sfm_lockfile::DependencyLockEntry;
use sfm_lockfile::DependencySource;
use sfm_lockfile::Repository;
use sfm_lockfile::WeakArtifactValidation;
use std::path::PathBuf;

pub(in crate::jar_build::engine) fn project_current_lockfile_for_audit(
    lockfile: ArtifactLockfileV3,
    minecraft_version: &str,
) -> ArtifactLockfile {
    let repositories = lockfile
        .repositories
        .into_iter()
        .map(|repository| Repository {
            name: repository.id,
            url: repository.url,
        })
        .collect();
    let dependencies = lockfile
        .dependencies
        .into_iter()
        .flat_map(|dependency| {
            dependency.components.into_iter().map(|component| {
                let resolved_notation = component
                    .derived_checks
                    .resolved_coordinate
                    .clone()
                    .unwrap_or_else(|| component.id.clone());
                let source = match component.declaration.acquisition {
                    ComponentAcquisitionV3::CurseForge(_) => DependencySource::CurseMaven,
                    _ => DependencySource::Maven,
                };
                DependencyLockEntry {
                    configuration: "current".to_string(),
                    notation: resolved_notation.clone(),
                    resolved_notation,
                    source,
                    dynamic_version: false,
                    cache_path: component.derived_checks.cache_path,
                }
            })
        })
        .collect();
    let artifacts = lockfile
        .artifacts
        .into_iter()
        .map(|artifact| {
            let source = match artifact.provenance {
                ArtifactProvenanceV3::RemoteMaven => ArtifactSource::RemoteMaven,
                ArtifactProvenanceV3::RemoteHttp => ArtifactSource::RemoteHttp,
                ArtifactProvenanceV3::SourceBuild => ArtifactSource::SourceBuild,
                ArtifactProvenanceV3::ToolchainGenerated => ArtifactSource::ExistingSfmCacheUnknown,
            };
            let source_relative_path = artifact
                .source_build
                .as_ref()
                .map(|source_build| source_build.output_path.clone());
            let weak = artifact.weak.map(|weak| WeakArtifactValidation {
                metadata_path: weak.metadata_path,
                mod_id: weak.mod_id,
                version: weak.version,
            });
            ArtifactLockEntry {
                coordinate: artifact.coordinate,
                source,
                repository: artifact.repository_id,
                url: artifact.url,
                cache_path: artifact.cache_path,
                original_path: None,
                source_relative_path,
                source_git: artifact.source_git,
                source_build: artifact.source_build,
                hash: artifact.hash,
                weak,
            }
        })
        .collect();

    ArtifactLockfile {
        neoform: lockfile.neoform.clone(),
        schema_version: toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION,
        minecraft_version: minecraft_version.to_string(),
        maven_cache_dir: PathBuf::from("$sfm-cache").join("maven"),
        allow_local_artifact_cache: lockfile.policy.allow_local_artifact_cache,
        repositories,
        dependencies,
        artifacts,
    }
}
