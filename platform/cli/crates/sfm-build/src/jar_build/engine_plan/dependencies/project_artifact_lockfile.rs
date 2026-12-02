use super::projected_dependencies::project_v3_dependencies;
use crate::jar_build::engine::DependencyLockEntry;
use crate::toolchain_lockfile_schema::version::v3::ArtifactLockfileV3;
use eyre::Result;
use sfm_lockfile::ArtifactLockEntry;
use sfm_lockfile::ArtifactLockfile;
use sfm_lockfile::ArtifactSource;
use sfm_lockfile::DependencySource;
use sfm_lockfile::Repository;
use sfm_lockfile::WeakArtifactValidation;
use std::path::Path;

pub(in crate::jar_build::engine) fn project_v3_artifact_lockfile(
    lockfile: &ArtifactLockfileV3,
    minecraft_version: &str,
    maven_cache_dir: &Path,
) -> Result<ArtifactLockfile> {
    use crate::toolchain_lockfile_schema::version::v3::ArtifactProvenanceV3;

    let projected_dependencies = project_v3_dependencies(lockfile)?;
    let loader_artifact_id = lockfile
        .dependencies
        .iter()
        .find(|dependency| dependency.id == lockfile.platform.loader_dependency)
        .and_then(|dependency| dependency.components.first())
        .map(|component| component.derived_checks.artifact_id.as_str());
    let dependencies = projected_dependencies
        .into_iter()
        .map(|dependency| {
            let coordinate = dependency.coordinate.to_string();
            let artifact = lockfile
                .artifacts
                .iter()
                .find(|artifact| {
                    if dependency.configuration == "minecraft" {
                        return loader_artifact_id == Some(artifact.id.as_str());
                    }
                    artifact.coordinate.as_deref() == Some(coordinate.as_str())
                })
                .ok_or_else(|| {
                    eyre::eyre!("Projected dependency artifact is missing: {coordinate}")
                })?;
            Ok(DependencyLockEntry {
                configuration: dependency.configuration,
                notation: coordinate.clone(),
                resolved_notation: coordinate,
                source: if dependency.coordinate.group == "curse.maven" {
                    DependencySource::CurseMaven
                } else {
                    DependencySource::Maven
                },
                dynamic_version: false,
                cache_path: artifact.cache_path.clone(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let artifacts = lockfile
        .artifacts
        .iter()
        .map(|artifact| ArtifactLockEntry {
            coordinate: artifact.coordinate.clone(),
            source: match artifact.provenance {
                ArtifactProvenanceV3::RemoteMaven => ArtifactSource::RemoteMaven,
                ArtifactProvenanceV3::RemoteHttp => ArtifactSource::RemoteHttp,
                ArtifactProvenanceV3::SourceBuild => ArtifactSource::SourceBuild,
                ArtifactProvenanceV3::ToolchainGenerated => ArtifactSource::ExistingSfmCacheUnknown,
            },
            repository: artifact.repository_id.clone(),
            url: artifact.url.clone(),
            cache_path: artifact.cache_path.clone(),
            original_path: None,
            source_relative_path: None,
            source_git: artifact.source_git.clone(),
            source_build: artifact.source_build.clone(),
            hash: artifact.hash,
            weak: artifact.weak.as_ref().map(|weak| WeakArtifactValidation {
                metadata_path: weak.metadata_path.clone(),
                mod_id: weak.mod_id.clone(),
                version: weak.version.clone(),
            }),
        })
        .collect();
    Ok(ArtifactLockfile {
        neoform: lockfile.neoform.clone(),
        schema_version: 2,
        minecraft_version: minecraft_version.to_owned(),
        maven_cache_dir: maven_cache_dir.to_path_buf(),
        allow_local_artifact_cache: lockfile.policy.allow_local_artifact_cache,
        repositories: lockfile
            .repositories
            .iter()
            .map(|repository| Repository {
                name: repository.id.clone(),
                url: repository.url.clone(),
            })
            .collect(),
        dependencies,
        artifacts,
    })
}
