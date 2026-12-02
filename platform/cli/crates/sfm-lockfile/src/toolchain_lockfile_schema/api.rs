use crate::toolchain_lockfile_schema::neoform::NeoformToolchain;
use crate::toolchain_lockfile_schema::preflight_document::PreflightDocument;
use crate::toolchain_lockfile_schema::version::v3::ArtifactLockfileV3;
use crate::toolchain_lockfile_schema::version::v4::ArtifactLockfileV4;
use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;
use crate::toolchain_lockfile_schema::version::v4::SCHEMA_VERSION as V4_SCHEMA_VERSION;
use eyre::Context;

pub const ENGINE_SCHEMA_VERSION: u32 = V4_SCHEMA_VERSION;
pub const LATEST_SCHEMA_VERSION: u32 = V4_SCHEMA_VERSION;

pub enum ToolchainLockfileDocument {
    V4(ArtifactLockfileV4),
}

impl ToolchainLockfileDocument {
    pub fn neoform(&self) -> Option<&NeoformToolchain> {
        match self {
            Self::V4(lockfile) => lockfile.neoform.as_ref(),
        }
    }

    pub fn into_v4(self) -> ArtifactLockfileV4 {
        match self {
            Self::V4(lockfile) => lockfile,
        }
    }
}

///
/// # Errors
/// Returns an error if the document has invalid JSON, an unsupported version, or invalid schema fields.
pub fn parse_document(input: &str) -> eyre::Result<ToolchainLockfileDocument> {
    let preflight: PreflightDocument = facet_json::from_str(input)
        .wrap_err("failed to parse toolchain lockfile schema preflight")?;

    let document = match preflight.schema_version {
        V4_SCHEMA_VERSION => {
            let lockfile: ArtifactLockfileV4 = facet_json::from_str(input)
                .wrap_err("failed to parse toolchain lockfile schema v4")?;
            lockfile.validate()?;
            ToolchainLockfileDocument::V4(lockfile)
        }
        version if version > LATEST_SCHEMA_VERSION => {
            eyre::bail!(
                "toolchain lockfile schema_version {version} is newer than supported schema_version {LATEST_SCHEMA_VERSION}"
            );
        }
        version => {
            eyre::bail!(
                "toolchain lockfile schema_version {version} is unsupported; schema_version {V4_SCHEMA_VERSION} is required"
            );
        }
    };
    if let Some(toolchain) = document.neoform() {
        toolchain.validate()?;
    }
    Ok(document)
}

///
/// # Errors
/// Returns an error if the lockfile or its Rust toolchain profile is invalid.
pub fn read_current(input: &str) -> eyre::Result<ArtifactLockfileV3> {
    Ok(read_current_with_jdk_pins(input)?.0)
}

///
/// # Errors
/// Returns an error if the lockfile or its Rust toolchain profile is invalid.
pub fn read_current_with_jdk_pins(
    input: &str,
) -> eyre::Result<(ArtifactLockfileV3, Option<Vec<JdkPinV4>>)> {
    let lockfile = parse_document(input)?.into_v4();
    Ok((
        lockfile.effective_lockfile("rust-toolchain")?,
        lockfile.jdk_pins,
    ))
}

/// Read exact JDK pins without projecting them through a dependency profile.
///
/// # Errors
/// Returns an error if the lockfile or its JDK pins are invalid.
pub fn read_jdk_pins(input: &str) -> eyre::Result<Option<Vec<JdkPinV4>>> {
    Ok(parse_document(input)?.into_v4().jdk_pins)
}

///
/// # Errors
/// Returns an error if the lockfile or the requested profile is invalid.
pub fn read_profile_source_excludes(
    input: &str,
    profile_id: &str,
) -> eyre::Result<Vec<(String, String)>> {
    let lockfile = parse_document(input)?.into_v4();
    Ok(lockfile
        .effective_source_excludes(profile_id)?
        .into_iter()
        .map(|exclude| (exclude.source_set, exclude.path))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn future_schema_version_is_rejected_before_version_parse() {
        let Err(error) = parse_document(r#"{"schema_version": 5}"#) else {
            panic!("future schema should fail");
        };

        assert!(
            error
                .to_string()
                .contains("newer than supported schema_version 4")
        );
    }

    #[test]
    fn legacy_schema_versions_are_rejected() {
        for version in [0, 1, 2, 3] {
            let input = format!(r#"{{"schema_version": {version}}}"#);
            assert!(
                parse_document(&input).is_err(),
                "schema_version {version} should be rejected"
            );
        }
    }

    #[test]
    fn jdk_reader_preserves_v4_pins_and_allows_an_absent_catalog() {
        let input = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/sample-v4-sfm-toolchain.lock.json"
        ));
        let mut lockfile = parse_document(input).unwrap().into_v4();
        assert_eq!(read_jdk_pins(input).unwrap(), lockfile.jdk_pins);
        lockfile.jdk_pins = None;
        let unpinned = facet_json::to_string(&lockfile).unwrap();
        assert!(read_jdk_pins(&unpinned).unwrap().is_none());
    }

    #[test]
    fn jdk_reader_rejects_invalid_v4_pin_checksums_without_legacy_fallback() {
        let input = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/sample-v4-sfm-toolchain.lock.json"
        ));
        let mut lockfile = parse_document(input).unwrap().into_v4();
        lockfile.jdk_pins.as_mut().unwrap()[0].artifacts[0].sha512 = "invalid".to_owned();
        let invalid = facet_json::to_string(&lockfile).unwrap();
        drop(read_jdk_pins(&invalid).unwrap_err());
    }

    #[test]
    fn jdk_reader_rejects_malformed_and_unsupported_documents() {
        for invalid in [
            "not json",
            r#"{"schema_version": 0}"#,
            r#"{"schema_version": 5}"#,
            r#"{"schema_version": 1}"#,
            r#"{"schema_version": 2}"#,
            r#"{"schema_version": 3}"#,
            r#"{"schema_version": 4}"#,
            r#"{"schema_version": "2"}"#,
        ] {
            assert!(
                read_jdk_pins(invalid).is_err(),
                "unexpected fallback for {invalid}"
            );
        }
    }

    #[test]
    fn checked_in_v4_defaults_rust_commands_to_the_full_profile() {
        let input = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/sample-v4-sfm-toolchain.lock.json"
        ));
        let lockfile = read_current(input).expect("checked-in v4 lockfile should project");
        let pins = read_jdk_pins(input).unwrap().expect("1.19.2 pins JBRSDK17");
        assert_eq!(pins.len(), 1);
        assert_eq!(pins[0].major, 17);
        assert_eq!(pins[0].artifacts.len(), 1);
        assert_eq!(pins[0].artifacts[0].platform, "windows-x64");
        assert!(lockfile.dependencies.iter().any(|dependency| {
            dependency.id == "vox-java"
                && dependency
                    .components
                    .iter()
                    .any(|component| component.id == "main")
        }));
    }
}
