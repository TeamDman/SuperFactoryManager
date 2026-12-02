use std::path::PathBuf;

#[derive(Debug)]
pub(super) struct GameTestBisectAttempt {
    pub(super) run_number: usize,
    pub(super) selected_tests: Vec<String>,
    pub(super) failed_tests: Vec<String>,
    pub(super) target_failed: bool,
    pub(super) saved_log: PathBuf,
}
