#[derive(Clone, Debug, Default)]
pub(super) struct JunitTestInfo {
    pub(super) unique_id: String,
    pub(super) display_name: String,
    pub(super) legacy_name: String,
    pub(super) source_path: String,
}

impl JunitTestInfo {
    pub(in crate::jar_build::engine::engine_run) fn label(&self) -> &str {
        if !self.legacy_name.is_empty() {
            &self.legacy_name
        } else if !self.display_name.is_empty() {
            &self.display_name
        } else {
            "unknown-test"
        }
    }

    pub(in crate::jar_build::engine::engine_run) fn key(&self) -> String {
        if self.unique_id.is_empty() {
            self.label().to_string()
        } else {
            self.unique_id.clone()
        }
    }

    pub(in crate::jar_build::engine::engine_run) fn uri(&self) -> String {
        vscode_file_uri_for_path(&self.source_path)
    }
}

fn vscode_file_uri_for_path(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let path = percent_encode_uri_path_for_junit(&path.replace('\\', "/"));
    format!("vscode://file/{path}:1:1")
}

fn percent_encode_uri_path_for_junit(path: &str) -> String {
    let mut output = String::with_capacity(path.len());
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b':' | b'-' | b'_' | b'.' | b'~' => {
                output.push(char::from(byte));
            }
            byte => {
                const HEX: &[u8; 16] = b"0123456789ABCDEF";
                output.push('%');
                output.push(char::from(HEX[usize::from(byte >> 4)]));
                output.push(char::from(HEX[usize::from(byte & 0x0F)]));
            }
        }
    }
    output
}
