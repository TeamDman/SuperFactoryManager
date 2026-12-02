use std::str::from_utf8;

pub(super) fn decode_method_descriptor(descriptor: &str) -> Option<(Vec<String>, Option<String>)> {
    let bytes = descriptor.as_bytes();
    if bytes.first() != Some(&b'(') {
        return None;
    }
    let mut cursor = 1;
    let mut parameters = Vec::new();
    while bytes.get(cursor) != Some(&b')') {
        parameters.push(decode_descriptor_type(bytes, &mut cursor, false)?);
    }
    cursor += 1;
    let return_type = decode_descriptor_type(bytes, &mut cursor, true)?;
    (cursor == bytes.len()).then_some((parameters, (return_type != "void").then_some(return_type)))
}

fn decode_descriptor_type(bytes: &[u8], cursor: &mut usize, allow_void: bool) -> Option<String> {
    let kind = *bytes.get(*cursor)?;
    *cursor += 1;
    let primitive = match kind {
        b'B' => Some("byte"),
        b'C' => Some("char"),
        b'D' => Some("double"),
        b'F' => Some("float"),
        b'I' => Some("int"),
        b'J' => Some("long"),
        b'S' => Some("short"),
        b'Z' => Some("boolean"),
        b'V' if allow_void => Some("void"),
        _ => None,
    };
    if let Some(primitive) = primitive {
        return Some(primitive.to_owned());
    }
    match kind {
        b'L' => {
            let relative_end = bytes
                .get(*cursor..)?
                .iter()
                .position(|byte| *byte == b';')?;
            let end = *cursor + relative_end;
            let name = from_utf8(bytes.get(*cursor..end)?).ok()?;
            *cursor = end + 1;
            Some(name.replace('/', "."))
        }
        b'[' => decode_descriptor_type(bytes, cursor, false).map(|inner| format!("{inner}[]")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::decode_method_descriptor;

    #[test]
    fn cached_method_descriptors_restore_parameter_and_return_types() {
        assert_eq!(
            decode_method_descriptor("(ILjava/lang/String;[I)Ljava/lang/Object;"),
            Some((
                vec![
                    "int".to_owned(),
                    "java.lang.String".to_owned(),
                    "int[]".to_owned(),
                ],
                Some("java.lang.Object".to_owned()),
            ))
        );
        assert_eq!(decode_method_descriptor("()V"), Some((Vec::new(), None)));
    }
}
