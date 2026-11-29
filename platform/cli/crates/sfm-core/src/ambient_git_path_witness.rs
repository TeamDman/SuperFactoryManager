use crate::git_path::GitPath;

/// A deterministic path witness emitted by ambient-repository classification.
///
/// Git paths are byte strings.  The hexadecimal form is authoritative even
/// when a path cannot be represented as UTF-8; the display form exists for
/// human diagnostics only.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AmbientGitPathWitness {
    pub utf8: Option<String>,
    pub display: String,
    pub bytes_hex: String,
}

pub fn path_witness(path: &GitPath) -> AmbientGitPathWitness {
    AmbientGitPathWitness {
        utf8: path.as_utf8().map(str::to_owned),
        display: path.display_lossy(),
        bytes_hex: hex_bytes(path.as_bytes()),
    }
}

fn hex_bytes(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}
