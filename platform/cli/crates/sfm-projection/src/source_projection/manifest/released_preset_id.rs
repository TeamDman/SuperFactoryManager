use super::validate_manifest_values::validate_id;
use eyre::Result;
use eyre::ensure;

/// Return the only valid preset ID for a caller-supplied release version.
/// The same syntax applies to committed presets and frozen-inventory previews.
///
/// # Errors
///
/// Rejects unsafe/nonportable IDs or a development version suffix.
pub fn released_preset_id(version: &str) -> Result<String> {
    validate_id(version, "release mod version")?;
    ensure!(
        !version.contains("-dev."),
        "release mod version cannot contain a development suffix"
    );
    let preset_id = format!("released-{version}");
    validate_id(&preset_id, "preset")?;
    Ok(preset_id)
}

#[cfg(test)]
mod tests {
    use super::super::released_preset_id;

    #[test]
    fn released_preset_id_uses_the_same_portable_version_syntax_as_the_manifest() {
        assert_eq!(
            released_preset_id("9.99.99-fixture").unwrap(),
            "released-9.99.99-fixture"
        );
        for invalid in ["", "foo/bar", "Foo", "9.99.99-dev.1"] {
            assert!(released_preset_id(invalid).is_err(), "{invalid:?}");
        }
    }
}
