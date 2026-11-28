use crate::jar_build::ArtifactLockfile;
use crate::toolchain_lockfile_schema::neoform::NeoformToolchain;
use crate::toolchain_lockfile_schema::preflight_document::PreflightDocument;
use crate::toolchain_lockfile_schema::version::v1::ArtifactLockfileV1;
use crate::toolchain_lockfile_schema::version::v2::ArtifactLockfileV2;
use crate::toolchain_lockfile_schema::version::v2_migration::MigrationDiagnostic;
use crate::toolchain_lockfile_schema::version::v3::ArtifactLockfileV3;
use crate::toolchain_lockfile_schema::version::v3::SCHEMA_VERSION as V3_SCHEMA_VERSION;
use crate::toolchain_lockfile_schema::version::v4::ArtifactLockfileV4;
use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;
use crate::toolchain_lockfile_schema::version::v4::SCHEMA_VERSION as V4_SCHEMA_VERSION;
use eyre::Context;

pub(crate) const ENGINE_SCHEMA_VERSION: u32 = 2;
pub(crate) const LATEST_SCHEMA_VERSION: u32 = V4_SCHEMA_VERSION;

pub(crate) enum ToolchainLockfileDocument {
    V1(ArtifactLockfileV1),
    V2 {
        lockfile: ArtifactLockfileV2,
        migration_diagnostics: Vec<MigrationDiagnostic>,
    },
    V3(ArtifactLockfileV3),
    V4(ArtifactLockfileV4),
}

pub(crate) enum MigrationAnalysis {
    Legacy {
        source_schema_version: u32,
        diagnostics: Vec<MigrationDiagnostic>,
        candidate: Option<ArtifactLockfileV3>,
    },
    LegacyV3 {
        candidate: ArtifactLockfileV4,
    },
    CurrentV4(ArtifactLockfileV4),
}

impl ToolchainLockfileDocument {
    pub(crate) fn neoform(&self) -> Option<&NeoformToolchain> {
        match self {
            Self::V1(_) => None,
            Self::V2 { lockfile, .. } => lockfile.neoform.as_ref(),
            Self::V3(lockfile) => lockfile.neoform.as_ref(),
            Self::V4(lockfile) => lockfile.neoform.as_ref(),
        }
    }
}

pub(crate) fn parse_document(input: &str) -> eyre::Result<ToolchainLockfileDocument> {
    let preflight: PreflightDocument = facet_json::from_str(input)
        .wrap_err("failed to parse toolchain lockfile schema preflight")?;

    let document = match preflight.schema_version {
        1 => {
            if input.contains("\"weak\"") {
                eyre::bail!(
                    "toolchain lockfile declares schema_version 1 but contains v2-only field `weak`; update schema_version to {ENGINE_SCHEMA_VERSION}"
                );
            }
            let lockfile: ArtifactLockfileV1 = facet_json::from_str(input)
                .wrap_err("failed to parse toolchain lockfile schema v1")?;
            ToolchainLockfileDocument::V1(lockfile)
        }
        ENGINE_SCHEMA_VERSION => {
            let lockfile: ArtifactLockfileV2 = facet_json::from_str(input)
                .wrap_err("failed to parse toolchain lockfile schema v2")?;
            let migration_diagnostics = lockfile.migration_diagnostics();
            ToolchainLockfileDocument::V2 {
                lockfile,
                migration_diagnostics,
            }
        }
        V3_SCHEMA_VERSION => {
            let lockfile: ArtifactLockfileV3 = facet_json::from_str(input)
                .wrap_err("failed to parse toolchain lockfile schema v3")?;
            lockfile.validate()?;
            ToolchainLockfileDocument::V3(lockfile)
        }
        V4_SCHEMA_VERSION => {
            let lockfile: ArtifactLockfileV4 = facet_json::from_str(input)
                .wrap_err("failed to parse toolchain lockfile schema v4")?;
            lockfile.validate()?;
            ToolchainLockfileDocument::V4(lockfile)
        }
        version if version > LATEST_SCHEMA_VERSION => eyre::bail!(
            "toolchain lockfile schema_version {version} is newer than supported schema_version {LATEST_SCHEMA_VERSION}"
        ),
        version => eyre::bail!(
            "toolchain lockfile schema_version {version} is older than the first supported schema_version 1"
        ),
    };
    if let Some(toolchain) = document.neoform() {
        toolchain.validate()?;
    }
    Ok(document)
}

pub(crate) fn upgrade_to_latest(input: &str) -> eyre::Result<ArtifactLockfile> {
    match parse_document(input)? {
        ToolchainLockfileDocument::V1(lockfile) => Ok(lockfile.upgrade().into_latest()),
        ToolchainLockfileDocument::V2 {
            lockfile,
            migration_diagnostics,
        } => {
            let _diagnostic_count = migration_diagnostics.len();
            Ok(lockfile.into_latest())
        }
        ToolchainLockfileDocument::V3(lockfile) => eyre::bail!(
            "schema_version {} is valid but cannot be consumed by the legacy schema_version {ENGINE_SCHEMA_VERSION} engine",
            lockfile.schema_version
        ),
        ToolchainLockfileDocument::V4(lockfile) => eyre::bail!(
            "schema_version {} is valid but cannot be consumed by the legacy schema_version {ENGINE_SCHEMA_VERSION} engine",
            lockfile.schema_version
        ),
    }
}

pub(crate) fn analyze_migration(input: &str) -> eyre::Result<MigrationAnalysis> {
    match parse_document(input)? {
        ToolchainLockfileDocument::V1(lockfile) => {
            let normalized = lockfile.upgrade();
            Ok(MigrationAnalysis::Legacy {
                source_schema_version: 1,
                diagnostics: normalized.migration_diagnostics(),
                candidate: None,
            })
        }
        ToolchainLockfileDocument::V2 {
            lockfile,
            migration_diagnostics,
        } => {
            let candidate = if migration_diagnostics.is_empty() {
                let candidate = lockfile.migrate_to_v3()?;
                Some(candidate.refresh_derived_state(&candidate)?)
            } else {
                None
            };
            Ok(MigrationAnalysis::Legacy {
                source_schema_version: ENGINE_SCHEMA_VERSION,
                diagnostics: migration_diagnostics,
                candidate,
            })
        }
        ToolchainLockfileDocument::V3(lockfile) => Ok(MigrationAnalysis::LegacyV3 {
            candidate: ArtifactLockfileV4::from_v3(lockfile),
        }),
        ToolchainLockfileDocument::V4(lockfile) => Ok(MigrationAnalysis::CurrentV4(lockfile)),
    }
}

pub(crate) fn read_current(input: &str) -> eyre::Result<ArtifactLockfileV3> {
    Ok(read_current_with_jdk_pins(input)?.0)
}

pub(crate) fn read_current_with_jdk_pins(
    input: &str,
) -> eyre::Result<(ArtifactLockfileV3, Option<Vec<JdkPinV4>>)> {
    match parse_document(input)? {
        ToolchainLockfileDocument::V3(lockfile) => Ok((lockfile, None)),
        ToolchainLockfileDocument::V4(lockfile) => Ok((
            lockfile.effective_lockfile("rust-toolchain")?,
            lockfile.jdk_pins,
        )),
        ToolchainLockfileDocument::V1(_) | ToolchainLockfileDocument::V2 { .. } => eyre::bail!(
            "dependency commands require schema version 3 or 4; run dependency migrate --branch <branch> first"
        ),
    }
}

/// Read exact JDK pins without projecting them through a dependency profile.
/// Validated schemas 1 through 3 and v4 documents without a pin catalog preserve
/// legacy JDK discovery; reading never migrates the dependency lockfile.
pub(crate) fn read_jdk_pins(input: &str) -> eyre::Result<Option<Vec<JdkPinV4>>> {
    match parse_document(input)? {
        ToolchainLockfileDocument::V4(lockfile) => Ok(lockfile.jdk_pins),
        ToolchainLockfileDocument::V1(_)
        | ToolchainLockfileDocument::V2 { .. }
        | ToolchainLockfileDocument::V3(_) => Ok(None),
    }
}

pub(crate) fn read_profile_source_excludes(
    input: &str,
    profile_id: &str,
) -> eyre::Result<Vec<(String, String)>> {
    match parse_document(input)? {
        ToolchainLockfileDocument::V4(lockfile) => Ok(lockfile
            .effective_source_excludes(profile_id)?
            .into_iter()
            .map(|exclude| (exclude.source_set, exclude.path))
            .collect()),
        ToolchainLockfileDocument::V3(_) => Ok(Vec::new()),
        ToolchainLockfileDocument::V1(_) | ToolchainLockfileDocument::V2 { .. } => eyre::bail!(
            "source feature projection requires schema version 3 or 4; run dependency migrate --branch <branch> first"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL_V1: &str = r#"{
        "schema_version": 1,
        "minecraft_version": "1.19.2",
        "maven_cache_dir": "$sfm-cache/maven",
        "allow_local_artifact_cache": false,
        "repositories": [],
        "dependencies": [],
        "artifacts": []
    }"#;

    #[test]
    fn minimal_v1_normalizes_and_requests_v2_migration_hints() {
        let MigrationAnalysis::Legacy {
            source_schema_version,
            diagnostics,
            candidate,
        } = analyze_migration(MINIMAL_V1).expect("v1 analysis should succeed")
        else {
            panic!("expected legacy migration analysis");
        };

        assert_eq!(source_schema_version, 1);
        assert!(candidate.is_none());
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].path, "migration_hints");
        assert!(diagnostics[0].remediation.contains("migrate --check"));
    }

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
    fn jdk_reader_accepts_legacy_release_locks_without_migration() {
        for version in [1, 2] {
            let input = MINIMAL_V1.replace(
                "\"schema_version\": 1",
                &format!("\"schema_version\": {version}"),
            );
            assert!(read_jdk_pins(&input).unwrap().is_none());
            for required_major in [17, 21, 25] {
                assert!(matches!(
                    crate::jdk::select_jdk_source(None, None, required_major, "unsupported-host")
                        .unwrap(),
                    crate::jdk::JdkSource::LegacyDiscovery
                ));
            }
        }
    }

    #[test]
    fn jdk_reader_accepts_a_validated_v3_dependency_view_without_pins() {
        let current = read_current(include_str!(
            "../../../../minecraft/sfm-toolchain.lock.json"
        ))
        .unwrap();
        let input = facet_json::to_string(&current).unwrap();
        assert!(matches!(
            parse_document(&input).unwrap(),
            ToolchainLockfileDocument::V3(_)
        ));
        assert!(read_jdk_pins(&input).unwrap().is_none());
    }

    #[test]
    fn jdk_reader_preserves_v4_pins_and_allows_an_absent_catalog() {
        let input = include_str!("../../../../minecraft/sfm-toolchain.lock.json");
        let ToolchainLockfileDocument::V4(mut lockfile) = parse_document(input).unwrap() else {
            panic!("checked-in SDK fixture requires schema 4");
        };
        assert_eq!(read_jdk_pins(input).unwrap(), lockfile.jdk_pins);
        lockfile.jdk_pins = None;
        let unpinned = facet_json::to_string(&lockfile).unwrap();
        assert!(read_jdk_pins(&unpinned).unwrap().is_none());
    }

    #[test]
    fn jdk_reader_rejects_invalid_v4_pin_checksums_without_legacy_fallback() {
        let input = include_str!("../../../../minecraft/sfm-toolchain.lock.json");
        let ToolchainLockfileDocument::V4(mut lockfile) = parse_document(input).unwrap() else {
            panic!("checked-in SDK fixture requires schema 4");
        };
        lockfile.jdk_pins.as_mut().unwrap()[0].artifacts[0].sha512 = "invalid".to_owned();
        let invalid = facet_json::to_string(&lockfile).unwrap();
        assert!(read_jdk_pins(&invalid).is_err());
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
        let malformed_v2 = MINIMAL_V1
            .replace("\"schema_version\": 1", "\"schema_version\": 2")
            .replace("\"artifacts\": []", "\"artifacts\": 12");
        assert!(read_jdk_pins(&malformed_v2).is_err());
    }

    #[test]
    fn checked_in_v4_defaults_rust_commands_to_the_full_profile() {
        let input = include_str!("../../../../minecraft/sfm-toolchain.lock.json");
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
