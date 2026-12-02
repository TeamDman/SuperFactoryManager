use eyre::Result;
use eyre::bail;
use std::path::Path;

pub(super) fn has_exact_extension(path: &str, expected: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        == Some(expected)
}

pub(super) fn validate_path(path: &str, description: &str) -> Result<()> {
    if path.is_empty()
        || path
            .chars()
            .any(|character| character.is_control() || "\\<>:\"|?*".contains(character))
        || path.split('/').any(|part| {
            part.is_empty()
                || part == "."
                || part == ".."
                || part.ends_with('.')
                || part.ends_with(' ')
                || is_windows_device_name(part)
        })
    {
        bail!("{description} `{path}` must be a portable, exact repository-relative path");
    }
    Ok(())
}

fn is_windows_device_name(segment: &str) -> bool {
    let stem = segment.split('.').next().unwrap_or_default();
    let upper = stem.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && matches!(upper.as_bytes()[3], b'1'..=b'9'))
}
