use crate::jar_build::BuildSelection;
use crate::jar_build::ErrorAction;
use crate::jar_build::Parallelism;
use crate::paths::AppHome;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct CompareOptions {
    pub app_home: AppHome,
    pub selection: BuildSelection,
    pub gradle_jar: Option<PathBuf>,
    pub rust_jar: Option<PathBuf>,
    pub report_json: Option<PathBuf>,
    pub strict_manifest: bool,
    pub error_action: ErrorAction,
    pub parallelism: Parallelism,
}
