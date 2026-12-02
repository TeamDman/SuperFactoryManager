use eyre::Result;
use eyre::bail;
use std::collections::BTreeSet;

pub(super) fn validate_lower_hex(
    value: &str,
    expected_len: usize,
    description: &str,
) -> Result<()> {
    if value.len() != expected_len
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
    {
        bail!("{description} must be {expected_len} lowercase hexadecimal characters");
    }
    Ok(())
}

pub(super) fn unique_known_ids(
    ids: &[String],
    known: &BTreeSet<&str>,
    description: &str,
) -> Result<()> {
    let mut seen = BTreeSet::new();
    for id in ids {
        if !known.contains(id.as_str()) {
            bail!("{description} refers to unknown ID `{id}`");
        }
        if !seen.insert(id.as_str()) {
            bail!("{description} repeats ID `{id}`");
        }
    }
    Ok(())
}

pub(super) fn validate_id(id: &str, description: &str) -> Result<()> {
    if id.is_empty()
        || !id.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"._-".contains(&byte)
        })
        || !id.as_bytes()[0].is_ascii_alphanumeric()
    {
        bail!(
            "{description} ID `{id}` must use lowercase ASCII letters, digits, dot, underscore or hyphen and start with a letter or digit"
        );
    }
    Ok(())
}

pub(super) fn validate_template_key(key: &str, description: &str) -> Result<()> {
    if key.is_empty()
        || !key.as_bytes()[0].is_ascii_lowercase()
        || !key
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    {
        bail!(
            "{description} `{key}` must use lowercase snake_case and start with a letter so it can be used in an SFM template directive"
        );
    }
    Ok(())
}
