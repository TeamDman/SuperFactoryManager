use std::process::ExitStatus;

#[derive(Debug)]
pub(in crate::jar_build::engine::engine_run) struct LaunchOutput {
    pub(in crate::jar_build::engine::engine_run) status: ExitStatus,
    pub(in crate::jar_build::engine::engine_run) combined: String,
    pub(in crate::jar_build::engine::engine_run) timed_out: bool,
    pub(in crate::jar_build::engine::engine_run) cancelled: bool,
}
