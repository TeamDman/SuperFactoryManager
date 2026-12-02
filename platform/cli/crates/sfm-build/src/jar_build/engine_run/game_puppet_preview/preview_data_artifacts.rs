use super::game_puppet_preview_data_artifact::GamePuppetPreviewDataArtifact;
use super::game_puppet_preview_data_artifact_metadata::GamePuppetPreviewDataArtifactMetadata;
use super::game_puppet_preview_data_artifact_metadata::parse_game_puppet_data_artifact_metadata;
use super::preview_names::is_safe_preview_name;
use super::preview_names::is_safe_variant_id;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::hash::ContentHash;
use crate::jar_build::hash::ContentHashAlgorithm;
use eyre::Context as _;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::str::from_utf8;

const MAX_GAME_PUPPET_ARTIFACT_BYTES: usize = 1_048_576;

pub(super) fn publish_game_puppet_data_artifacts(
    launch_output: &str,
    working_dir: &Path,
    artifact_root: &Path,
    preview_run_relative_root: &Path,
) -> eyre::Result<Vec<GamePuppetPreviewDataArtifact>> {
    let metadata = parse_game_puppet_data_artifact_metadata(launch_output)?;
    let staging_dir = working_dir.join("puppet-artifacts");
    let mut artifacts = Vec::with_capacity(metadata.len());
    let mut destinations = BTreeSet::new();
    for metadata in metadata {
        let (extension, content_type) = game_puppet_data_artifact_format(&metadata.format)?;
        let expected_file_name = format!(
            "{}__{}__{}.{}",
            metadata.puppet_name,
            metadata.artifact_name,
            metadata.variant.replace('@', "_"),
            extension
        );
        if !is_safe_preview_name(&metadata.puppet_name)
            || !is_safe_preview_name(&metadata.artifact_name)
            || metadata.artifact_name.len() > 64
            || !is_safe_variant_id(&metadata.variant)
            || !is_safe_game_puppet_data_artifact_file_name(&metadata.file_name, &metadata.format)
            || metadata.file_name != expected_file_name
        {
            eyre::bail!(
                "Game puppet artifact marker was not safely namespaced: {}",
                metadata.file_name
            );
        }
        let staging_path = staging_dir.join(&metadata.file_name);
        let bytes = fs::read(&staging_path).wrap_err_with(|| {
            format!(
                "Game puppet artifact marker reported a missing or unreadable file: {}",
                staging_path.display()
            )
        })?;
        validate_game_puppet_data_artifact_payload(&metadata, &bytes)?;
        let hash = ContentHash::from_bytes(&bytes, ContentHashAlgorithm::Blake3);
        let relative_path = preview_run_relative_root
            .join(&metadata.puppet_name)
            .join(metadata.variant.replace('@', "_"))
            .join(format!("artifact_{}.{}", metadata.artifact_name, extension));
        if !destinations.insert(relative_path.clone()) {
            eyre::bail!(
                "Game puppet artifact markers produced duplicate destination {}",
                relative_path.display()
            );
        }
        let destination = artifact_root.join(&relative_path);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)
                .wrap_err_with(|| format!("Failed to create {}", parent.display()))?;
        }
        fs::write(&destination, &bytes).wrap_err_with(|| {
            format!(
                "Failed to publish game puppet artifact {} to {}",
                staging_path.display(),
                destination.display()
            )
        })?;
        tracing::info!(target: ENGINE_TRACE_TARGET,
            preview_data_artifact = %destination.display(),
            format = %metadata.format,
            "Game puppet data artifact"
        );
        artifacts.push(GamePuppetPreviewDataArtifact {
            puppet_name: metadata.puppet_name,
            variant: metadata.variant,
            artifact_name: metadata.artifact_name,
            format: metadata.format,
            content_type: content_type.to_string(),
            relative_path,
            bytes: u64::try_from(bytes.len()).wrap_err("Game puppet artifact exceeded u64")?,
            hash,
        });
    }
    artifacts.sort_by(|left, right| {
        (
            &left.puppet_name,
            &left.variant,
            &left.artifact_name,
            &left.format,
        )
            .cmp(&(
                &right.puppet_name,
                &right.variant,
                &right.artifact_name,
                &right.format,
            ))
    });
    Ok(artifacts)
}

fn validate_game_puppet_data_artifact_payload(
    metadata: &GamePuppetPreviewDataArtifactMetadata,
    bytes: &[u8],
) -> eyre::Result<()> {
    if bytes.len() > MAX_GAME_PUPPET_ARTIFACT_BYTES {
        eyre::bail!(
            "Game puppet artifact {} exceeds the {} byte limit: {}",
            metadata.file_name,
            MAX_GAME_PUPPET_ARTIFACT_BYTES,
            bytes.len()
        );
    }
    let actual_bytes = u64::try_from(bytes.len()).wrap_err("Game puppet artifact exceeded u64")?;
    if metadata.reported_bytes != actual_bytes {
        eyre::bail!(
            "Game puppet artifact {} byte count disagrees with its marker: file has {}, marker reports {}",
            metadata.file_name,
            actual_bytes,
            metadata.reported_bytes
        );
    }
    let text = from_utf8(bytes).wrap_err_with(|| {
        format!(
            "Game puppet artifact was not valid UTF-8: {}",
            metadata.file_name
        )
    })?;
    if metadata.format == "json" {
        let _: facet_json::RawJson<'_> =
            facet_json::from_str_borrowed(text).wrap_err_with(|| {
                format!(
                    "Game puppet JSON artifact was not valid JSON: {}",
                    metadata.file_name
                )
            })?;
    }
    Ok(())
}

fn game_puppet_data_artifact_format(format: &str) -> eyre::Result<(&'static str, &'static str)> {
    match format {
        "utf8" => Ok(("txt", "text/plain; charset=utf-8")),
        "json" => Ok(("json", "application/json")),
        _ => {
            eyre::bail!("Unsupported game puppet artifact format {format}");
        }
    }
}

fn is_safe_game_puppet_data_artifact_file_name(value: &str, format: &str) -> bool {
    let Ok((extension, _)) = game_puppet_data_artifact_format(format) else {
        return false;
    };
    Path::new(value).file_name().and_then(|name| name.to_str()) == Some(value)
        && Path::new(value)
            .extension()
            .is_some_and(|actual| actual.eq_ignore_ascii_case(extension))
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-' | b'.')
        })
}

#[cfg(test)]
mod tests {
    use super::super::game_puppet_preview_data_artifact_metadata::GamePuppetPreviewDataArtifactMetadata;
    use super::super::game_puppet_preview_data_artifact_metadata::parse_game_puppet_data_artifact_metadata;
    use super::MAX_GAME_PUPPET_ARTIFACT_BYTES;
    use super::publish_game_puppet_data_artifacts;
    use super::validate_game_puppet_data_artifact_payload;
    use crate::jar_build::hash::ContentHash;
    use crate::jar_build::hash::ContentHashAlgorithm;
    use std::fs;
    use std::path::Path;
    use tempfile::tempdir;

    #[test]
    fn generic_artifact_marker_publishes_validated_utf8_and_hash_beside_captures() {
        let temporary = tempdir().expect("temporary preview roots");
        let working_dir = temporary.path().join("working");
        let staging_dir = working_dir.join("puppet-artifacts");
        let artifact_root = temporary.path().join("published");
        fs::create_dir_all(&staging_dir).expect("create staging directory");
        let file_name = "artifact-probe__machine-state__1280x720_auto.json";
        let payload = "{\"schema\":\"sfm.puppet-evidence/1\",\"label\":\"\u{96ea}\"}";
        fs::write(staging_dir.join(file_name), payload.as_bytes()).expect("write staged artifact");
        let marker = format!(
            "SFM_GAME_PUPPET_ARTIFACT_WRITTEN puppet=artifact-probe variant=1280x720@auto artifact=machine-state format=json file={file_name} bytes={}",
            payload.len()
        );

        let published = publish_game_puppet_data_artifacts(
            &marker,
            &working_dir,
            &artifact_root,
            Path::new("runs/probe"),
        )
        .expect("publish data artifact");

        assert_eq!(published.len(), 1);
        assert_eq!(published[0].content_type, "application/json");
        assert_eq!(published[0].bytes, u64::try_from(payload.len()).unwrap());
        let relative =
            Path::new("runs/probe/artifact-probe/1280x720_auto/artifact_machine-state.json");
        assert_eq!(published[0].relative_path, relative);
        assert_eq!(
            fs::read_to_string(artifact_root.join(relative)).expect("read published artifact"),
            payload
        );
        assert_eq!(
            published[0].hash,
            ContentHash::from_bytes(payload.as_bytes(), ContentHashAlgorithm::Blake3)
        );
    }

    #[test]
    fn generic_artifact_validation_rejects_duplicates_size_mismatch_and_invalid_json() {
        let duplicate = "SFM_GAME_PUPPET_ARTIFACT_WRITTEN puppet=p variant=1280x720@auto artifact=a format=utf8 file=p__a__1280x720_auto.txt bytes=1\n\
                         SFM_GAME_PUPPET_ARTIFACT_WRITTEN puppet=p variant=1280x720@auto artifact=b format=utf8 file=p__a__1280x720_auto.txt bytes=1";
        assert!(
            parse_game_puppet_data_artifact_metadata(duplicate)
                .expect_err("duplicate source files must fail")
                .to_string()
                .contains("reported more than once")
        );

        let temporary = tempdir().expect("temporary preview roots");
        let mismatched_marker = "SFM_GAME_PUPPET_ARTIFACT_WRITTEN puppet=p variant=1280x720@auto artifact=a format=utf8 file=p__other__1280x720_auto.txt bytes=1";
        assert!(
            publish_game_puppet_data_artifacts(
                mismatched_marker,
                temporary.path(),
                &temporary.path().join("published"),
                Path::new("runs/probe"),
            )
            .expect_err("marker identity must match the deterministic staging filename")
            .to_string()
            .contains("not safely namespaced")
        );

        let metadata = GamePuppetPreviewDataArtifactMetadata {
            puppet_name: "p".to_string(),
            variant: "1280x720@auto".to_string(),
            artifact_name: "a".to_string(),
            format: "json".to_string(),
            file_name: "p__a__1280x720_auto.json".to_string(),
            reported_bytes: 2,
        };
        assert!(
            validate_game_puppet_data_artifact_payload(&metadata, b"{}\n")
                .expect_err("reported byte mismatch must fail")
                .to_string()
                .contains("byte count disagrees")
        );
        let invalid_json = GamePuppetPreviewDataArtifactMetadata {
            reported_bytes: 1,
            ..metadata.clone()
        };
        assert!(
            validate_game_puppet_data_artifact_payload(&invalid_json, b"{")
                .expect_err("invalid JSON must fail")
                .to_string()
                .contains("not valid JSON")
        );
        let invalid_utf8 = GamePuppetPreviewDataArtifactMetadata {
            format: "utf8".to_string(),
            reported_bytes: 1,
            ..metadata.clone()
        };
        assert!(
            validate_game_puppet_data_artifact_payload(&invalid_utf8, &[0xff])
                .expect_err("invalid UTF-8 must fail")
                .to_string()
                .contains("not valid UTF-8")
        );
        let oversized = GamePuppetPreviewDataArtifactMetadata {
            format: "utf8".to_string(),
            reported_bytes: u64::try_from(MAX_GAME_PUPPET_ARTIFACT_BYTES + 1).unwrap(),
            ..metadata
        };
        assert!(
            validate_game_puppet_data_artifact_payload(
                &oversized,
                &vec![b'x'; MAX_GAME_PUPPET_ARTIFACT_BYTES + 1],
            )
            .expect_err("oversized data must fail")
            .to_string()
            .contains("exceeds")
        );
    }
}
