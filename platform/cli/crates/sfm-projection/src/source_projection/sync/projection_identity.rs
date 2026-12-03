use eyre::Result;
use eyre::ensure;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectionIdentity {
    pub target_id: String,
    pub minecraft_version: String,
    pub preset_id: String,
    pub preset_definition_identity: String,
}

pub(super) fn validate_identity(identity: &ProjectionIdentity) -> Result<()> {
    for (field, value) in [
        ("target_id", identity.target_id.as_str()),
        ("minecraft_version", identity.minecraft_version.as_str()),
        ("preset_id", identity.preset_id.as_str()),
    ] {
        ensure!(
            !value.is_empty()
                && value
                    .chars()
                    .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || "_.-".contains(ch))
                && value != "."
                && value != "..",
            "invalid source projection {field} '{value}'"
        );
    }
    let fingerprint = identity
        .preset_definition_identity
        .strip_prefix("blake3:")
        .unwrap_or("");
    ensure!(
        fingerprint.len() == 64
            && fingerprint
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
        "invalid source projection preset definition identity"
    );
    Ok(())
}

pub(super) fn validate_identity_part(field: &str, value: &str) -> Result<()> {
    ensure!(
        !value.is_empty()
            && value
                .chars()
                .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || "_.-".contains(ch))
            && value != "."
            && value != "..",
        "invalid source projection {field} '{value}'"
    );
    Ok(())
}
