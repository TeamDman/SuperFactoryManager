use eyre::Result;
use eyre::ensure;

pub const MAX_CORE_FILE_BYTES: u64 = 16 * 1024 * 1024;

pub const MAX_CORE_PROJECTION_BYTES: u64 = 512 * 1024 * 1024;

pub(in crate::source_projection) fn add_to_budget(current: u64, additional: u64) -> Result<u64> {
    let next = current
        .checked_add(additional)
        .ok_or_else(|| eyre::eyre!("core projection byte budget overflow"))?;
    ensure!(
        next <= MAX_CORE_PROJECTION_BYTES,
        "core projection source/output bytes exceed the {MAX_CORE_PROJECTION_BYTES}-byte limit"
    );
    Ok(next)
}
