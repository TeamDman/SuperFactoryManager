use core::fmt;
use facet::Facet;

/// Algorithm used to produce a full 256-bit content digest.
#[derive(Copy, Clone, Debug, Facet, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ContentDigest256Algorithm {
    Blake3,
    Sha256,
}

impl fmt::Display for ContentDigest256Algorithm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Blake3 => "blake3",
            Self::Sha256 => "sha256",
        })
    }
}
