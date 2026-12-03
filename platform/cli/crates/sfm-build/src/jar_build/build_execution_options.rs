/// Controls the compilation step and acquisition of its build lock.
#[derive(Clone, Copy, Debug, Default)]
pub struct BuildExecutionOptions {
    pub explain_rebuild: bool,
    pub dry_run: bool,
    pub wait_for_build_lock: bool,
}
