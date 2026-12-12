use eyre::Context as _;
use eyre::Result;

/// Big-endian writer for JVM classfile binary output.
#[derive(Debug, Default, Clone)]
pub struct ByteWriter {
    buffer: Vec<u8>,
}

impl ByteWriter {
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            buffer: Vec::with_capacity(capacity),
        }
    }

    pub fn write_u8(&mut self, value: u8) {
        self.buffer.push(value);
    }

    pub fn write_u16(&mut self, value: u16) {
        self.buffer.extend_from_slice(&value.to_be_bytes());
    }

    pub fn write_u32(&mut self, value: u32) {
        self.buffer.extend_from_slice(&value.to_be_bytes());
    }

    pub fn write_u64(&mut self, value: u64) {
        self.buffer.extend_from_slice(&value.to_be_bytes());
    }

    pub fn write_bytes(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    /// Writes a `u16` length count from a `usize`.
    ///
    /// # Errors
    /// Returns an error when `len` exceeds `u16::MAX`.
    pub fn write_u16_len(&mut self, len: usize, label: &str) -> Result<()> {
        let count =
            u16::try_from(len).wrap_err_with(|| format!("{label} count {len} exceeds u16::MAX"))?;
        self.write_u16(count);
        Ok(())
    }

    /// Writes a `u32` length count from a `usize`.
    ///
    /// # Errors
    /// Returns an error when `len` exceeds `u32::MAX`.
    pub fn write_u32_len(&mut self, len: usize, label: &str) -> Result<()> {
        let count = u32::try_from(len)
            .wrap_err_with(|| format!("{label} length {len} exceeds u32::MAX"))?;
        self.write_u32(count);
        Ok(())
    }

    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.buffer
    }
}
