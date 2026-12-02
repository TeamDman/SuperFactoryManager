use std::process::ExitStatus;

#[derive(Debug)]
pub(in crate::jar_build::engine) struct CancellableOutput {
    pub(in crate::jar_build::engine) status: ExitStatus,
    pub(in crate::jar_build::engine) stdout: Vec<u8>,
    pub(in crate::jar_build::engine) stderr: Vec<u8>,
    pub(in crate::jar_build::engine) cancelled: bool,
}
