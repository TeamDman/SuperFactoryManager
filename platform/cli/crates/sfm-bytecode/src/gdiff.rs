use crate::ByteCursor;
use eyre::Context as _;
use eyre::Result;
use eyre::ensure;

const GDIFF_MAGIC: [u8; 5] = [0xD1, 0xFF, 0xD1, 0xFF, 0x04];

/// Applies a W3C GDIFF v4 binary delta (`com.nothome.delta.GDiffPatcher` format)
/// to `base` and returns the patched bytes.
///
/// # Errors
/// Returns an error if the GDIFF header is invalid, the patch stream is truncated,
/// or a COPY command references bytes outside `base`.
pub fn apply_gdiff(base: &[u8], patch: &[u8]) -> Result<Vec<u8>> {
    let mut cursor = ByteCursor::new(patch);
    let magic = cursor.read_bytes(5)?;
    ensure!(magic == GDIFF_MAGIC, "Invalid GDIFF header magic");

    let mut output = Vec::with_capacity(base.len());
    loop {
        let command = cursor.read_u8()?;
        match command {
            0 => break,
            1..=246 => {
                let data = cursor.read_bytes(usize::from(command))?;
                output.extend_from_slice(data);
            }
            247 => {
                let len = usize::from(cursor.read_u16()?);
                let data = cursor.read_bytes(len)?;
                output.extend_from_slice(data);
            }
            248 => {
                let len = read_positive_i32(&mut cursor, "GDIFF DATA i32 length")?;
                let data = cursor.read_bytes(len)?;
                output.extend_from_slice(data);
            }
            249 => {
                let offset = usize::from(cursor.read_u16()?);
                let len = usize::from(cursor.read_u8()?);
                copy_slice(base, &mut output, offset, len)?;
            }
            250 => {
                let offset = usize::from(cursor.read_u16()?);
                let len = usize::from(cursor.read_u16()?);
                copy_slice(base, &mut output, offset, len)?;
            }
            251 => {
                let offset = usize::from(cursor.read_u16()?);
                let len = read_positive_i32(&mut cursor, "GDIFF COPY u16/i32 length")?;
                copy_slice(base, &mut output, offset, len)?;
            }
            252 => {
                let offset = read_non_negative_i32(&mut cursor, "GDIFF COPY i32/u8 offset")?;
                let len = usize::from(cursor.read_u8()?);
                copy_slice(base, &mut output, offset, len)?;
            }
            253 => {
                let offset = read_non_negative_i32(&mut cursor, "GDIFF COPY i32/u16 offset")?;
                let len = usize::from(cursor.read_u16()?);
                copy_slice(base, &mut output, offset, len)?;
            }
            254 => {
                let offset = read_non_negative_i32(&mut cursor, "GDIFF COPY i32/i32 offset")?;
                let len = read_positive_i32(&mut cursor, "GDIFF COPY i32/i32 length")?;
                copy_slice(base, &mut output, offset, len)?;
            }
            255 => {
                let offset = read_non_negative_i64(&mut cursor, "GDIFF COPY i64/i32 offset")?;
                let len = read_positive_i32(&mut cursor, "GDIFF COPY i64/i32 length")?;
                copy_slice(base, &mut output, offset, len)?;
            }
        }
    }
    Ok(output)
}

fn copy_slice(base: &[u8], output: &mut Vec<u8>, offset: usize, len: usize) -> Result<()> {
    let end = offset
        .checked_add(len)
        .ok_or_else(|| eyre::eyre!("GDIFF COPY range overflow"))?;
    let slice = base.get(offset..end).ok_or_else(|| {
        eyre::eyre!(
            "GDIFF COPY {offset}..{end} out of base bounds {}",
            base.len()
        )
    })?;
    output.extend_from_slice(slice);
    Ok(())
}

fn read_non_negative_i32(cursor: &mut ByteCursor<'_>, label: &str) -> Result<usize> {
    let raw = cursor.read_i32()?;
    usize::try_from(raw).wrap_err_with(|| format!("{label} is negative: {raw}"))
}

fn read_positive_i32(cursor: &mut ByteCursor<'_>, label: &str) -> Result<usize> {
    let raw = cursor.read_i32()?;
    ensure!(raw >= 0, "{label} is negative: {raw}");
    usize::try_from(raw).wrap_err_with(|| format!("{label} overflows usize: {raw}"))
}

fn read_non_negative_i64(cursor: &mut ByteCursor<'_>, label: &str) -> Result<usize> {
    let raw = cursor.read_i64()?;
    usize::try_from(raw).wrap_err_with(|| format!("{label} out of usize range: {raw}"))
}
