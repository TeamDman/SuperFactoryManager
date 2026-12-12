use crate::AttributeInfo;
use crate::ByteCursor;
use crate::ByteWriter;
use eyre::Result;

/// One component entry in a Java `Record` attribute (JVMS §4.7.30).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordComponentInfo {
    pub name_index: u16,
    pub descriptor_index: u16,
    pub attributes: Vec<AttributeInfo>,
}

impl RecordComponentInfo {
    /// Parses all components from a `Record` attribute payload.
    ///
    /// # Errors
    /// Returns an error when the payload is truncated.
    pub fn parse_attribute(info: &[u8]) -> Result<Vec<Self>> {
        let mut cursor = ByteCursor::new(info);
        let count = usize::from(cursor.read_u16()?);
        let mut components = Vec::with_capacity(count);
        for _ in 0..count {
            let name_index = cursor.read_u16()?;
            let descriptor_index = cursor.read_u16()?;
            let attributes = AttributeInfo::parse_list(&mut cursor)?;
            components.push(Self {
                name_index,
                descriptor_index,
                attributes,
            });
        }
        Ok(components)
    }

    /// Serializes components back into a `Record` attribute payload.
    ///
    /// # Errors
    /// Returns an error if counts or attribute lengths overflow JVM bounds.
    pub fn write_attribute(components: &[Self]) -> Result<Vec<u8>> {
        let mut writer = ByteWriter::with_capacity(2 + components.len() * 16);
        writer.write_u16_len(components.len(), "Record")?;
        for component in components {
            writer.write_u16(component.name_index);
            writer.write_u16(component.descriptor_index);
            AttributeInfo::write_list(&component.attributes, &mut writer)?;
        }
        Ok(writer.into_bytes())
    }
}
