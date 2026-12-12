use eyre::Result;
use eyre::bail;

/// Bounds-checked big-endian reader over a JVM bytecode buffer.
#[derive(Debug, Clone, Copy)]
pub struct ByteCursor<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> ByteCursor<'a> {
    #[must_use]
    pub const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    #[must_use]
    pub const fn position(&self) -> usize {
        self.offset
    }

    #[must_use]
    pub const fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.offset)
    }

    /// Reads an exact slice of `len` bytes.
    ///
    /// # Errors
    /// Returns an error when fewer than `len` bytes remain.
    pub fn read_bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self
            .offset
            .checked_add(len)
            .ok_or_else(|| eyre::eyre!("ByteCursor offset overflow reading {len} bytes"))?;
        let Some(slice) = self.bytes.get(self.offset..end) else {
            bail!(
                "Unexpected EOF at offset {} (needed {len} bytes, total {})",
                self.offset,
                self.bytes.len()
            );
        };
        self.offset = end;
        Ok(slice)
    }

    /// Reads a single unsigned byte.
    ///
    /// # Errors
    /// Returns an error on EOF.
    pub fn read_u8(&mut self) -> Result<u8> {
        let slice = self.read_bytes(1)?;
        Ok(slice[0])
    }

    /// Reads a big-endian `u16`.
    ///
    /// # Errors
    /// Returns an error on EOF.
    pub fn read_u16(&mut self) -> Result<u16> {
        let slice = self.read_bytes(2)?;
        Ok(u16::from_be_bytes([slice[0], slice[1]]))
    }

    /// Reads a big-endian `u32`.
    ///
    /// # Errors
    /// Returns an error on EOF.
    pub fn read_u32(&mut self) -> Result<u32> {
        let slice = self.read_bytes(4)?;
        Ok(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
    }

    /// Reads a big-endian signed `i32`.
    ///
    /// # Errors
    /// Returns an error on EOF.
    pub fn read_i32(&mut self) -> Result<i32> {
        let slice = self.read_bytes(4)?;
        Ok(i32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
    }

    /// Reads a big-endian `u64`.
    ///
    /// # Errors
    /// Returns an error on EOF.
    pub fn read_u64(&mut self) -> Result<u64> {
        let slice = self.read_bytes(8)?;
        Ok(u64::from_be_bytes([
            slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
        ]))
    }

    /// Reads a big-endian signed `i64`.
    ///
    /// # Errors
    /// Returns an error on EOF.
    pub fn read_i64(&mut self) -> Result<i64> {
        let slice = self.read_bytes(8)?;
        Ok(i64::from_be_bytes([
            slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
        ]))
    }
}
