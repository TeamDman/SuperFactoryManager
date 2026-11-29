use eyre::Result;
use std::os::windows::io::AsRawHandle;
use std::process::Child;
use std::ptr::from_ref;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::AssignProcessToJobObject;
use windows::Win32::System::JobObjects::CreateJobObjectW;
use windows::Win32::System::JobObjects::JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
use windows::Win32::System::JobObjects::JOBOBJECT_EXTENDED_LIMIT_INFORMATION;
use windows::Win32::System::JobObjects::JobObjectExtendedLimitInformation;
use windows::Win32::System::JobObjects::SetInformationJobObject;
use windows::core::Owned;

pub(super) fn attach(child: &mut Child) -> Result<Owned<HANDLE>> {
    let job = new_job().and_then(|job| {
        // SAFETY: the child and job each own their handle throughout assignment.
        unsafe { AssignProcessToJobObject(*job, HANDLE(child.as_raw_handle())) }?;
        Ok(job)
    });
    if job.is_err() {
        let _ = child.kill();
        child.wait()?;
    }
    job
}

fn new_job() -> Result<Owned<HANDLE>> {
    // SAFETY: default security and an unnamed job require no pointers.
    let raw = unsafe { CreateJobObjectW(None, None) }?;
    // SAFETY: CreateJobObjectW returned a new owned handle.
    let job = unsafe { Owned::new(raw) };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    let size = u32::try_from(size_of_val(&limits))?;
    // SAFETY: limits provides the requested size and layout for this live job.
    unsafe {
        SetInformationJobObject(
            *job,
            JobObjectExtendedLimitInformation,
            from_ref(&limits).cast(),
            size,
        )
    }?;
    Ok(job)
}
