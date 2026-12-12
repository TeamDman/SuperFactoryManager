use crate::AttributeInfo;
use crate::ByteCursor;
use crate::ByteWriter;
use eyre::Result;

/// One field declaration in a JVM classfile (JVMS §4.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldInfo {
    pub access_flags: u16,
    pub name_index: u16,
    pub descriptor_index: u16,
    pub attributes: Vec<AttributeInfo>,
}

impl FieldInfo {
    /// Parses a `u16`-prefixed field table.
    ///
    /// # Errors
    /// Returns an error if the buffer is truncated.
    pub fn parse_list(cursor: &mut ByteCursor<'_>) -> Result<Vec<Self>> {
        let count = usize::from(cursor.read_u16()?);
        let mut fields = Vec::with_capacity(count);
        for _ in 0..count {
            let access_flags = cursor.read_u16()?;
            let name_index = cursor.read_u16()?;
            let descriptor_index = cursor.read_u16()?;
            let attributes = AttributeInfo::parse_list(cursor)?;
            fields.push(Self {
                access_flags,
                name_index,
                descriptor_index,
                attributes,
            });
        }
        Ok(fields)
    }

    /// Serializes a `u16`-prefixed field table.
    ///
    /// # Errors
    /// Returns an error if counts or attribute lengths overflow JVM bounds.
    pub fn write_list(fields: &[Self], writer: &mut ByteWriter) -> Result<()> {
        writer.write_u16_len(fields.len(), "fields")?;
        for field in fields {
            writer.write_u16(field.access_flags);
            writer.write_u16(field.name_index);
            writer.write_u16(field.descriptor_index);
            AttributeInfo::write_list(&field.attributes, writer)?;
        }
        Ok(())
    }
}
