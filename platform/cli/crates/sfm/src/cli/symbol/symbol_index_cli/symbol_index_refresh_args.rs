use super::classfile_stub_sources::materialize_classfile_stub_source;
use super::held_platform_source_roots::ensure_platform_sources_unchanged;
use super::held_platform_source_roots::hold_platform_source_roots;
use super::index_source_inputs::source_inputs;
use super::index_source_preflight::managed_source_roots;
use super::index_source_preflight::preflight_resolved_index_sources;
use super::resolved_index_context::ResolvedIndexContext;
use super::resolved_index_context::acquire_locked_index_artifact_sources;
use super::resolved_index_context::resolve_selected_index_context;
use super::symbol_index_status_output::status_for_probe;
use super::symbol_index_status_output::status_output;
use crate::cli::InvocationHomes;
use crate::cli::output::CliOutput;
use chrono::Utc;
use facet::Facet;
use figue::{self as args};
use sfm_build::branch_selector::BranchSelector;
use sfm_build::dependency_classfile_stubs::is_minecraft_classfile_stub_target;
use sfm_build::dependency_sources::SourcePreflight;
use sfm_build::dependency_sources::SourceProviderFilter;
use sfm_build::dependency_sources::acquire_selected_sources;
use sfm_build::dependency_sources::acquisition_targets;
use sfm_build::jar_build::Parallelism;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::CacheHome;
use sfm_java_analysis::java_analysis::DEPENDENCY_JAVA_SYMBOL_INDEX_STREAM_SCHEMA;
use sfm_java_analysis::java_analysis::DependencyIndexBuildArtifacts;
use sfm_java_analysis::java_analysis::DependencyJavaSourceOrigin;
use sfm_java_analysis::java_analysis::DependencySymbolIndexCompleteness;
use sfm_java_analysis::java_analysis::DependencySymbolIndexCreationMetadata;
use sfm_java_analysis::java_analysis::DependencySymbolIndexManifest;
use sfm_java_analysis::java_analysis::JavaClasspathMode;
use sfm_java_analysis::java_analysis::JavaSourceWorkspace;
use sfm_java_analysis::java_analysis::build_dependency_index_sharded;
use sfm_java_analysis::java_analysis::enforce_refresh_parent_memory_limit;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::time::Instant;

#[derive(Facet, Clone, Debug)]
pub struct SymbolIndexRefreshArgs {
    /// Historical branch selector.
    #[facet(default, args::named)]
    pub branch: Option<BranchSelector>,
    /// Exact catalogued generated projection root and its emitted lock.
    #[facet(default, args::named)]
    pub project_root: Option<PathBuf>,
    /// Catalog key for a generated projection. Choose one workspace selector.
    #[facet(default, args::named)]
    pub projection: Option<String>,
    /// SFM checkout containing the projection catalog. Defaults to the current checkout.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
    /// Exact JDK for catalog-owned platform source production.
    #[facet(default, args::named)]
    pub java_home: Option<PathBuf>,
    /// Rebuild even when a managed completed index receipt matches.
    #[facet(default, args::named)]
    pub rebuild: bool,
}

impl SymbolIndexRefreshArgs {
    pub(super) fn invoke_in(
        self,
        cancellation_token: &CancellationToken,
        invocation_dir: &Path,
        cache_home: &CacheHome,
        homes: &InvocationHomes,
    ) -> eyre::Result<CliOutput> {
        let app_home = homes.app_home();
        enforce_refresh_parent_memory_limit()?;
        cancellation_token.bail_if_cancelled()?;
        let started = Instant::now();
        let mut stage_started = Instant::now();
        let resolved = resolve_selected_index_context(
            homes.host(),
            self.branch.as_ref(),
            self.project_root.as_deref(),
            invocation_dir,
            cache_home.clone(),
            self.java_home.as_deref(),
            app_home,
        )?;
        let branch = self
            .branch
            .clone()
            .unwrap_or_else(|| BranchSelector(resolved.inventory.target.branch.0.clone()));
        record_index_refresh_stage("resolve_context", &mut stage_started);
        let preflight = self.acquire_declared_sources(
            &resolved,
            &branch,
            cancellation_token,
            &mut stage_started,
            homes,
        )?;
        let filter = SourceProviderFilter::default();
        cancellation_token.bail_if_cancelled()?;
        let mut held_platform_roots = hold_platform_source_roots(&preflight)?;
        held_platform_roots.recheck()?;
        record_index_refresh_stage("hold_platform_roots", &mut stage_started);
        let completeness = if preflight.missing.is_empty() {
            DependencySymbolIndexCompleteness::Complete
        } else {
            DependencySymbolIndexCompleteness::Partial
        };
        let selected_source_inputs = source_inputs(&resolved.identity, &preflight)?;
        if managed_source_roots(&preflight, cache_home) && !self.rebuild {
            let reusable = resolved.store.reusable_completed(
                &resolved.identity,
                &selected_source_inputs,
                completeness,
                cancellation_token,
            )?;
            record_index_refresh_stage("managed_receipt_lookup", &mut stage_started);
            if let Some((manifest, probe)) = reusable {
                cancellation_token.bail_if_cancelled()?;
                held_platform_roots.recheck()?;
                let current = preflight_resolved_index_sources(&resolved, &filter)?;
                ensure_platform_sources_unchanged(&preflight, &current)?;
                record_index_refresh_stage("recheck_reused_sources", &mut stage_started);
                let output = status_output(
                    "refresh",
                    &branch,
                    &resolved,
                    &probe,
                    completeness,
                    Some(manifest.counts),
                    &preflight,
                )?;
                return Ok(CliOutput::facet_with_status(
                    output,
                    status_for_probe(probe.status),
                ));
            }
        }
        let artifacts = self.build_selected_sources(
            homes,
            &resolved,
            &preflight,
            &branch,
            invocation_dir,
            cancellation_token,
        )?;
        cancellation_token.bail_if_cancelled()?;
        held_platform_roots.recheck()?;
        let current = preflight_resolved_index_sources(&resolved, &filter)?;
        ensure_platform_sources_unchanged(&preflight, &current)?;

        let manifest = DependencySymbolIndexManifest::for_prepared_payload(
            resolved.identity.clone(),
            DependencySymbolIndexCreationMetadata {
                created_at_utc: Utc::now().to_rfc3339(),
                producer: format!("sfm-propagate-changes/{}", env!("CARGO_PKG_VERSION")),
                refresh_duration_ms: u64::try_from(started.elapsed().as_millis())
                    .unwrap_or(u64::MAX),
            },
            selected_source_inputs,
            artifacts.counts().clone(),
            completeness,
            DEPENDENCY_JAVA_SYMBOL_INDEX_STREAM_SCHEMA,
            artifacts.records_path(),
        )?;
        resolved.publish_refreshed(&branch, manifest, &artifacts, &preflight)
    }

    fn acquire_declared_sources(
        &self,
        resolved: &ResolvedIndexContext,
        branch: &BranchSelector,
        cancellation_token: &CancellationToken,
        stage_started: &mut Instant,
        homes: &InvocationHomes,
    ) -> eyre::Result<SourcePreflight> {
        acquire_locked_index_artifact_sources(homes.host(), resolved, cancellation_token)?;
        record_index_refresh_stage("acquire_locked_artifacts", stage_started);
        let filter = SourceProviderFilter::default();
        let mut preflight =
            materialize_classfile_stub_source(resolved, &filter, cancellation_token)?;
        record_index_refresh_stage("prepare_classfile_stubs", stage_started);
        let missing_targets = preflight
            .missing
            .iter()
            .filter(|missing| {
                missing.acquirable && !is_minecraft_classfile_stub_target(&missing.target)
            })
            .map(|missing| missing.target.clone())
            .collect::<BTreeSet<_>>();
        if !missing_targets.is_empty() {
            let mut targets = Vec::new();
            for target in &missing_targets {
                targets.extend(acquisition_targets(
                    &resolved.inventory,
                    Some(target),
                    false,
                    &filter,
                )?);
            }
            acquire_selected_sources(
                &resolved.inventory,
                &targets,
                branch,
                Parallelism::default(),
                cancellation_token,
                sfm_build::dependency_sources::SourceAcquisitionEnvironment {
                    app_home: homes.app_home(),
                    host: homes.host(),
                    java_trust: homes.java_trust(),
                    java_home: self.java_home.as_deref(),
                },
                &mut io::stderr(),
            )?;
            preflight = preflight_resolved_index_sources(resolved, &filter)?;
        }

        record_index_refresh_stage("acquire_declared_sources", stage_started);
        Ok(preflight)
    }

    fn build_selected_sources(
        &self,
        homes: &InvocationHomes,
        resolved: &ResolvedIndexContext,
        preflight: &SourcePreflight,
        branch: &BranchSelector,
        invocation_dir: &Path,
        cancellation_token: &CancellationToken,
    ) -> eyre::Result<DependencyIndexBuildArtifacts> {
        let host = homes.host();
        let roots = preflight
            .roots
            .iter()
            .map(|root| root.root.clone())
            .collect::<Vec<_>>();
        let origins = preflight
            .roots
            .iter()
            .enumerate()
            .map(|(index, root)| DependencyJavaSourceOrigin {
                report_root: format!("custom-{index}"),
                portable_prefix: format!("dependency/{}/{}", root.identity, root.provider_id),
                source_set: format!("dependency:{}", root.identity.replace('/', ":")),
            })
            .collect::<Vec<_>>();
        let artifacts = if roots.is_empty() {
            DependencyIndexBuildArtifacts::empty(&resolved.identity)?
        } else {
            let mut workspace = if let Some(project_root) = &self.project_root {
                JavaSourceWorkspace::resolve_generated_dependency_roots(
                    host,
                    project_root,
                    &roots,
                    &resolved.cache_home.0,
                    self.java_home.as_deref(),
                )?
            } else {
                JavaSourceWorkspace::resolve(
                    host,
                    branch.clone(),
                    &roots,
                    JavaClasspathMode::Branch,
                    invocation_dir,
                    homes.app_home(),
                )?
            };
            apply_portable_origins(&mut workspace, &origins);
            build_dependency_index_sharded(&workspace, &resolved.identity, cancellation_token)?
        };
        Ok(artifacts)
    }
}

pub(super) fn record_index_refresh_stage(stage: &'static str, started: &mut Instant) {
    tracing::info!(
        stage,
        elapsed_ms = started.elapsed().as_millis(),
        "dependency index refresh stage"
    );
    *started = Instant::now();
}

fn apply_portable_origins(
    workspace: &mut JavaSourceWorkspace,
    origins: &[DependencyJavaSourceOrigin],
) {
    let origins = origins
        .iter()
        .map(|origin| (origin.report_root.as_str(), origin))
        .collect::<BTreeMap<_, _>>();
    for file in &mut workspace.files {
        let Some((root, relative)) = file.report_path.split_once('/') else {
            continue;
        };
        let Some(origin) = origins.get(root) else {
            continue;
        };
        file.report_path = format!(
            "{}/{}",
            origin.portable_prefix.trim_end_matches('/'),
            relative
        );
        file.source_set.clone_from(&origin.source_set);
    }
}
