use eyre::Result;
use eyre::ensure;
use std::path::Path;

pub(super) fn validate_relative_path(path: &str) -> Result<()> {
    ensure!(!path.is_empty(), "empty source projection path");
    ensure!(
        !Path::new(path).is_absolute()
            && !path.contains('\\')
            && !path.contains(':')
            && !path.starts_with('/')
            && !path.ends_with('/'),
        "noncanonical source projection path '{path}'"
    );
    for segment in path.split('/') {
        ensure!(
            !segment.is_empty()
                && segment != "."
                && segment != ".."
                && !segment.ends_with(' ')
                && !segment.ends_with('.')
                && !segment
                    .chars()
                    .any(|ch| ch.is_control() || "<>\"|?*".contains(ch)),
            "noncanonical source projection path '{path}'"
        );
        let stem = segment.split('.').next().unwrap_or("").to_ascii_uppercase();
        ensure!(
            !matches!(
                stem.as_str(),
                "CON"
                    | "PRN"
                    | "AUX"
                    | "NUL"
                    | "COM1"
                    | "COM2"
                    | "COM3"
                    | "COM4"
                    | "COM5"
                    | "COM6"
                    | "COM7"
                    | "COM8"
                    | "COM9"
                    | "LPT1"
                    | "LPT2"
                    | "LPT3"
                    | "LPT4"
                    | "LPT5"
                    | "LPT6"
                    | "LPT7"
                    | "LPT8"
                    | "LPT9"
            ),
            "reserved Windows name in source projection path '{path}'"
        );
    }
    Ok(())
}
