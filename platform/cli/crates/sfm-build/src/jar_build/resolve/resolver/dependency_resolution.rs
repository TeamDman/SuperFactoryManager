use super::Resolver;
use crate::jar_build::engine::ArtifactId;
use crate::jar_build::engine::ArtifactPurpose;
use crate::jar_build::engine::DependencyPlan;
use crate::jar_build::engine::DependencySource;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::Repository;
use crate::jar_build::engine::compare_version_text;
use crate::jar_build::engine::download_text_optional;
use crate::jar_build::engine::parse_maven_versions;
use crate::toolchain_lockfile_schema;
use eyre::Context as _;
use rayon::prelude::*;

impl Resolver {
    pub(in crate::jar_build::engine) fn resolve_dependencies(
        &self,
        items: impl IntoIterator<Item = (String, MavenCoordinate)>,
    ) -> eyre::Result<Vec<DependencyPlan>> {
        let items = items.into_iter().collect::<Vec<_>>();
        let _span = tracing::debug_span!(
            "resolve_dependencies_parallel",
            dependency_count = items.len(),
            workers = rayon::current_num_threads()
        )
        .entered();
        let resolved = items
            .par_iter()
            .map(|(configuration, coordinate)| {
                self.cancellation_token.bail_if_cancelled()?;
                self.resolve_dependency(configuration, coordinate)
                    .wrap_err_with(|| {
                        format!("Failed to resolve dependency {configuration} {coordinate}")
                    })
            })
            .collect::<Vec<eyre::Result<_>>>();
        resolved
            .into_iter()
            .collect::<eyre::Result<Vec<_>>>()
            .wrap_err("Failed to resolve dependency")
    }

    pub(in crate::jar_build::engine) fn resolve_dependency(
        &self,
        configuration: &str,
        coordinate: &MavenCoordinate,
    ) -> eyre::Result<DependencyPlan> {
        self.cancellation_token.bail_if_cancelled()?;
        let dynamic_version = coordinate.version.ends_with('+');
        let resolved = self.resolve_dynamic_coordinate(coordinate)?;
        self.cancellation_token.bail_if_cancelled()?;
        let source = if resolved.group == "curse.maven" {
            DependencySource::CurseMaven
        } else {
            DependencySource::Maven
        };
        let artifact = self.resolve_artifact(
            ArtifactId::from(format!("dependency:{configuration}:{resolved}")),
            &resolved,
            ArtifactPurpose::from(configuration),
        )?;

        Ok(DependencyPlan {
            configuration: configuration.to_string(),
            bundle: None,
            artifact_treatment: toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3::Plain,
            data_run_policy: toolchain_lockfile_schema::version::v3::DataRunPolicyV3::Include,
            notation: coordinate.to_string(),
            resolved_notation: resolved.to_string(),
            source,
            cache_path: artifact.cache_path,
            url: artifact.url,
            dynamic_version,
        })
    }

    pub(in crate::jar_build::engine::resolve) fn resolve_dynamic_coordinate(
        &self,
        coordinate: &MavenCoordinate,
    ) -> eyre::Result<MavenCoordinate> {
        self.cancellation_token.bail_if_cancelled()?;
        if !coordinate.version.ends_with('+') {
            self.validate_catalog_coordinate(coordinate)?;
            return Ok(coordinate.clone());
        }

        if let Some(lockfile) = &self.lockfile {
            let notation = coordinate.to_string();
            let Some(locked) = lockfile
                .dependencies
                .iter()
                .find(|dependency| dependency.notation == notation)
            else {
                eyre::bail!(
                    "Dynamic dependency {} is not present in sfm-toolchain.lock.json. Run jar build --branch {} --refresh to update the lockfile intentionally.",
                    notation,
                    lockfile.minecraft_version
                );
            };
            let resolved = MavenCoordinate::parse(&locked.resolved_notation)?;
            if resolved.version.ends_with('+') {
                eyre::bail!(
                    "sfm-toolchain.lock.json resolved {} to dynamic version {}; refresh the lockfile.",
                    notation,
                    locked.resolved_notation
                );
            }
            self.validate_catalog_coordinate(&resolved)?;
            return Ok(resolved);
        }

        let prefix = coordinate.version.trim_end_matches('+');
        let mut candidates = Vec::new();

        for repo in self.candidate_repositories(coordinate) {
            self.cancellation_token.bail_if_cancelled()?;
            let metadata_url = Self::maven_metadata_url(repo, coordinate);
            let metadata =
                match download_text_optional(&self.cancellation_token, &self.client, &metadata_url)
                {
                    Ok(metadata) => metadata,
                    Err(error) if self.cancellation_token.is_cancelled() => return Err(error),
                    Err(_) => continue,
                };

            self.cancellation_token.bail_if_cancelled()?;

            candidates.extend(
                parse_maven_versions(&metadata)
                    .into_iter()
                    .filter(|version| version.starts_with(prefix)),
            );
        }

        candidates.sort_by(|left, right| compare_version_text(left, right));
        candidates.dedup();

        let Some(version) = candidates.pop() else {
            eyre::bail!(
                "No Maven metadata version matched {} for {}:{}",
                coordinate.version,
                coordinate.group,
                coordinate.artifact
            );
        };

        Ok(MavenCoordinate {
            version,
            ..coordinate.clone()
        })
    }

    fn maven_metadata_url(repo: &Repository, coordinate: &MavenCoordinate) -> String {
        format!(
            "{}/{}/{}/maven-metadata.xml",
            repo.url.trim_end_matches('/'),
            coordinate.group.replace('.', "/"),
            coordinate.artifact
        )
    }
}
