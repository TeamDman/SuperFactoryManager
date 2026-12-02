use super::context_state::ContextState;
use super::stage::Stage;
use eyre::Result;
use eyre::ensure;
#[cfg(target_os = "linux")]
use rustix::fs::statvfs;
#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
#[cfg(windows)]
use std::ptr::null_mut;

fn is_plain(key: &str) -> bool {
    key.starts_with("sfm-4.34.0/mc-") || key.starts_with("sfm-4.35.0/mc-")
}

pub(super) fn stage_preflight(
    ctx: &ContextState<'_>,
    key: &str,
    project: &Path,
    stage: Stage,
) -> Result<()> {
    if !matches!(stage, Stage::Check | Stage::Sync) && ctx.min_free_bytes > 0 {
        let free = free_bytes(project)?;
        ensure!(
            free >= ctx.min_free_bytes,
            "free space {free} below {} bytes",
            ctx.min_free_bytes
        );
    }
    ensure!(
        !matches!(stage, Stage::Compile | Stage::Jar)
            || !is_plain(key)
            || ctx.output_name.is_some(),
        "use --output-name for a catalog candidate JAR"
    );
    ensure!(
        stage != Stage::Headless
            || ctx.filter != "*"
            || !(key.contains("extended") || key.contains("visual")),
        "manual visual GameTest may be selected; supply a bounded --headless-filter"
    );
    Ok(())
}

#[cfg(windows)]
fn free_bytes(path: &Path) -> Result<u64> {
    #[link(name = "Kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            path: *const u16,
            available: *mut u64,
            total: *mut u64,
            free: *mut u64,
        ) -> i32;
    }
    let drive = path
        .ancestors()
        .last()
        .ok_or_else(|| eyre::eyre!("path has no drive"))?;
    let wide = drive
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let mut available = 0_u64;
    // SAFETY: the null-terminated path and output pointer remain live for this call.
    let ok =
        unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &raw mut available, null_mut(), null_mut()) };
    ensure!(ok != 0, "cannot measure free space for {}", path.display());
    Ok(available)
}
#[cfg(target_os = "linux")]
fn free_bytes(path: &Path) -> Result<u64> {
    let available = statvfs(path)?;
    Ok(available.f_bavail.saturating_mul(available.f_frsize))
}

#[cfg(not(any(windows, target_os = "linux")))]
fn free_bytes(_path: &Path) -> Result<u64> {
    eyre::bail!("check-everything capacity preflight is not implemented on this OS")
}
