use core::fmt;
use facet::Facet;

/// Algorithm used to produce a 160-bit lockfile or artifact digest.
#[derive(Copy, Clone, Debug, Facet, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ContentHashAlgorithm {
    Sha1,
    Blake3,
}
impl fmt::Display for ContentHashAlgorithm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ContentHashAlgorithm::Sha1 => write!(f, "sha1"),
            ContentHashAlgorithm::Blake3 => write!(f, "blake3"),
        }
    }
}
