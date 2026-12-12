use super::class_file_bytes::read_u16;
use super::class_file_bytes::read_u32;
use eyre::Result;

pub(in crate::jar_build::engine) fn skip_class_members(
    bytes: &[u8],
    mut cursor: usize,
) -> Result<usize> {
    let member_count = read_u16(bytes, cursor)? as usize;
    cursor += 2;
    for _ in 0..member_count {
        cursor += 6;
        let attributes_count = read_u16(bytes, cursor)? as usize;
        cursor += 2;
        for _ in 0..attributes_count {
            let attribute_length = read_u32(bytes, cursor + 2)? as usize;
            cursor = cursor
                .checked_add(6)
                .and_then(|value| value.checked_add(attribute_length))
                .ok_or_else(|| eyre::eyre!("Member attribute length overflow"))?;
            if cursor > bytes.len() {
                eyre::bail!("Member attribute extends past end of class file");
            }
        }
    }
    Ok(cursor)
}
