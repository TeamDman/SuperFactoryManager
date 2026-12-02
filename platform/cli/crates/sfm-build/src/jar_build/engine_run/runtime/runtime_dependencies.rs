use super::super::build_execution::execution_context::ExecutionContext;
use super::super::build_execution::forge_build_holds::DependencyRemapHold;
use crate::jar_build::ArtifactId;
use crate::jar_build::ArtifactPurpose;
use crate::jar_build::RunKind;
use crate::jar_build::RunOptions;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::copied_neogradle_dependency_output_path;
#[cfg(windows)]
use crate::jar_build::engine::dependency_remap_cache;
#[cfg(windows)]
use crate::jar_build::engine::forge_preparation_cache;
#[cfg(target_os = "linux")]
use crate::jar_build::engine::linux_forge_cache;
use crate::jar_build::engine::remapped_dependency_output_path;
use crate::jar_build::engine::resolve::Resolver;
use crate::jar_build::engine::resolved_artifact_hash;
use crate::jar_build::hash::ContentHash;
use crate::jar_build::hash::ContentHashAlgorithm;
use crate::toolchain_lockfile_schema;
use eyre::Context as _;
use std::fs::File;
use std::path::Path;
use std::path::PathBuf;
use zip::ZipArchive;

pub(in crate::jar_build) fn should_include_project_run_dependencies(
    kind: RunKind,
    run_options: &RunOptions,
) -> bool {
    !is_solo_client_like_launch(kind, run_options)
}

pub(in crate::jar_build) fn should_include_plain_run_dependencies(
    kind: RunKind,
    run_options: &RunOptions,
) -> bool {
    should_include_project_run_dependencies(kind, run_options)
        || matches!(kind, RunKind::Client | RunKind::ClientSmoke)
}

pub(super) fn is_solo_client_like_launch(kind: RunKind, run_options: &RunOptions) -> bool {
    run_options.client_solo && matches!(kind, RunKind::Client | RunKind::ClientSmoke)
}

pub(super) fn resolve_run_plain_dependencies(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
    kind: RunKind,
) -> eyre::Result<Vec<PathBuf>> {
    let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_run_plain_dependencies", kind = %kind.command_name())
        .entered();
    let dependencies = context.plan.parsed_dependencies()?;
    let mut artifacts = Vec::new();
    for (index, dependency) in dependencies
        .iter()
        .filter(|dependency| {
            !dependency.loader_managed()
                && dependency_selected_for_run(
                    &dependency.configuration,
                    dependency.data_run_policy,
                    kind,
                )
                && !is_api_classifier(&dependency.coordinate)
        })
        .enumerate()
    {
        artifacts.push((
            ArtifactId::from(format!("run-plain-dependency-{index}")),
            dependency.coordinate.clone(),
            ArtifactPurpose::from("Forge userdev run classpath"),
        ));
    }
    let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
        "resolve_run_plain_dependencies_resolve_artifacts",
        dependencies = artifacts.len()
    )
    .entered();
    Ok(resolver
        .resolve_artifacts(artifacts)?
        .into_iter()
        .map(|artifact| artifact.cache_path)
        .collect())
}

pub(in crate::jar_build::engine) fn is_api_classifier(coordinate: &MavenCoordinate) -> bool {
    coordinate.classifier.as_deref() == Some("api")
}

#[expect(
    clippy::too_many_lines,
    reason = "Keep original configuration order and platform-specific held remap admission together."
)]
pub(super) fn resolve_run_deobf_dependencies(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
    kind: RunKind,
) -> eyre::Result<(Vec<PathBuf>, Vec<DependencyRemapHold>)> {
    #[cfg(windows)]
    use self::forge_preparation_cache::managed_remap_receipt::MissingSeal;

    let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_run_deobf_dependencies", kind = %kind.command_name())
        .entered();
    let dependency_output = context.plan.cache_dir.join("dependencies");
    let mapping_path = context.forge_mapping_path("srg_to_official.tsrg")?;
    if !mapping_path.is_file() {
        eyre::bail!(
            "{} requires generated dependency mappings first: {}",
            kind.command_name(),
            mapping_path.display()
        );
    }
    #[cfg(windows)]
    let remap_authority = if forge_preparation_cache::eligible(context) {
        forge_preparation_cache::ForgePreparationInputs::prepare_remap(context, &mapping_path)?
    } else {
        None
    };
    #[cfg(windows)]
    if let Some(owner) = &remap_authority {
        owner.recheck(context)?;
    }
    let mut selected = Vec::new();
    for dependency in context.plan.dependencies.iter().filter(|dependency| {
        dependency.artifact_treatment
            == toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3::LoaderManagedMod
            && dependency_selected_for_run(
                &dependency.configuration,
                dependency.data_run_policy,
                kind,
            )
    }) {
        let coordinate = MavenCoordinate::parse(&dependency.resolved_notation)?;
        if is_api_classifier(&coordinate) {
            continue;
        }
        let index = selected.len();
        selected.push((dependency, coordinate, index));
    }
    let artifacts = selected
        .iter()
        .map(|(dependency, coordinate, index)| {
            (
                ArtifactId::from(format!("run-deobf-dependency-{index}")),
                coordinate.clone(),
                ArtifactPurpose::from(format!("{} runtime dependency", dependency.configuration)),
            )
        })
        .collect::<Vec<_>>();
    let resolved_artifacts = {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
            "resolve_run_deobf_dependencies_resolve_artifacts",
            dependencies = artifacts.len()
        )
        .entered();
        resolver.resolve_artifacts(artifacts)?
    };
    #[cfg(target_os = "linux")]
    if linux_forge_cache::eligible(context.plan) {
        let rows = selected
            .iter()
            .zip(&resolved_artifacts)
            .map(|((_, coordinate, _), artifact)| (artifact, coordinate))
            .collect::<Vec<_>>();
        return Ok((linux_forge_cache::remaps(context, &rows, true)?, Vec::new()));
    }
    #[cfg(windows)]
    let admitted_hash = remap_authority
        .as_ref()
        .map(forge_preparation_cache::ForgePreparationInputs::mapping_hash)
        .transpose()?;
    #[cfg(not(windows))]
    let admitted_hash = None;
    let mapping_hash = match admitted_hash {
        Some(hash) => hash,
        None => ContentHash::from_path(&mapping_path, ContentHashAlgorithm::Blake3)?,
    };
    let mut output = Vec::new();
    let mut held_remaps = Vec::new();
    for ((_, coordinate, _), artifact) in selected.into_iter().zip(resolved_artifacts) {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
            "resolve_run_deobf_dependency_output",
            coordinate = %coordinate,
            artifact = %artifact.cache_path.display()
        )
        .entered();
        context.assert_allowed_input(&artifact.cache_path)?;
        let artifact_hash = resolved_artifact_hash(&artifact)?;
        let remapped = remapped_dependency_output_path(
            &dependency_output,
            &artifact_hash,
            &mapping_hash,
            &coordinate,
        );
        #[cfg(windows)]
        if let Some(owner) = &remap_authority
            && let Some(held) = dependency_remap_cache::hold_for_runtime(
                context,
                &artifact.cache_path,
                &coordinate.to_string(),
                artifact_hash,
                owner.fingerprint(),
                MissingSeal::VerifyAndPublish,
            )?
        {
            context.assert_allowed_input(held.path())?;
            output.push(held.path().to_path_buf());
            held_remaps.push(held);
            continue;
        }
        if !remapped.is_file() {
            eyre::bail!(
                "{} requires remapped dependency jar {}. Run jar build first.",
                kind.command_name(),
                remapped.display()
            );
        }
        context.assert_allowed_input(&remapped)?;
        output.push(remapped);
    }
    #[cfg(windows)]
    if let Some(owner) = &remap_authority {
        owner.recheck(context)?;
    }
    Ok((output, held_remaps))
}

pub(super) fn resolve_neogradle_run_dependencies(
    context: &ExecutionContext<'_>,
    kind: RunKind,
    options: &RunOptions,
) -> eyre::Result<(Vec<PathBuf>, Vec<PathBuf>)> {
    use toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3;
    let include_libraries = should_include_plain_run_dependencies(kind, options);
    let include_mods = should_include_project_run_dependencies(kind, options);
    let _span =
        tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_neogradle_run_dependencies", kind = %kind.command_name())
            .entered();
    let dependency_output = context.plan.cache_dir.join("dependencies");
    let mut libraries = Vec::new();
    let mut mods = Vec::new();
    for dependency in context.plan.dependencies.iter().filter(|dependency| {
        (include_mods || dependency.artifact_treatment != ArtifactTreatmentV3::LoaderManagedMod)
            && dependency_selected_for_run(
                &dependency.configuration,
                dependency.data_run_policy,
                kind,
            )
    }) {
        let Ok(coordinate) = MavenCoordinate::parse(&dependency.resolved_notation) else {
            continue;
        };
        if is_api_classifier(&coordinate) {
            continue;
        }
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
            "resolve_neogradle_run_dependency_output",
            coordinate = %coordinate,
            configuration = %dependency.configuration
        )
        .entered();
        let copied = copied_neogradle_dependency_output_path(
            &dependency_output,
            &dependency.configuration,
            &coordinate,
        );
        if !copied.is_file() {
            eyre::bail!(
                "{} requires copied NeoGradle dependency jar {}. Run jar build first.",
                kind.command_name(),
                copied.display()
            );
        }
        context.assert_allowed_input(&copied)?;
        // Older release locks describe how Gradle handled the dependency at
        // compile time. NeoForge discovers mod descriptors on its userdev path.
        let is_mod = dependency.artifact_treatment == ArtifactTreatmentV3::LoaderManagedMod
            || neogradle_has_mod_descriptor(&copied)?;
        if is_mod {
            if include_mods {
                mods.push(copied);
            }
        } else if include_libraries {
            libraries.push(copied);
        }
    }

    Ok((libraries, mods))
}

pub(in crate::jar_build::engine) fn neogradle_has_mod_descriptor(
    path: &Path,
) -> eyre::Result<bool> {
    let archive = ZipArchive::new(File::open(path)?)
        .wrap_err_with(|| format!("reading NeoForge runtime dependency {}", path.display()))?;
    Ok(["META-INF/neoforge.mods.toml", "META-INF/mods.toml"]
        .iter()
        .any(|descriptor| archive.index_for_name(descriptor).is_some()))
}

pub(in crate::jar_build::engine) fn run_dependency_configurations(
    kind: RunKind,
) -> &'static [&'static str] {
    match kind {
        RunKind::Data => &["jarJar"],
        RunKind::Test => &[
            "implementation",
            "compileOnly",
            "runtimeOnly",
            "testImplementation",
            "testCompileOnly",
            "testRuntimeOnly",
            "transitiveRuntime",
        ],
        RunKind::Client
        | RunKind::ClientSmoke
        | RunKind::ClientPuppet
        | RunKind::GameTestPreview
        | RunKind::Server
        | RunKind::GameTestServer => &[
            "implementation",
            "jarJar",
            "runtimeOnly",
            "gametestImplementation",
            "gametestRuntimeOnly",
            "transitiveRuntime",
        ],
    }
}

pub(in crate::jar_build::engine) fn dependency_selected_for_run(
    configuration: &str,
    data_run_policy: toolchain_lockfile_schema::version::v3::DataRunPolicyV3,
    kind: RunKind,
) -> bool {
    if matches!(kind, RunKind::Data) {
        return data_run_policy == toolchain_lockfile_schema::version::v3::DataRunPolicyV3::Include
            && matches!(
                configuration,
                "implementation" | "compileOnly" | "runtimeOnly" | "jarJar"
            );
    }
    run_dependency_configurations(kind).contains(&configuration)
}
