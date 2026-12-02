//! Digest-bound execution receipts for the formerly weak 26.1.2 Mekanism input.
use super::source_build_generation;
use crate::jar_build::engine::SourceBuildProvenance;
use crate::jar_build::engine::SourceBuildSystem;
use crate::jar_build::engine::SourceGitProvenance;
use crate::jar_build::hash::ContentHash;
use crate::source_projection::checked_path::checked_file;
use eyre::ensure;
use facet::Facet;
use sha2::Digest as _;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub const RECEIPT_KEY: &str = "SFM_PRODUCER_RECEIPT_SHA256";
/// Admission metadata only; never forwarded as an input to the historical recipe.
pub(crate) const EXTERNAL_INPUTS_KEY: &str = "SFM_PRODUCER_EXTERNAL_INPUTS_SHA256";

#[derive(Clone, Facet)]
struct Output {
    path: String,
    bytes: u64,
    sha256: String,
    content_hash: ContentHash,
}

#[derive(Facet)]
struct Receipt {
    schema: String,
    repository_url: String,
    commit: String,
    source_tree: String,
    source_archive_sha256: String,
    producer_container: String,
    producer_image: String,
    java_archive_sha256: String,
    gradle_archive_sha256: String,
    download_inventory_sha256: String,
    build_log_sha256: String,
    build_system: String,
    tasks: Vec<String>,
    environment: BTreeMap<String, String>,
    exit_code: i32,
    task_output_cache_reused: bool,
    tracked_source_unchanged: bool,
    outputs: BTreeMap<String, Output>,
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", sha2::Sha256::digest(bytes))
}

fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

#[must_use]
pub fn required(coordinate: Option<&str>, build: Option<&SourceBuildProvenance>) -> bool {
    coordinate.is_some_and(|c| c.starts_with("mekanism:Mekanism:26.1.2-"))
        || build.is_some_and(|b| b.environment.contains_key(RECEIPT_KEY))
}

/// The reference is a reserved source-build environment key, preserving schema compatibility.
/// # Errors
/// Returns an error if required producer evidence is missing or does not match the artifact.
pub fn verify(
    cache: &Path,
    artifact: &Path,
    coordinate: Option<&str>,
    expected: ContentHash,
    git: Option<&SourceGitProvenance>,
    build: Option<&SourceBuildProvenance>,
) -> eyre::Result<Option<(String, Vec<u8>)>> {
    let Some((relative, raw, output)) =
        verify_receipt_metadata_only(cache, artifact, coordinate, expected, git, build)?
    else {
        return Ok(None);
    };
    let metadata = fs::metadata(artifact)?;
    ensure!(
        metadata.is_file() && metadata.len() == output.bytes,
        "producer output size mismatch"
    );
    let bytes = fs::read(artifact)?;
    ensure!(
        sha256(&bytes) == output.sha256
            && ContentHash::from_bytes(&bytes, expected.algorithm) == expected,
        "producer output bytes mismatch"
    );
    Ok(Some((relative, raw)))
}

/// Check only the historical receipt/source/recipe declaration for an absent
/// output. This is not a producer permit: its external dependency inventory
/// has no recoverable bytes and must be sealed separately before execution.
pub(crate) fn verify_recipe_without_output(
    cache: &Path,
    artifact: &Path,
    coordinate: Option<&str>,
    expected: ContentHash,
    git: Option<&SourceGitProvenance>,
    build: Option<&SourceBuildProvenance>,
) -> eyre::Result<bool> {
    let Some((_, raw, _)) =
        verify_receipt_metadata_only(cache, artifact, coordinate, expected, git, build)?
    else {
        return Ok(false);
    };
    let pin = build
        .and_then(|build| build.environment.get(EXTERNAL_INPUTS_KEY))
        .ok_or_else(|| {
            eyre::eyre!("external input closure is not sealed: missing external-input manifest pin")
        })?;
    {
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let _ = pin;
            eyre::bail!("external producer input verification is unsupported on this platform");
        }
        #[cfg(any(windows, target_os = "linux"))]
        {
            let receipt: Receipt = facet_json::from_slice(&raw)?;
            let anchor = super::source_build_external_inputs::HistoricalProducerAnchor {
                receipt_sha256: build
                    .and_then(|build| build.environment.get(RECEIPT_KEY))
                    .ok_or_else(|| eyre::eyre!("Producer recipe has no pinned receipt"))?
                    .clone(),
                repository_url: receipt.repository_url,
                commit: receipt.commit,
                source_tree: receipt.source_tree,
                gradle_archive_sha256: receipt.gradle_archive_sha256,
                java_archive_sha256: receipt.java_archive_sha256,
                tasks: receipt.tasks,
            };
            let manifest = super::source_build_external_inputs::ExternalInputManifest::load_pinned(
                cache, pin, &anchor,
            )?;
            // Validate that a strict Gradle dependency-verification file can be
            // derived. No file is staged or Gradle run here: the resolver still
            // refuses execution until the remaining boundary is implemented.
            let _verified_files = manifest.verify_all(cache)?;
            let _verification_metadata = manifest.gradle_verification_metadata()?;
        }
    }
    Ok(true)
}

/// This validates the historical receipt and recipe without a finished output.
/// It is deliberately not an admission for a missing-output build: the v1
/// receipt has only an inventory digest, not a sealed external input closure.
fn verify_receipt_metadata_only(
    cache: &Path,
    artifact: &Path,
    coordinate: Option<&str>,
    expected: ContentHash,
    git: Option<&SourceGitProvenance>,
    build: Option<&SourceBuildProvenance>,
) -> eyre::Result<Option<(String, Vec<u8>, Output)>> {
    if !required(coordinate, build) {
        return Ok(None);
    }
    let git = git.ok_or_else(|| eyre::eyre!("producer receipt requires source Git provenance"))?;
    let build =
        build.ok_or_else(|| eyre::eyre!("producer receipt requires source build provenance"))?;
    let pin = build.environment.get(RECEIPT_KEY).ok_or_else(|| eyre::eyre!("missing digest-bound producer receipt; weak metadata cannot admit this source-built input"))?;
    ensure!(digest(pin), "invalid producer receipt SHA256");
    let relative = receipt_path(cache, artifact, coordinate, pin)?;
    let path = checked_file(cache, &relative)?;
    ensure!(
        fs::metadata(&path)?.len() <= 2 * 1024 * 1024,
        "producer receipt byte budget exceeded"
    );
    let raw = fs::read(path)?;
    ensure!(sha256(&raw) == *pin, "producer receipt digest mismatch");
    let output = reviewed_output(&raw, coordinate, expected, git, build)?;
    Ok(Some((relative, raw, output)))
}

pub(crate) fn receipt_path(
    cache: &Path,
    artifact: &Path,
    coordinate: Option<&str>,
    pin: &str,
) -> eyre::Result<String> {
    ensure!(digest(pin), "invalid producer receipt SHA256");
    if let Ok(relative) = dunce::simplified(artifact).strip_prefix(dunce::simplified(cache))
        && source_build_generation::number_for(relative, coordinate)?.is_some()
    {
        return Ok(relative
            .with_file_name(source_build_generation::RECEIPT)
            .to_string_lossy()
            .replace('\\', "/"));
    }
    Ok(format!("producer-receipts/{pin}.json"))
}

/// # Errors
/// Returns an error if the supplied artifact or its producer receipt cannot be verified.
pub fn verify_supplied(
    raw: &[u8],
    coordinate: Option<&str>,
    expected: ContentHash,
    git: &SourceGitProvenance,
    build: &SourceBuildProvenance,
    size: usize,
    supplied_sha256: &str,
) -> eyre::Result<()> {
    let output = reviewed_output(raw, coordinate, expected, git, build)?;
    ensure!(
        output.bytes == size as u64 && output.sha256 == supplied_sha256,
        "producer output bytes mismatch"
    );
    Ok(())
}

fn reviewed_output(
    raw: &[u8],
    coordinate: Option<&str>,
    expected: ContentHash,
    git: &SourceGitProvenance,
    build: &SourceBuildProvenance,
) -> eyre::Result<Output> {
    let receipt: Receipt = facet_json::from_slice(raw)?;
    ensure!(
        receipt.schema == "sfm:source_producer@1",
        "unknown producer receipt schema"
    );
    ensure!(
        !git.dirty
            && git.remote_url.as_deref() == Some(receipt.repository_url.as_str())
            && git.commit == receipt.commit,
        "producer repository or revision mismatch"
    );
    ensure!(
        receipt.source_tree.len() == 40
            && receipt.source_tree.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid producer source tree"
    );
    for value in [
        &receipt.source_archive_sha256,
        &receipt.producer_container,
        &receipt.producer_image,
        &receipt.java_archive_sha256,
        &receipt.gradle_archive_sha256,
        &receipt.download_inventory_sha256,
        &receipt.build_log_sha256,
    ] {
        ensure!(digest(value), "invalid producer input digest");
    }
    ensure!(
        receipt.exit_code == 0
            && !receipt.task_output_cache_reused
            && receipt.tracked_source_unchanged,
        "producer did not complete a clean build without task-output cache reuse"
    );
    ensure!(
        matches!(build.build_system, SourceBuildSystem::GradleWrapper)
            && receipt.build_system == "gradle-wrapper"
            && receipt.tasks == build.tasks,
        "producer build recipe mismatch"
    );
    let mut environment = build.environment.clone();
    environment.remove(RECEIPT_KEY);
    environment.remove(EXTERNAL_INPUTS_KEY);
    ensure!(
        receipt.environment == environment,
        "producer environment mismatch"
    );
    let coordinate = coordinate.ok_or_else(|| eyre::eyre!("producer output has no coordinate"))?;
    let output = receipt
        .outputs
        .get(coordinate)
        .ok_or_else(|| eyre::eyre!("producer does not record this artifact"))?;
    ensure!(
        output.path == build.output_path.to_string_lossy().replace('\\', "/")
            && output.content_hash == expected,
        "producer output path or locked content hash mismatch"
    );
    ensure!(
        digest(&output.sha256) && output.bytes <= 64 * 1024 * 1024,
        "invalid producer output digest or size"
    );
    Ok(output.clone())
}

#[cfg(any(test, feature = "test-fixtures"))]
pub mod test_fixtures {
    #[cfg(test)]
    use super::EXTERNAL_INPUTS_KEY;
    use super::Output;
    use super::RECEIPT_KEY;
    use super::Receipt;
    use super::sha256;
    #[cfg(test)]
    use super::verify;
    #[cfg(test)]
    use super::verify_receipt_metadata_only;
    #[cfg(test)]
    use super::verify_recipe_without_output;
    use crate::jar_build::ArtifactLockEntry;
    use crate::jar_build::ArtifactSource;
    use crate::jar_build::SourceBuildProvenance;
    use crate::jar_build::SourceGitProvenance;
    use crate::jar_build::hash::ContentHash;
    use crate::jar_build::hash::ContentHashAlgorithm;
    use eyre::ContextCompat;
    use eyre::Result;
    use sfm_lockfile::SourceBuildSystem;
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::Path;
    use std::path::PathBuf;
    const COORDINATE: &str = "mekanism:Mekanism:26.1.2-10.8.0.86";

    fn fixture() -> Result<(
        tempfile::TempDir,
        PathBuf,
        SourceGitProvenance,
        SourceBuildProvenance,
        ContentHash,
        Receipt,
    )> {
        let cache = tempfile::tempdir()?;
        let path = cache.path().join("output.jar");
        fs::write(&path, b"fresh producer output")?;
        let hash = ContentHash::from_path(&path, ContentHashAlgorithm::Blake3)?;
        let git = SourceGitProvenance {
            root: "unused".into(),
            commit: "a".repeat(40),
            branch: "26.1".into(),
            dirty: false,
            remote_url: Some("https://github.com/mekanism/Mekanism/".into()),
        };
        let build = SourceBuildProvenance {
            build_system: SourceBuildSystem::GradleWrapper,
            tasks: vec!["jar".into()],
            environment: BTreeMap::from([("BUILD_NUMBER".into(), "86".into())]),
            output_path: "build/libs/output.jar".into(),
        };
        let receipt = Receipt {
            schema: "sfm:source_producer@1".into(),
            repository_url: git
                .remote_url
                .clone()
                .wrap_err("fixture has no repository URL")?,
            commit: git.commit.clone(),
            source_tree: "b".repeat(40),
            source_archive_sha256: "1".repeat(64),
            producer_container: "2".repeat(64),
            producer_image: "3".repeat(64),
            java_archive_sha256: "4".repeat(64),
            gradle_archive_sha256: "5".repeat(64),
            download_inventory_sha256: "6".repeat(64),
            build_log_sha256: "7".repeat(64),
            build_system: "gradle-wrapper".into(),
            tasks: build.tasks.clone(),
            environment: build.environment.clone(),
            exit_code: 0,
            task_output_cache_reused: false,
            tracked_source_unchanged: true,
            outputs: BTreeMap::from([(
                COORDINATE.into(),
                Output {
                    path: "build/libs/output.jar".into(),
                    bytes: fs::metadata(&path)?.len(),
                    sha256: sha256(&fs::read(&path)?),
                    content_hash: hash,
                },
            )]),
        };
        Ok((cache, path, git, build, hash, receipt))
    }

    /// # Panics
    /// Panics if the fixture files cannot be prepared.
    #[must_use]
    pub fn resolver_fixture() -> (tempfile::TempDir, PathBuf, ArtifactLockEntry) {
        resolver_fixture_with_contents(b"fresh producer output")
            .unwrap_or_else(|error| panic!("prepare source build resolver fixture: {error:#}"))
    }

    /// # Panics
    /// Panics if the rebuilt fixture files cannot be prepared.
    #[must_use]
    pub fn rebuilt_resolver_fixture() -> (tempfile::TempDir, PathBuf, ArtifactLockEntry) {
        resolver_fixture_with_contents(b"rebuilt producer output").unwrap_or_else(|error| {
            panic!("prepare rebuilt source build resolver fixture: {error:#}")
        })
    }

    fn resolver_fixture_with_contents(
        contents: &[u8],
    ) -> Result<(tempfile::TempDir, PathBuf, ArtifactLockEntry)> {
        let (cache, original, git, mut build, _, mut receipt) = fixture()?;
        fs::write(&original, contents)?;
        let hash = ContentHash::from_path(&original, ContentHashAlgorithm::Blake3)?;
        let output = receipt
            .outputs
            .get_mut(COORDINATE)
            .wrap_err("missing fixture output")?;
        output.bytes = contents.len() as u64;
        output.sha256 = sha256(contents);
        output.content_hash = hash;
        let path = cache.path().join("producer-outputs/test/output.jar");
        fs::create_dir_all(
            path.parent()
                .wrap_err("fixture output has no parent directory")?,
        )?;
        fs::rename(original, &path)?;
        pin(cache.path(), &mut build, &receipt)?;
        let entry = ArtifactLockEntry {
            coordinate: Some(COORDINATE.into()),
            source: ArtifactSource::SourceBuild,
            repository: None,
            url: Some(
                git.remote_url
                    .clone()
                    .wrap_err("fixture has no repository URL")?,
            ),
            cache_path: "$sfm-cache/producer-outputs/test/output.jar".into(),
            original_path: None,
            source_relative_path: Some(build.output_path.clone()),
            source_git: Some(git),
            source_build: Some(build),
            hash,
            weak: None,
        };
        Ok((cache, path, entry))
    }

    fn pin(cache: &Path, build: &mut SourceBuildProvenance, receipt: &Receipt) -> Result<PathBuf> {
        let bytes = facet_json::to_string(receipt)?.into_bytes();
        let digest = sha256(&bytes);
        let path = cache.join(format!("producer-receipts/{digest}.json"));
        fs::create_dir_all(
            path.parent()
                .wrap_err("fixture output has no parent directory")?,
        )?;
        fs::write(&path, bytes)?;
        build.environment.insert(RECEIPT_KEY.into(), digest);
        Ok(path)
    }

    #[test]
    fn producer_requires_digest_reference_even_for_an_exact_artifact_hash() {
        let (cache, path, git, build, hash, _) = fixture().unwrap();
        drop(
            verify(
                cache.path(),
                &path,
                Some(COORDINATE),
                hash,
                Some(&git),
                Some(&build),
            )
            .unwrap_err(),
        );
    }

    #[test]
    fn producer_validates_receipt_and_output_bytes() {
        let (cache, path, git, mut build, hash, receipt) = fixture().unwrap();
        let proof = pin(cache.path(), &mut build, &receipt).unwrap();
        assert!(
            verify(
                cache.path(),
                &path,
                Some(COORDINATE),
                hash,
                Some(&git),
                Some(&build)
            )
            .unwrap()
            .is_some()
        );
        fs::write(&path, b"different output").unwrap();
        drop(
            verify(
                cache.path(),
                &path,
                Some(COORDINATE),
                hash,
                Some(&git),
                Some(&build),
            )
            .unwrap_err(),
        );
        fs::remove_file(proof).unwrap();
        drop(
            verify(
                cache.path(),
                &path,
                Some(COORDINATE),
                hash,
                Some(&git),
                Some(&build),
            )
            .unwrap_err(),
        );
    }

    #[test]
    fn metadata_preflight_is_not_missing_output_admission() {
        let (cache, path, mut git, mut build, hash, receipt) = fixture().unwrap();
        pin(cache.path(), &mut build, &receipt).unwrap();
        fs::remove_file(&path).unwrap();
        assert!(
            verify_receipt_metadata_only(
                cache.path(),
                &path,
                Some(COORDINATE),
                hash,
                Some(&git),
                Some(&build)
            )
            .unwrap()
            .is_some()
        );
        drop(
            verify(
                cache.path(),
                &path,
                Some(COORDINATE),
                hash,
                Some(&git),
                Some(&build),
            )
            .unwrap_err(),
        );
        let error = verify_recipe_without_output(
            cache.path(),
            &path,
            Some(COORDINATE),
            hash,
            Some(&git),
            Some(&build),
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("missing external-input manifest pin"),
            "{error}"
        );
        git.commit = "c".repeat(40);
        assert!(
            verify_receipt_metadata_only(
                cache.path(),
                &path,
                Some(COORDINATE),
                hash,
                Some(&git),
                Some(&build)
            )
            .is_err()
        );
    }

    #[test]
    fn declared_external_manifest_must_exist_before_missing_output_preflight() {
        let (cache, path, git, mut build, hash, receipt) = fixture().unwrap();
        pin(cache.path(), &mut build, &receipt).unwrap();
        fs::remove_file(&path).unwrap();
        build
            .environment
            .insert(EXTERNAL_INPUTS_KEY.into(), "8".repeat(64));
        drop(
            verify_recipe_without_output(
                cache.path(),
                &path,
                Some(COORDINATE),
                hash,
                Some(&git),
                Some(&build),
            )
            .unwrap_err(),
        );
        assert!(!cache.path().join("producer-external-inputs").exists());
    }

    #[test]
    fn producer_rejects_digest_mismatch_and_traversal_reference() {
        let (cache, path, git, mut build, hash, receipt) = fixture().unwrap();
        let proof = pin(cache.path(), &mut build, &receipt).unwrap();
        fs::write(proof, b"{}").unwrap();
        drop(
            verify(
                cache.path(),
                &path,
                Some(COORDINATE),
                hash,
                Some(&git),
                Some(&build),
            )
            .unwrap_err(),
        );
        build
            .environment
            .insert(RECEIPT_KEY.into(), "../outside".into());
        drop(
            verify(
                cache.path(),
                &path,
                Some(COORDINATE),
                hash,
                Some(&git),
                Some(&build),
            )
            .unwrap_err(),
        );
    }

    #[test]
    fn producer_rejects_rehashed_but_inconsistent_execution_receipts() {
        for case in 0..9 {
            let (cache, path, git, mut build, hash, mut receipt) = fixture().unwrap();
            match case {
                0 => receipt.commit = "c".repeat(40),
                1 => receipt.repository_url = "https://example.invalid/other".into(),
                2 => receipt.exit_code = 1,
                3 => receipt.task_output_cache_reused = true,
                4 => receipt.tracked_source_unchanged = false,
                5 => receipt.java_archive_sha256 = "missing SDK pin".into(),
                6 => receipt.tasks = vec!["publish".into()],
                7 => receipt.outputs.get_mut(COORDINATE).unwrap().sha256 = "0".repeat(64),
                _ => {
                    receipt.outputs.get_mut(COORDINATE).unwrap().content_hash =
                        ContentHash::parse(&format!("blake3:{}", "0".repeat(40))).unwrap();
                }
            }
            pin(cache.path(), &mut build, &receipt).unwrap();
            assert!(
                verify(
                    cache.path(),
                    &path,
                    Some(COORDINATE),
                    hash,
                    Some(&git),
                    Some(&build)
                )
                .is_err(),
                "inconsistent receipt case {case}"
            );
        }
    }
}
