use crate::ByteCursor;
use crate::ByteWriter;
use eyre::Result;

/// One entry in the `InnerClasses` attribute (JVMS §4.7.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InnerClassEntry {
    pub inner_class_info_index: u16,
    pub outer_class_info_index: u16,
    pub inner_name_index: u16,
    pub inner_class_access_flags: u16,
}

impl InnerClassEntry {
    /// Parses all entries from an `InnerClasses` attribute payload.
    ///
    /// # Errors
    /// Returns an error when the payload is truncated.
    pub fn parse_attribute(info: &[u8]) -> Result<Vec<Self>> {
        let mut cursor = ByteCursor::new(info);
        let count = usize::from(cursor.read_u16()?);
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            entries.push(Self {
                inner_class_info_index: cursor.read_u16()?,
                outer_class_info_index: cursor.read_u16()?,
                inner_name_index: cursor.read_u16()?,
                inner_class_access_flags: cursor.read_u16()?,
            });
        }
        Ok(entries)
    }

    /// Serializes entries back into an `InnerClasses` attribute payload.
    ///
    /// # Errors
    /// Returns an error if the entry count exceeds `u16::MAX`.
    pub fn write_attribute(entries: &[Self]) -> Result<Vec<u8>> {
        let mut writer = ByteWriter::with_capacity(2 + entries.len() * 8);
        writer.write_u16_len(entries.len(), "InnerClasses")?;
        for entry in entries {
            writer.write_u16(entry.inner_class_info_index);
            writer.write_u16(entry.outer_class_info_index);
            writer.write_u16(entry.inner_name_index);
            writer.write_u16(entry.inner_class_access_flags);
        }
        Ok(writer.into_bytes())
    }
}
