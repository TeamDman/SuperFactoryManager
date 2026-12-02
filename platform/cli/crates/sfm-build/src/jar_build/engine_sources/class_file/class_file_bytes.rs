use eyre::Result;

pub(in crate::jar_build::engine) fn read_u16(bytes: &[u8], offset: usize) -> Result<u16> {
    let value = bytes
        .get(offset..offset + 2)
        .ok_or_else(|| eyre::eyre!("Class file ended before u16 at offset {offset}"))?;
    Ok(u16::from_be_bytes([value[0], value[1]]))
}

pub(super) fn write_u16(bytes: &mut [u8], offset: usize, value: u16) -> Result<()> {
    let destination = bytes
        .get_mut(offset..offset + 2)
        .ok_or_else(|| eyre::eyre!("Class file ended before u16 at offset {offset}"))?;
    destination.copy_from_slice(&value.to_be_bytes());
    Ok(())
}

pub(in crate::jar_build::engine) fn read_u32(bytes: &[u8], offset: usize) -> Result<u32> {
    let value = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| eyre::eyre!("Class file ended before u32 at offset {offset}"))?;
    Ok(u32::from_be_bytes([value[0], value[1], value[2], value[3]]))
}
