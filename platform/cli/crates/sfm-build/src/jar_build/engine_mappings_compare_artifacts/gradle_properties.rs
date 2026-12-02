use crate::jar_build::engine::native_packaging_properties;
use eyre::Context as _;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub(in crate::jar_build::engine) fn read_properties(
    path: &Path,
) -> eyre::Result<BTreeMap<String, String>> {
    let content = fs::read_to_string(path)
        .wrap_err_with(|| format!("Failed to read properties file: {}", path.display()))?;
    native_packaging_properties(content.as_bytes())
}

pub(in crate::jar_build::engine) fn required_property<'a>(
    properties: &'a BTreeMap<String, String>,
    key: &str,
) -> eyre::Result<&'a str> {
    properties
        .get(key)
        .map(String::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| eyre::eyre!("Missing required gradle.properties key: {key}"))
}
