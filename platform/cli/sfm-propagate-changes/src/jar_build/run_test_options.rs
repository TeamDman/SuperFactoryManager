#[derive(Clone, Copy, Debug, Default)]
pub enum RunTestAction {
    #[default]
    Run,
    List,
    Compile,
}

#[derive(Clone, Debug, Default)]
pub struct RunTestOptions {
    pub(crate) authority: Option<std::sync::Arc<super::engine::JunitAuthority>>,
    pub executable: crate::cli::invocation_executable::InvocationExecutable,
    pub action: RunTestAction,
    pub filter: Option<String>,
    pub no_capture: bool,
    pub icon_coverage: Option<(std::path::PathBuf, String)>,
}
