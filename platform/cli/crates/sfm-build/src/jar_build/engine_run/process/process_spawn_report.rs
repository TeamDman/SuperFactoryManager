use std::io;

#[derive(Clone, Debug)]
pub(in crate::jar_build::engine) struct ProcessSpawnReport {
    pub(in crate::jar_build::engine) child_pid: Option<u32>,
    pub(in crate::jar_build::engine) io_error_kind: Option<String>,
    pub(in crate::jar_build::engine) raw_os_error: Option<i32>,
}

pub(in crate::jar_build::engine) fn observe_process_spawn_result<T>(
    result: io::Result<T>,
    child_pid: impl FnOnce(&T) -> u32,
    observer: impl FnOnce(&ProcessSpawnReport),
) -> io::Result<T> {
    let report = match &result {
        Ok(child) => ProcessSpawnReport {
            child_pid: Some(child_pid(child)),
            io_error_kind: None,
            raw_os_error: None,
        },
        Err(error) => ProcessSpawnReport {
            child_pid: None,
            io_error_kind: Some(format!("{:?}", error.kind())),
            raw_os_error: error.raw_os_error(),
        },
    };
    observer(&report);
    result
}
