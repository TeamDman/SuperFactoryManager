use super::ExplorerParseError;

pub(super) fn encode_component(value: &str) -> String {
    let mut answer = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            answer.push(byte as char);
        } else {
            const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
            answer.push('%');
            answer.push(char::from(DIGITS[usize::from(byte >> 4)]));
            answer.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
        }
    }
    answer
}

pub(super) fn decode_component(
    value: &str,
    source_offset: usize,
) -> Result<String, ExplorerParseError> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let current = bytes[index];
        if current == b'%' {
            if index + 2 >= bytes.len() {
                return Err(ExplorerParseError::new(
                    "text.invalid-percent-escape",
                    "percent escape is incomplete",
                    source_offset + index,
                ));
            }
            let high = hex_value(bytes[index + 1]);
            let low = hex_value(bytes[index + 2]);
            let (Some(high), Some(low)) = (high, low) else {
                return Err(ExplorerParseError::new(
                    "text.invalid-percent-escape",
                    "percent escape is not hexadecimal",
                    source_offset + index,
                ));
            };
            decoded.push(high << 4 | low);
            index += 3;
            continue;
        }
        if !current.is_ascii() || !is_unreserved(current) {
            return Err(ExplorerParseError::new(
                "text.unescaped-character",
                "canonical components must percent-encode reserved and non-ASCII characters",
                source_offset + index,
            ));
        }
        decoded.push(current);
        index += 1;
    }
    let decoded = String::from_utf8(decoded).map_err(|_invalid_utf8| {
        ExplorerParseError::new(
            "text.invalid-utf8",
            "percent escapes do not decode to valid UTF-8",
            source_offset,
        )
    })?;
    if decoded.contains('\0') {
        return Err(ExplorerParseError::new(
            "text.invalid-unicode",
            "text contains NUL",
            source_offset,
        ));
    }
    Ok(decoded)
}

fn is_unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~')
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}
