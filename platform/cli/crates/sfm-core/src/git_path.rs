use std::fmt::Display;
use std::fmt::Formatter;
use std::fmt::{self};
use std::str::from_utf8;

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct GitPath {
    bytes: Vec<u8>,
}

impl GitPath {
    #[must_use]
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self { bytes }
    }

    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    #[must_use]
    pub fn as_utf8(&self) -> Option<&str> {
        from_utf8(&self.bytes).ok()
    }

    #[must_use]
    pub fn display_lossy(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }
}

impl Display for GitPath {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.display_lossy())
    }
}
