use eyre::Result;
use eyre::eyre;
use sfm_lockfile::hash::ContentHash;
use sfm_lockfile::hash::ContentHashAlgorithm;
use std::collections::BTreeSet;

pub(super) fn require_text(value: &str, label: &str) -> Result<()> {
    if value.trim().is_empty() {
        return Err(eyre!("{label} must not be blank"));
    }
    Ok(())
}

pub(super) fn optional_text(value: Option<&str>, label: &str) -> Result<()> {
    if let Some(value) = value {
        require_text(value, label)?;
    }
    Ok(())
}

pub(super) fn require_sha256(value: &str, label: &str) -> Result<()> {
    require_text(value, label)?;
    if value.len() != 64
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(eyre!("{label} must be lowercase SHA-256"));
    }
    Ok(())
}

pub(super) fn require_git_sha1(value: &str, label: &str) -> Result<()> {
    require_text(value, label)?;
    if !ContentHash::parse_hex(value, ContentHashAlgorithm::Sha1)
        .is_ok_and(|hash| hash.hex() == value)
    {
        return Err(eyre!("{label} must be lowercase Git SHA-1"));
    }
    Ok(())
}

pub(super) fn ensure_unique<T: Ord>(
    values: impl IntoIterator<Item = T>,
    label: &str,
) -> Result<()> {
    let mut seen = BTreeSet::new();
    for value in values {
        if !seen.insert(value) {
            return Err(eyre!("duplicate {label}"));
        }
    }
    Ok(())
}
