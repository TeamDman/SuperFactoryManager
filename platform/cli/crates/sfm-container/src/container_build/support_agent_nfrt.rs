use super::artifact::missing;
use super::artifact::put_bytes_with_digest;
use super::context_manifest::ContextManifest;
use crate::cancellation::CancellationToken;
use crate::source_projection::core_catalog::read_bounded_input;
use crate::source_projection::provenance::sha256;
use crate::toolchain_lockfile_schema::neoform::NeoformArtifact;
use std::path::Path;

/// Export the target's selected child tools and source libraries.
pub(super) fn export(
    cache: &Path,
    stage: &Path,
    artifacts: &[NeoformArtifact],
    report: &mut ContextManifest,
    max_bytes: u64,
    cancellation: &CancellationToken,
) -> eyre::Result<()> {
    for artifact in artifacts {
        cancellation.bail_if_cancelled()?;
        export_artifact(cache, stage, report, max_bytes, cancellation, artifact)?;
    }
    Ok(())
}

fn export_artifact(
    cache: &Path,
    stage: &Path,
    report: &mut ContextManifest,
    max_bytes: u64,
    cancellation: &CancellationToken,
    artifact: &NeoformArtifact,
) -> eyre::Result<()> {
    let relative = format!(
        "maven/{}",
        artifact.maven_path()?.to_string_lossy().replace('\\', "/")
    );
    let destination = format!("cache/minecraft-toolchain/{relative}");
    let expected = format!("sha256:{}", artifact.sha256);
    match read_bounded_input(cache, &relative, 64 * 1024 * 1024) {
        Ok(bytes) if bytes.len() == artifact.bytes && sha256(&bytes) == expected => {
            cancellation.bail_if_cancelled()?;
            put_bytes_with_digest(
                stage,
                &destination,
                &bytes,
                expected.clone(),
                &artifact.coordinate,
                report,
                max_bytes,
            )?;
            let row = report.files.get_mut(&destination).ok_or_else(|| {
                eyre::eyre!("Staged NFRT artifact has no manifest entry: {destination}")
            })?;
            row.expected_hash = Some(expected.clone());
            row.authenticated_parents
                .insert(artifact.coordinate.clone(), expected);
        }
        Ok(_) => missing(
            report,
            destination,
            "Reviewed NFRT child hash/size mismatch",
        ),
        Err(error) => missing(
            report,
            destination,
            format!("Reviewed NFRT child absent: {error:#}"),
        ),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn reviewed_sha256_child_is_bound_and_corruption_is_missing() {
        let cache = tempfile::tempdir().unwrap();
        let stage = tempfile::tempdir().unwrap();
        let path = cache.path().join("maven/g/a/1/a-1.jar");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"jar").unwrap();
        let digest = sha256(b"jar");
        let artifact = NeoformArtifact {
            coordinate: "g:a:1".into(),
            url: "https://example.test/g/a/1/a-1.jar".into(),
            bytes: 3,
            sha256: digest.trim_start_matches("sha256:").into(),
        };
        let mut report = super::super::tests::report();
        let token = CancellationToken::new();
        export_artifact(
            cache.path(),
            stage.path(),
            &mut report,
            1024,
            &token,
            &artifact,
        )
        .unwrap();
        let row = &report.files["cache/minecraft-toolchain/maven/g/a/1/a-1.jar"];
        assert_eq!(row.expected_hash.as_deref(), Some(sha256(b"jar").as_str()));
        assert_eq!(row.authenticated_parents["g:a:1"], sha256(b"jar"));
        fs::write(&path, b"bad").unwrap();
        let mut corrupt = super::super::tests::report();
        export_artifact(
            cache.path(),
            stage.path(),
            &mut corrupt,
            1024,
            &token,
            &artifact,
        )
        .unwrap();
        assert!(corrupt.files.is_empty());
        assert_eq!(corrupt.missing.len(), 1);
    }
}
