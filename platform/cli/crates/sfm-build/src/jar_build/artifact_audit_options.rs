use super::BuildSelection;
use super::ErrorAction;
use super::Parallelism;
use crate::paths::AppHome;
use crate::paths::CacheHome;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct ArtifactAuditOptions {
    pub app_home: AppHome,
    pub cache_home: CacheHome,
    pub selection: BuildSelection,
    pub report_json: Option<PathBuf>,
    pub require_portable_artifacts: bool,
    pub error_action: ErrorAction,
    pub parallelism: Parallelism,
}
