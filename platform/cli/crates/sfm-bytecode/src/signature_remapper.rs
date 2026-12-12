use crate::MappingFile;

/// Remaps all internal class names inside a JVMS §4.7.9.1 generic class, method, or field
/// `Signature` attribute (including nested `Lpkg/Outer<T>.Inner<U>;` suffixes).
#[must_use]
pub fn remap_generic_signature(signature: &str, mapping: &MappingFile) -> String {
    let mut parser = SignatureRemapper {
        src: signature,
        bytes: signature.as_bytes(),
        pos: 0,
        mapping,
        out: String::with_capacity(signature.len()),
    };
    parser.remap_all();
    parser.out
}

struct SignatureRemapper<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    mapping: &'a MappingFile,
    out: String,
}

impl SignatureRemapper<'_> {
    fn remap_all(&mut self) {
        if self.peek() == Some(b'<') {
            self.remap_type_parameters();
        }
        if self.peek() == Some(b'(') {
            self.copy_char(); // '('
            while let Some(b) = self.peek() {
                if b == b')' {
                    self.copy_char();
                    break;
                }
                self.remap_type();
            }
            // Return type
            if self.pos < self.bytes.len() {
                self.remap_type();
            }
            // Optional `^ThrowsSignature` list
            while self.peek() == Some(b'^') {
                self.copy_char();
                self.remap_type();
            }
        } else {
            // Class signature (superclass + interfaces) or Field signature (single reference type)
            while self.pos < self.bytes.len() {
                self.remap_type();
            }
        }
    }

    fn remap_type_parameters(&mut self) {
        self.copy_char(); // '<'
        while let Some(b) = self.peek() {
            if b == b'>' {
                self.copy_char();
                break;
            }
            // Identifier up to ':'
            while let Some(ch) = self.peek() {
                self.copy_char();
                if ch == b':' {
                    break;
                }
            }
            // ClassBound (optional if next char is ':' or '>')
            if let Some(next) = self.peek()
                && next != b':'
                && next != b'>'
            {
                self.remap_type();
            }
            // InterfaceBounds (`:RefType`*)
            while self.peek() == Some(b':') {
                self.copy_char();
                self.remap_type();
            }
        }
    }

    fn remap_type(&mut self) {
        let Some(tag) = self.peek() else {
            return;
        };
        match tag {
            b'L' => self.remap_class_type_signature(),
            b'T' => {
                self.copy_char();
                while let Some(b) = self.peek() {
                    self.copy_char();
                    if b == b';' {
                        break;
                    }
                }
            }
            b'[' => {
                while self.peek() == Some(b'[') {
                    self.copy_char();
                }
                self.remap_type();
            }
            _ => {
                self.copy_char();
            }
        }
    }

    fn remap_class_type_signature(&mut self) {
        self.copy_char(); // 'L'
        let name_start = self.pos;
        while let Some(b) = self.peek() {
            if matches!(b, b';' | b'<' | b'.') {
                break;
            }
            self.pos += 1;
        }
        let outer_raw = &self.src[name_start..self.pos];
        let mut current_orig = outer_raw.to_owned();
        let mut current_mapped = self.mapping.remap_class(&current_orig);
        self.out.push_str(&current_mapped);

        if self.peek() == Some(b'<') {
            self.remap_type_arguments();
        }

        while self.peek() == Some(b'.') {
            self.copy_char(); // '.'
            let seg_start = self.pos;
            while let Some(b) = self.peek() {
                if matches!(b, b';' | b'<' | b'.') {
                    break;
                }
                self.pos += 1;
            }
            let inner_raw = &self.src[seg_start..self.pos];
            current_orig.push('$');
            current_orig.push_str(inner_raw);
            let next_mapped = self.mapping.remap_class(&current_orig);
            let inner_mapped = next_mapped
                .strip_prefix(&current_mapped)
                .and_then(|rest| rest.strip_prefix('$'))
                .or_else(|| next_mapped.rsplit_once('$').map(|(_, tail)| tail))
                .unwrap_or(inner_raw);
            self.out.push_str(inner_mapped);
            current_mapped = next_mapped;

            if self.peek() == Some(b'<') {
                self.remap_type_arguments();
            }
        }

        if self.peek() == Some(b';') {
            self.copy_char();
        }
    }

    fn remap_type_arguments(&mut self) {
        self.copy_char(); // '<'
        while let Some(b) = self.peek() {
            match b {
                b'>' => {
                    self.copy_char();
                    break;
                }
                b'*' => {
                    self.copy_char();
                }
                b'+' | b'-' => {
                    self.copy_char();
                    self.remap_type();
                }
                _ => {
                    self.remap_type();
                }
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn copy_char(&mut self) {
        if let Some(ch) = self.src[self.pos..].chars().next() {
            self.out.push(ch);
            self.pos += ch.len_utf8();
        }
    }
}
