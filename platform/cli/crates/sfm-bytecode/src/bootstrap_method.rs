use crate::ByteCursor;
use crate::ByteWriter;
use eyre::Result;

/// One entry in the `BootstrapMethods` attribute (JVMS §4.7.23).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootstrapMethod {
    pub bootstrap_method_ref: u16,
    pub bootstrap_arguments: Vec<u16>,
}

impl BootstrapMethod {
    /// Parses all entries from a `BootstrapMethods` attribute payload.
    ///
    /// # Errors
    /// Returns an error when the payload is truncated.
    pub fn parse_attribute(info: &[u8]) -> Result<Vec<Self>> {
        let mut cursor = ByteCursor::new(info);
        let count = usize::from(cursor.read_u16()?);
        let mut methods = Vec::with_capacity(count);
        for _ in 0..count {
            let bootstrap_method_ref = cursor.read_u16()?;
            let arg_count = usize::from(cursor.read_u16()?);
            let mut bootstrap_arguments = Vec::with_capacity(arg_count);
            for _ in 0..arg_count {
                bootstrap_arguments.push(cursor.read_u16()?);
            }
            methods.push(Self {
                bootstrap_method_ref,
                bootstrap_arguments,
            });
        }
        Ok(methods)
    }

    /// Serializes entries back into a `BootstrapMethods` attribute payload.
    ///
    /// # Errors
    /// Returns an error if counts exceed `u16::MAX`.
    pub fn write_attribute(methods: &[Self]) -> Result<Vec<u8>> {
        let mut writer = ByteWriter::with_capacity(2 + methods.len() * 8);
        writer.write_u16_len(methods.len(), "BootstrapMethods")?;
        for method in methods {
            writer.write_u16(method.bootstrap_method_ref);
            writer.write_u16_len(method.bootstrap_arguments.len(), "bootstrap_arguments")?;
            for &argument in &method.bootstrap_arguments {
                writer.write_u16(argument);
            }
        }
        Ok(writer.into_bytes())
    }
}
