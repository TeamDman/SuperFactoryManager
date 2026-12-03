use eyre::WrapErr;
#[cfg(windows)]
use std::mem::forget;
#[cfg(windows)]
use std::os::windows::io::AsRawHandle;
use std::process::Child;
use std::process::Command;
#[cfg(windows)]
use std::ptr::from_ref as ptr_from_ref;
#[cfg(windows)]
use windows::Win32::Foundation::CloseHandle;
#[cfg(windows)]
use windows::Win32::Foundation::HANDLE;
#[cfg(windows)]
use windows::Win32::System::JobObjects::AssignProcessToJobObject;
#[cfg(windows)]
use windows::Win32::System::JobObjects::CreateJobObjectW;
#[cfg(windows)]
use windows::Win32::System::JobObjects::JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
#[cfg(windows)]
use windows::Win32::System::JobObjects::JOB_OBJECT_LIMIT_PROCESS_MEMORY;
#[cfg(windows)]
use windows::Win32::System::JobObjects::JOBOBJECT_EXTENDED_LIMIT_INFORMATION;
#[cfg(windows)]
use windows::Win32::System::JobObjects::JobObjectExtendedLimitInformation;
#[cfg(windows)]
use windows::Win32::System::JobObjects::SetInformationJobObject;
#[cfg(windows)]
use windows::Win32::System::Threading::GetCurrentProcess;

// Real 1.19.2 dependency evidence puts `LevelRenderer.java` at about 546 MiB
// and the resolution-heavy `BlockModelGenerators.java` at about 1.106 GiB
// private memory. Keep a hard ceiling with bounded headroom while shard
// bisection controls multi-source aggregation independently.
pub(super) const WORKER_MEMORY_LIMIT_BYTES: usize = 1536 * 1024 * 1024;
const REFRESH_PARENT_MEMORY_LIMIT_BYTES: usize = 1536 * 1024 * 1024;

/// Put the refresh coordinator itself under a hard process-memory ceiling.
/// This bounds compact index accumulation independently from parser workers.
///
/// # Errors
///
/// Returns an error before refresh begins if the operating system cannot
/// enforce the ceiling.
#[cfg(windows)]
pub fn enforce_refresh_parent_memory_limit() -> eyre::Result<()> {
    let memory_limit = create_memory_limit_job()?;
    set_job_memory_limit(&memory_limit, REFRESH_PARENT_MEMORY_LIMIT_BYTES, false)?;
    // SAFETY: `GetCurrentProcess` has no preconditions and returns a pseudo
    // handle valid for the lifetime of this process.
    let current_process = unsafe { GetCurrentProcess() };
    assign_process_to_memory_job(&memory_limit, current_process)?;
    forget(memory_limit);
    Ok(())
}

#[cfg(not(windows))]
pub fn enforce_refresh_parent_memory_limit() -> eyre::Result<()> {
    Ok(())
}

#[cfg(windows)]
pub(super) struct WorkerMemoryLimit(HANDLE);

#[cfg(windows)]
impl Drop for WorkerMemoryLimit {
    fn drop(&mut self) {
        // SAFETY: this handle was returned by `CreateJobObjectW`, remains owned
        // by this guard, and is closed exactly once here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

#[cfg(windows)]
fn create_memory_limit_job() -> eyre::Result<WorkerMemoryLimit> {
    // SAFETY: null security attributes and no name request an ordinary private
    // job object; both optional arguments satisfy the Win32 contract.
    let handle = unsafe { CreateJobObjectW(None, None) }?;
    Ok(WorkerMemoryLimit(handle))
}

#[cfg(windows)]
fn set_job_memory_limit(
    job: &WorkerMemoryLimit,
    bytes: usize,
    kill_on_close: bool,
) -> eyre::Result<()> {
    let mut information = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    information.BasicLimitInformation.LimitFlags = if kill_on_close {
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PROCESS_MEMORY
    } else {
        JOB_OBJECT_LIMIT_PROCESS_MEMORY
    };
    information.ProcessMemoryLimit = bytes;
    let information_size = u32::try_from(size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>())
        .wrap_err("Job Object information size does not fit the Win32 API")?;
    // SAFETY: `job` owns a live Job Object handle, the pointer references the
    // declared information type for the duration of the call, and the byte
    // count is the exact size of that type.
    unsafe {
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            ptr_from_ref(&information).cast(),
            information_size,
        )
    }?;
    Ok(())
}

#[cfg(windows)]
fn assign_process_to_memory_job(job: &WorkerMemoryLimit, process: HANDLE) -> eyre::Result<()> {
    // SAFETY: `job` owns a live Job Object handle and `process` is either the
    // current-process pseudo handle or a live child process handle.
    unsafe { AssignProcessToJobObject(job.0, process) }?;
    Ok(())
}

#[cfg(windows)]
pub(super) fn spawn_memory_limited_worker(
    command: &mut Command,
) -> eyre::Result<(Child, WorkerMemoryLimit)> {
    let memory_limit = create_memory_limit_job()?;
    set_job_memory_limit(&memory_limit, WORKER_MEMORY_LIMIT_BYTES, true)?;
    let mut child = command.spawn()?;
    let process = HANDLE(child.as_raw_handle());
    if let Err(error) = assign_process_to_memory_job(&memory_limit, process) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    Ok((child, memory_limit))
}

#[cfg(not(windows))]
pub(super) fn spawn_memory_limited_worker(command: &mut Command) -> eyre::Result<(Child, ())> {
    Ok((command.spawn()?, ()))
}
