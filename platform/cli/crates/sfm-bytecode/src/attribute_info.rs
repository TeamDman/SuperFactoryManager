use crate::ByteCursor;
use crate::ByteWriter;
use eyre::Context as _;
use eyre::Result;

/// Raw JVM attribute (`attribute_name_index` + length-prefixed payload).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributeInfo {
    pub name_index: u16,
    pub info: Vec<u8>,
}

impl AttributeInfo {
    /// Parses a single `attribute_info` entry.
    ///
    /// # Errors
    /// Returns an error if the buffer is truncated.
    pub fn parse(cursor: &mut ByteCursor<'_>) -> Result<Self> {
        let name_index = cursor.read_u16()?;
        let length =
            usize::try_from(cursor.read_u32()?).wrap_err("Attribute length exceeds usize")?;
        let info = cursor.read_bytes(length)?.to_vec();
        Ok(Self { name_index, info })
    }

    /// Parses a `u16`-prefixed sequence of `attribute_info` entries.
    ///
    /// # Errors
    /// Returns an error if the buffer is truncated.
    pub fn parse_list(cursor: &mut ByteCursor<'_>) -> Result<Vec<Self>> {
        let count = usize::from(cursor.read_u16()?);
        let mut attributes = Vec::with_capacity(count);
        for _ in 0..count {
            attributes.push(Self::parse(cursor)?);
        }
        Ok(attributes)
    }

    /// Writes this attribute to a `ByteWriter`.
    ///
    /// # Errors
    /// Returns an error if `info.len()` exceeds `u32::MAX`.
    pub fn write(&self, writer: &mut ByteWriter) -> Result<()> {
        writer.write_u16(self.name_index);
        writer.write_u32_len(self.info.len(), "attribute")?;
        writer.write_bytes(&self.info);
        Ok(())
    }

    /// Writes a `u16`-prefixed sequence of attributes.
    ///
    /// # Errors
    /// Returns an error if counts or lengths overflow JVM bounds.
    pub fn write_list(attributes: &[Self], writer: &mut ByteWriter) -> Result<()> {
        writer.write_u16_len(attributes.len(), "attributes")?;
        for attribute in attributes {
            attribute.write(writer)?;
        }
        Ok(())
    }
}
