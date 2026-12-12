use crate::AttributeInfo;
use crate::ByteCursor;
use crate::ByteWriter;
use eyre::Result;

/// One method declaration in a JVM classfile (JVMS §4.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MethodInfo {
    pub access_flags: u16,
    pub name_index: u16,
    pub descriptor_index: u16,
    pub attributes: Vec<AttributeInfo>,
}

impl MethodInfo {
    /// Parses a `u16`-prefixed method table.
    ///
    /// # Errors
    /// Returns an error if the buffer is truncated.
    pub fn parse_list(cursor: &mut ByteCursor<'_>) -> Result<Vec<Self>> {
        let count = usize::from(cursor.read_u16()?);
        let mut methods = Vec::with_capacity(count);
        for _ in 0..count {
            let access_flags = cursor.read_u16()?;
            let name_index = cursor.read_u16()?;
            let descriptor_index = cursor.read_u16()?;
            let attributes = AttributeInfo::parse_list(cursor)?;
            methods.push(Self {
                access_flags,
                name_index,
                descriptor_index,
                attributes,
            });
        }
        Ok(methods)
    }

    /// Serializes a `u16`-prefixed method table.
    ///
    /// # Errors
    /// Returns an error if counts or attribute lengths overflow JVM bounds.
    pub fn write_list(methods: &[Self], writer: &mut ByteWriter) -> Result<()> {
        writer.write_u16_len(methods.len(), "methods")?;
        for method in methods {
            writer.write_u16(method.access_flags);
            writer.write_u16(method.name_index);
            writer.write_u16(method.descriptor_index);
            AttributeInfo::write_list(&method.attributes, writer)?;
        }
        Ok(())
    }
}
