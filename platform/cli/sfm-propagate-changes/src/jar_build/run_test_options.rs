use super::engine::JunitAuthority;
use crate::cli::invocation_executable::InvocationExecutable;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default)]
pub enum RunTestAction {
    #[default]
    Run,
    List,
    Compile,
}

#[derive(Clone, Debug, Default)]
pub struct RunTestOptions {
    pub(crate) authority: Option<Arc<JunitAuthority>>,
    pub executable: InvocationExecutable,
    pub action: RunTestAction,
    pub filter: Option<String>,
    pub no_capture: bool,
    pub icon_coverage: Option<(PathBuf, String)>,
}
