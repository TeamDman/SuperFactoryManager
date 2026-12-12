use super::matrix_inputs::MatrixInputs;
use crate::cli::InvocationHomes;
use eyre::Result;
use sfm_build::jar_build::BuildCacheOptions;
use sfm_build::jar_build::ProjectBuildOptions;
use sfm_build::jar_build::engine::JunitAuthority;
use sfm_core::cancellation::CancellationToken;
use sfm_projection::core_catalog::CoreCatalog;
use sfm_projection::verify_matrix::ProjectionCounts;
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
    pub(super) read_workers: usize,
    #[expect(
        clippy::option_option,
        reason = "Preserve Figue's absent, bare and path-scoped --allow-dirty contract"
    )]
    pub(super) allow_dirty: Option<Option<String>>,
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

    pub(super) fn build_options(&self) -> ProjectBuildOptions {
        ProjectBuildOptions {
            cache: BuildCacheOptions {
                root: self.cache_root.clone(),
                refresh: false,
            },
            java_home: self.java_home.clone(),
            ..Default::default()
        }
    }
}
