use super::ContentDigest256Algorithm;
use core::fmt;
use facet::Facet;
use sha2::Digest as _;
use sha2::Sha256;

/// A full 256-bit BLAKE3 or SHA-256 digest.
///
/// The string form carries an algorithm prefix and exactly 64 lowercase hex characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Copy, Facet)]
#[facet(proxy = String)]
pub struct ContentDigest256 {
    pub value: [u8; 32],
    pub algorithm: ContentDigest256Algorithm,
}

impl ContentDigest256 {
    /// Parses a digest with a required `blake3:` or `sha256:` prefix.
    ///
    /// # Errors
    ///
    /// Returns an error when the prefix is missing or unsupported, or the digest is malformed.
    pub fn parse(input: &str) -> Result<Self, String> {
        let (prefix, digest) = input
            .split_once(':')
            .ok_or_else(|| "content hash must include an algorithm prefix".to_owned())?;
        let algorithm = match prefix {
            "blake3" => ContentDigest256Algorithm::Blake3,
            "sha256" => ContentDigest256Algorithm::Sha256,
            _ => return Err(format!("unsupported content-hash algorithm `{prefix}`")),
        };
        Self::parse_hex(digest, algorithm)
    }

    /// Parses a digest body for the supplied algorithm.
    ///
    /// # Errors
    ///
    /// Returns an error when the body is not exactly 64 lowercase hex characters.
    pub fn parse_hex(input: &str, algorithm: ContentDigest256Algorithm) -> Result<Self, String> {
        let invalid_digest = || "content hash digest must be lowercase hexadecimal".to_owned();
        let mut value = [0u8; 32];
        if input.len() != value.len() * 2 {
            return Err(invalid_digest());
        }

        let nibble = |byte| match byte {
            b'0'..=b'9' => Ok(byte - b'0'),
            b'a'..=b'f' => Ok(byte - b'a' + 10),
            _ => Err(invalid_digest()),
        };
        for (byte, &[high, low]) in value.iter_mut().zip(input.as_bytes().as_chunks::<2>().0) {
            *byte = (nibble(high)? << 4) | nibble(low)?;
        }
        Ok(Self { value, algorithm })
    }

    #[must_use]
    pub fn from_bytes(bytes: &[u8], algorithm: ContentDigest256Algorithm) -> Self {
        let value = match algorithm {
            ContentDigest256Algorithm::Blake3 => *blake3::hash(bytes).as_bytes(),
            ContentDigest256Algorithm::Sha256 => Sha256::digest(bytes).into(),
        };
        Self { value, algorithm }
    }

    #[must_use]
    pub fn hex(&self) -> String {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        let mut output = String::with_capacity(self.value.len() * 2);
        for byte in &self.value {
            output.push(char::from(DIGITS[usize::from(byte >> 4)]));
            output.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
        }
        output
    }
}

impl fmt::Display for ContentDigest256 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:", self.algorithm)?;
        for byte in &self.value {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl TryFrom<String> for ContentDigest256 {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl TryFrom<&ContentDigest256> for String {
    type Error = String;

    fn try_from(value: &ContentDigest256) -> Result<Self, Self::Error> {
        Ok(value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::ContentHash;
    use crate::hash::ContentHashAlgorithm;

    #[test]
    fn full_digests_roundtrip_as_strings() {
        for (algorithm, hex) in [
            (
                ContentDigest256Algorithm::Blake3,
                "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262",
            ),
            (
                ContentDigest256Algorithm::Sha256,
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ),
        ] {
            let digest = ContentDigest256::from_bytes(b"", algorithm);
            let text = format!("{algorithm}:{hex}");

            assert_eq!(digest.hex(), hex);
            assert_eq!(digest.to_string(), text);
            assert_eq!(ContentDigest256::parse(&text), Ok(digest));
            assert_eq!(ContentDigest256::parse_hex(hex, algorithm), Ok(digest));
            let json = facet_json::to_string(&digest).unwrap();
            assert_eq!(json, format!(r#""{text}""#));
            assert_eq!(
                facet_json::from_str::<ContentDigest256>(&json).unwrap(),
                digest
            );
        }
    }

    #[test]
    fn full_digests_and_lockfile_hashes_reject_each_others_width() {
        let truncated = ContentHash::from_bytes(b"", ContentHashAlgorithm::Blake3);
        let full = ContentDigest256::from_bytes(b"", ContentDigest256Algorithm::Blake3);

        let malformed_digest = "content hash digest must be lowercase hexadecimal";
        assert_eq!(
            ContentDigest256::parse(&truncated.to_string()),
            Err(malformed_digest.to_owned()),
        );
        assert_eq!(
            ContentHash::parse(&full.to_string()),
            Err("Expected 40 hex characters for blake3 content hash, got 64".to_owned()),
        );
        assert_eq!(
            ContentHash::parse_hex(&full.hex(), ContentHashAlgorithm::Sha1),
            Err("Expected 40 hex characters for sha1 content hash, got 64".to_owned()),
        );
        assert_eq!(
            ContentDigest256::parse_hex(&truncated.hex(), ContentDigest256Algorithm::Sha256),
            Err(malformed_digest.to_owned()),
        );
    }

    #[test]
    fn full_digests_preserve_validation_errors() {
        let hex = "ab".repeat(32);
        for (input, error) in [
            (hex.clone(), "content hash must include an algorithm prefix"),
            (
                format!("sha1:{hex}"),
                "unsupported content-hash algorithm `sha1`",
            ),
            (
                format!("blake3:{}", hex.to_ascii_uppercase()),
                "content hash digest must be lowercase hexadecimal",
            ),
            (
                format!("sha256:+a{}", &hex[2..]),
                "content hash digest must be lowercase hexadecimal",
            ),
        ] {
            assert_eq!(ContentDigest256::parse(&input), Err(error.to_owned()));
        }
    }
}
