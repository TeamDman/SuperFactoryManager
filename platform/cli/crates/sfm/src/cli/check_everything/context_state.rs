use super::matrix_inputs::MatrixInputs;
use crate::cancellation::CancellationToken;
use crate::cli::InvocationHomes;
use crate::jar_build::BuildMode;
use crate::jar_build::BuildOptions;
use crate::jar_build::BuildSelection;
use crate::jar_build::ErrorAction;
use crate::jar_build::Parallelism;
use crate::jar_build::engine::JunitAuthority;
use crate::source_projection::ProjectionName;
use crate::source_projection::core_catalog::CoreCatalog;
use crate::source_projection::verify_matrix::ProjectionCounts;
use eyre::Result;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::OnceLock;

pub(super) struct ContextState<'a> {
    pub(super) selected: &'a [String],
    pub(super) junit: OnceLock<Result<Option<Arc<JunitAuthority>>, String>>,
    pub(super) inputs: &'a MatrixInputs,
    pub(super) catalog: &'a CoreCatalog,
    pub(super) homes: &'a InvocationHomes,
    pub(super) state_root: PathBuf,
    pub(super) filter: String,
    pub(super) junit_filter: Option<String>,
    pub(super) output_name: Option<String>,
    pub(super) java_home: Option<PathBuf>,
    pub(super) cache_root: Option<PathBuf>,
    pub(super) min_free_bytes: u64,
    pub(super) fresh: bool,
    pub(super) run_id: String,
    pub(super) checks: BTreeMap<String, Result<ProjectionCounts>>,
    pub(super) checks_started: String,
    pub(super) checks_ended: String,
}

impl ContextState<'_> {
    pub(super) fn junit_authority(
        &self,
        cancel: &CancellationToken,
    ) -> Result<Option<Arc<JunitAuthority>>> {
        self.junit
            .get_or_init(|| {
                JunitAuthority::capture(
                    self.catalog.repo_root.as_path(),
                    self.selected.iter().map(String::as_str),
                    self.cache_root.as_deref(),
                    cancel,
                )
                .map_err(|error| format!("{error:#}"))
            })
            .as_ref()
            .cloned()
            .map_err(|error| eyre::eyre!("{error}"))
    }

    pub(super) fn build_options(&self, key: &str) -> Result<BuildOptions> {
        Ok(BuildOptions {
            app_home: self.homes.app_home().clone(),
            host: self.homes.host().clone(),
            java_trust: self.homes.java_trust().clone(),
            cache_home: self.homes.available_cache_home().cloned(),
            selection: BuildSelection::Projection {
                repo_root: self.catalog.repo_root.clone(),
                projections: vec![ProjectionName::parse(key)?],
            },
            cache_root: self.cache_root.clone(),
            refresh: false,
            skip_source_checks: false,
            explain_rebuild: false,
            plan_json: None,
            output_name: None,
            java_home: self.java_home.clone(),
            dry_run: false,
            allow_local_artifact_cache: false,
            artifact_sources: Vec::new(),
            require_portable_artifacts: false,
            error_action: ErrorAction::default(),
            parallelism: Parallelism::default(),
            wait_for_build_lock: false,
            mode: BuildMode::Build,
        })
    }
}
