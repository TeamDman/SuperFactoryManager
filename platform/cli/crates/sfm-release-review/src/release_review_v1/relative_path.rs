use super::validate_contract_values::require_text;
use eyre::Result;
use eyre::eyre;

pub(super) fn optional_path(value: Option<&str>, label: &str) -> Result<()> {
    if let Some(value) = value {
        require_relative_path(value, label)?;
    }
    Ok(())
}

pub(super) fn normalize_relative_path(value: &str) -> String {
    value.replace('\\', "/")
}

pub(super) fn require_relative_path(value: &str, label: &str) -> Result<()> {
    require_text(value, label)?;
    if value.starts_with('/')
        || (value.len() >= 3
            && value.as_bytes()[0].is_ascii_alphabetic()
            && value.as_bytes()[1] == b':'
            && value.as_bytes()[2] == b'/')
        || value.contains("../")
        || value == ".."
    {
        return Err(eyre!("{label} must be a repository-relative path"));
    }
    Ok(())
}
