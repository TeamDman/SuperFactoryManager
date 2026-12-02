use crate::jar_build::engine::ArtifactPortabilityAudit;
use crate::jar_build::engine::ArtifactPortabilityInput;
use crate::jar_build::engine::ArtifactPortabilityIssue;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::engine_mappings_compare_artifacts::artifact_provenance;
use crate::jar_build::engine::engine_mappings_compare_artifacts::portable_cache_path;
use crate::jar_build::engine::engine_mappings_compare_artifacts::read_artifact_provenance;
use crate::jar_build::hash::ContentHash;
use crate::jar_build::hash::ContentHashAlgorithm;
use eyre::Result;
use rayon::iter::IntoParallelRefIterator;
use rayon::iter::ParallelIterator;
use sfm_lockfile::ArtifactSource;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

#[expect(
    clippy::too_many_lines,
    reason = "Artifact portability audit is a linear report builder; splitting it would obscure the ordering."
)]
pub(in crate::jar_build::engine) fn artifact_portability_audit(
    plan: &BuildPlan,
) -> Result<ArtifactPortabilityAudit> {
    let mut inputs = BTreeMap::<(Option<String>, PathBuf), ArtifactPortabilityInput>::new();
    for artifact in &plan.artifacts {
        push_artifact_portability_input(
            plan,
            &mut inputs,
            ArtifactPortabilityInput {
                coordinate: artifact
                    .provenance
                    .coordinate
                    .clone()
                    .or_else(|| artifact.coordinate.clone()),
                source: artifact.provenance.source.clone(),
                cache_path: artifact.cache_path.clone(),
                original_path: artifact.provenance.original_path.clone(),
                source_relative_path: artifact.provenance.source_relative_path.clone(),
                source_git: artifact.provenance.source_git.clone(),
                source_build: artifact.provenance.source_build.clone(),
            },
        );
    }
    let dependency_provenance = {
        let _span = tracing::debug_span!(
            target: ENGINE_TRACE_TARGET,
            "artifact_portability_dependency_inputs",
            dependencies = plan.dependencies.len()
        )
        .entered();
        plan.dependencies
            .par_iter()
            .map(|dependency| {
                let _span = tracing::debug_span!(
                    target: ENGINE_TRACE_TARGET,
                    "artifact_portability_dependency_input",
                    coordinate = %dependency.resolved_notation,
                    cache_path = %dependency.cache_path.display()
                )
                .entered();
                let actual_hash =
                    ContentHash::from_path(&dependency.cache_path, ContentHashAlgorithm::Blake3)?;
                let provenance =
                    read_artifact_provenance(&dependency.cache_path)?.unwrap_or_else(|| {
                        artifact_provenance(
                            ArtifactSource::ExistingSfmCacheUnknown,
                            Some(dependency.resolved_notation.clone()),
                            None,
                            None,
                            None,
                            None,
                            actual_hash,
                        )
                    });

                eyre::Ok((dependency, provenance))
            })
            .collect::<Vec<Result<_>>>()
            .into_iter()
            .collect::<Result<Vec<_>>>()?
    };

    for (dependency, provenance) in dependency_provenance {
        push_artifact_portability_input(
            plan,
            &mut inputs,
            ArtifactPortabilityInput {
                coordinate: provenance
                    .coordinate
                    .clone()
                    .or_else(|| Some(dependency.resolved_notation.clone())),
                source: provenance.source,
                cache_path: dependency.cache_path.clone(),
                original_path: provenance.original_path,
                source_relative_path: provenance.source_relative_path,
                source_git: provenance.source_git,
                source_build: provenance.source_build,
            },
        );
    }

    let total_artifacts = inputs.len();
    let mut portable_artifacts = 0usize;
    let mut explicit_source_artifacts = 0usize;
    let mut local_cache_artifacts = 0usize;
    let mut unknown_cache_artifacts = 0usize;
    let mut issues = Vec::new();

    for input in inputs.into_values() {
        if input.source.is_fresh_slate_portable() {
            portable_artifacts += 1;
            continue;
        }

        match input.source {
            ArtifactSource::ExplicitSource => explicit_source_artifacts += 1,
            ArtifactSource::ExistingSfmCacheUnknown => unknown_cache_artifacts += 1,
            ArtifactSource::SourceBuild => {}
            ref source if source.is_local_cache() => local_cache_artifacts += 1,
            _ => {}
        }
        issues.push(ArtifactPortabilityIssue {
            coordinate: input.coordinate,
            source: input.source.clone(),
            cache_path: portable_cache_path(plan, &input.cache_path),
            original_path: input.original_path,
            source_relative_path: input.source_relative_path,
            source_git: input.source_git,
            source_build: input.source_build,
            reason: artifact_portability_reason(&input.source).to_string(),
            remediation: artifact_portability_remediation(&input.source).to_string(),
        });
    }

    let non_portable_artifacts = issues.len();
    Ok(ArtifactPortabilityAudit {
        fresh_slate_portable: non_portable_artifacts == 0,
        total_artifacts,
        portable_artifacts,
        non_portable_artifacts,
        explicit_source_artifacts,
        local_cache_artifacts,
        unknown_cache_artifacts,
        issues,
    })
}

fn push_artifact_portability_input(
    plan: &BuildPlan,
    inputs: &mut BTreeMap<(Option<String>, PathBuf), ArtifactPortabilityInput>,
    input: ArtifactPortabilityInput,
) {
    let key = (
        input.coordinate.clone(),
        portable_cache_path(plan, &input.cache_path),
    );
    inputs.entry(key).or_insert(input);
}

fn artifact_portability_reason(source: &ArtifactSource) -> &'static str {
    match source {
        ArtifactSource::ExplicitSource => {
            "artifact was imported from an explicit local artifact source"
        }
        ArtifactSource::SourceBuild => {
            "artifact can be recreated from recorded source build provenance"
        }
        ArtifactSource::LocalM2Cache => "artifact was bootstrapped from the local Maven cache",
        ArtifactSource::LocalGradleModuleCache => {
            "artifact was bootstrapped from the local Gradle module cache"
        }
        ArtifactSource::ExistingSfmCacheUnknown => {
            "artifact exists in the SFM cache without a provenance sidecar"
        }
        ArtifactSource::RemoteMaven | ArtifactSource::RemoteHttp => {
            "artifact can be resolved from configured remote provenance"
        }
    }
}

fn artifact_portability_remediation(source: &ArtifactSource) -> &'static str {
    match source {
        ArtifactSource::ExplicitSource => {
            "publish or host the artifact in a configured repository, provide the same source with --artifact-source, or add a reproducible source-build/import step"
        }
        ArtifactSource::LocalM2Cache | ArtifactSource::LocalGradleModuleCache => {
            "resolve the artifact from a configured remote repository or re-import it from an explicit source so the lockfile does not depend on Maven-created local caches"
        }
        ArtifactSource::ExistingSfmCacheUnknown => {
            "refresh the artifact from remote Maven/HTTP or import it from an explicit source so SFM records provenance"
        }
        ArtifactSource::SourceBuild | ArtifactSource::RemoteMaven | ArtifactSource::RemoteHttp => {
            "no remediation required"
        }
    }
}

pub(in crate::jar_build::engine) fn enforce_portable_artifacts(plan: &BuildPlan) -> Result<()> {
    if plan.artifact_portability.fresh_slate_portable {
        return Ok(());
    }

    let mut message = format!(
        "Artifact portability audit failed for {}: {} non-portable artifact(s)",
        plan.target_label(),
        plan.artifact_portability.non_portable_artifacts
    );
    for issue in plan.artifact_portability.issues.iter().take(10) {
        let coordinate = issue.coordinate.as_deref().unwrap_or("<unknown>");
        write!(
            message,
            "\n- {coordinate} [{}] at {}: {}",
            issue.source.label(),
            issue.cache_path.display(),
            issue.remediation
        )?;
    }
    if plan.artifact_portability.issues.len() > 10 {
        write!(
            message,
            "\n- ... and {} more",
            plan.artifact_portability.issues.len() - 10
        )?;
    }
    eyre::bail!(message);
}
