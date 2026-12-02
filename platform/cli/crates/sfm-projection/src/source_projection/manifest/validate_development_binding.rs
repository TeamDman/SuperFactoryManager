use super::ReleaseBaselineBinding;
use super::canonical_source_selection::validate_post_baseline_canonical_sources;
use super::validate_manifest_path::has_exact_extension;
use super::validate_manifest_path::validate_path;
use super::validate_manifest_values::validate_lower_hex;
use eyre::Result;
use eyre::bail;
use std::collections::BTreeSet;

pub(super) fn validate_development_binding(baseline: &ReleaseBaselineBinding) -> Result<()> {
    if baseline.import_manifest
        != format!(
            "platform/minecraft/development-baselines/{}/import.json",
            baseline.target_id
        )
    {
        bail!(
            "development import manifest path must match target `{}`",
            baseline.target_id
        );
    }
    validate_lower_hex(
        baseline.canonical_commit.as_deref().unwrap_or_default(),
        40,
        "development canonical commit",
    )?;
    validate_lower_hex(
        baseline
            .gradle_provenance_sha256
            .as_deref()
            .unwrap_or_default(),
        64,
        "development Gradle provenance SHA-256",
    )?;
    validate_lower_hex(
        baseline
            .project_fixture_provenance_sha256
            .as_deref()
            .unwrap_or_default(),
        64,
        "development project fixture provenance SHA-256",
    )?;
    let mut test_paths = BTreeSet::new();
    for (path, digest) in &baseline.post_baseline_test_sources {
        validate_path(path, "post-baseline test source")?;
        if !path.starts_with("src/test/java/") || !has_exact_extension(path, "java") {
            bail!("post-baseline test source `{path}` must be a src/test/java/... .java path");
        }
        if !test_paths.insert(path.to_ascii_lowercase()) {
            bail!("case-colliding post-baseline test source `{path}`");
        }
        validate_lower_hex(digest, 64, "post-baseline test source SHA-256")?;
    }
    let mut gradle_paths = BTreeSet::new();
    for (path, digest) in &baseline.post_baseline_gradle_sources {
        validate_path(path, "post-baseline Gradle source")?;
        if !path.starts_with("gradle/") || !has_exact_extension(path, "gradle") {
            bail!("post-baseline Gradle source `{path}` must be a gradle/... .gradle path");
        }
        if !gradle_paths.insert(path.to_ascii_lowercase()) {
            bail!("case-colliding post-baseline Gradle source `{path}`");
        }
        validate_lower_hex(digest, 64, "post-baseline Gradle source SHA-256")?;
    }
    validate_post_baseline_canonical_sources(baseline)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::BaselineKind;
    use super::super::SourceProjectionManifest;
    use super::super::test_fixtures::release_binding;
    use super::super::test_fixtures::sample;
    use std::collections::BTreeMap;

    #[test]
    fn development_head_binding_requires_pinned_commits_gradle_and_fixture_hashes() {
        let mut manifest = sample();
        let mut binding = release_binding("1.19.2");
        binding.kind = BaselineKind::DevelopmentHead;
        binding.import_manifest =
            "platform/minecraft/development-baselines/1.19.2/import.json".to_owned();
        binding.canonical_commit = Some("c".repeat(40));
        binding.gradle_provenance_sha256 = Some("d".repeat(64));
        binding.project_fixture_provenance_sha256 = Some("e".repeat(64));
        manifest.presets[0].release_baselines.push(binding);
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        manifest.validate().unwrap();
        let json = manifest.to_json().unwrap();
        assert_eq!(
            SourceProjectionManifest::from_json(&json).unwrap(),
            manifest
        );

        manifest.presets[0].release_baselines[0].canonical_commit = None;
        assert!(manifest.validate().is_err());
        manifest.presets[0].release_baselines[0].canonical_commit = Some("c".repeat(40));
        manifest.presets[0].release_baselines[0].gradle_provenance_sha256 = None;
        assert!(manifest.validate().is_err());
        manifest.presets[0].release_baselines[0].gradle_provenance_sha256 = Some("d".repeat(64));
        manifest.presets[0].release_baselines[0].project_fixture_provenance_sha256 = None;
        assert!(manifest.validate().is_err());
    }

    #[test]
    fn follow_primary_unchanged_is_development_only_and_identity_bound() {
        let mut manifest = sample();
        let mut binding = release_binding("1.19.2");
        manifest.presets[0].release_baselines.push(binding.clone());
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        let released_identity = manifest.presets[0].identity.clone();
        manifest.presets[0].release_baselines[0].follow_primary_unchanged = true;
        assert_eq!(
            manifest
                .compute_preset_identity(&manifest.presets[0])
                .unwrap(),
            released_identity,
            "the development-only field cannot change a release identity"
        );
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("release import cannot declare development-head identities")
        );

        binding.kind = BaselineKind::DevelopmentHead;
        binding.import_manifest =
            "platform/minecraft/development-baselines/1.19.2/import.json".to_owned();
        binding.canonical_commit = Some("c".repeat(40));
        binding.gradle_provenance_sha256 = Some("d".repeat(64));
        binding.project_fixture_provenance_sha256 = Some("e".repeat(64));
        manifest.presets[0].release_baselines[0] = binding;
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        let pinned_identity = manifest.presets[0].identity.clone();
        manifest.presets[0].release_baselines[0].follow_primary_unchanged = true;
        assert_ne!(
            manifest
                .compute_preset_identity(&manifest.presets[0])
                .unwrap(),
            pinned_identity
        );
        assert!(
            manifest.validate().is_err(),
            "the old identity must fail closed"
        );
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        manifest.validate().unwrap();
    }

    #[test]
    fn post_baseline_test_sources_are_development_only_and_content_bound() {
        let path = "src/test/java/example/PortableTest.java";
        let mut manifest = sample();
        let mut binding = release_binding("1.19.2");
        binding
            .post_baseline_test_sources
            .insert(path.to_owned(), "a".repeat(64));
        manifest.presets[0].release_baselines.push(binding);
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("release import cannot declare development-head identities")
        );

        let binding = &mut manifest.presets[0].release_baselines[0];
        binding.kind = BaselineKind::DevelopmentHead;
        binding.import_manifest =
            "platform/minecraft/development-baselines/1.19.2/import.json".to_owned();
        binding.canonical_commit = Some("c".repeat(40));
        binding.gradle_provenance_sha256 = Some("d".repeat(64));
        binding.project_fixture_provenance_sha256 = Some("e".repeat(64));
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        manifest.validate().unwrap();
        let pinned_identity = manifest.presets[0].identity.clone();

        manifest.presets[0].release_baselines[0]
            .post_baseline_test_sources
            .insert(path.to_owned(), "f".repeat(64));
        assert_ne!(
            manifest
                .compute_preset_identity(&manifest.presets[0])
                .unwrap(),
            pinned_identity
        );
        assert!(manifest.validate().is_err());
    }

    #[test]
    fn post_baseline_test_sources_reject_non_test_unsafe_and_case_colliding_paths() {
        let mut manifest = sample();
        let mut binding = release_binding("1.19.2");
        binding.kind = BaselineKind::DevelopmentHead;
        binding.import_manifest =
            "platform/minecraft/development-baselines/1.19.2/import.json".to_owned();
        binding.canonical_commit = Some("c".repeat(40));
        binding.gradle_provenance_sha256 = Some("d".repeat(64));
        binding.project_fixture_provenance_sha256 = Some("e".repeat(64));
        manifest.presets[0].release_baselines.push(binding);
        for path in [
            "src/main/java/example/Portable.java",
            "src/test/java/../Portable.java",
            "src/test/java/CON.java",
            "src/test/java/example/Portable.txt",
        ] {
            manifest.presets[0].release_baselines[0].post_baseline_test_sources =
                BTreeMap::from([(path.to_owned(), "a".repeat(64))]);
            manifest.presets[0].identity = manifest
                .compute_preset_identity(&manifest.presets[0])
                .unwrap();
            assert!(manifest.validate().is_err(), "accepted {path}");
        }
        manifest.presets[0].release_baselines[0].post_baseline_test_sources = BTreeMap::from([
            (
                "src/test/java/example/Portable.java".to_owned(),
                "a".repeat(64),
            ),
            (
                "src/test/java/example/portable.java".to_owned(),
                "b".repeat(64),
            ),
        ]);
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        assert!(manifest.validate().is_err());
    }

    #[test]
    fn post_baseline_gradle_sources_are_development_only_and_content_bound() {
        let path = "gradle/lockfile-features.gradle";
        let mut manifest = sample();
        let mut binding = release_binding("1.19.2");
        binding
            .post_baseline_gradle_sources
            .insert(path.to_owned(), "a".repeat(64));
        manifest.presets[0].release_baselines.push(binding);
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("release import cannot declare development-head identities")
        );

        let binding = &mut manifest.presets[0].release_baselines[0];
        binding.kind = BaselineKind::DevelopmentHead;
        binding.import_manifest =
            "platform/minecraft/development-baselines/1.19.2/import.json".to_owned();
        binding.canonical_commit = Some("c".repeat(40));
        binding.gradle_provenance_sha256 = Some("d".repeat(64));
        binding.project_fixture_provenance_sha256 = Some("e".repeat(64));
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        manifest.validate().unwrap();
        let pinned_identity = manifest.presets[0].identity.clone();
        assert_eq!(
            SourceProjectionManifest::from_json(&manifest.to_json().unwrap()).unwrap(),
            manifest
        );

        manifest.presets[0].release_baselines[0]
            .post_baseline_gradle_sources
            .insert(path.to_owned(), "f".repeat(64));
        assert_ne!(
            manifest
                .compute_preset_identity(&manifest.presets[0])
                .unwrap(),
            pinned_identity
        );
        assert!(manifest.validate().is_err());
    }

    #[test]
    fn post_baseline_gradle_sources_reject_unsafe_paths_and_digests() {
        let mut manifest = sample();
        let mut binding = release_binding("1.19.2");
        binding.kind = BaselineKind::DevelopmentHead;
        binding.import_manifest =
            "platform/minecraft/development-baselines/1.19.2/import.json".to_owned();
        binding.canonical_commit = Some("c".repeat(40));
        binding.gradle_provenance_sha256 = Some("d".repeat(64));
        binding.project_fixture_provenance_sha256 = Some("e".repeat(64));
        manifest.presets[0].release_baselines.push(binding);
        for path in [
            "build.gradle",
            "gradle/../build.gradle",
            "gradle/CON.gradle",
            "gradle/source-excludes/1.19.2/main-java.txt",
        ] {
            manifest.presets[0].release_baselines[0].post_baseline_gradle_sources =
                BTreeMap::from([(path.to_owned(), "a".repeat(64))]);
            manifest.presets[0].identity = manifest
                .compute_preset_identity(&manifest.presets[0])
                .unwrap();
            assert!(manifest.validate().is_err(), "accepted {path}");
        }
        manifest.presets[0].release_baselines[0].post_baseline_gradle_sources = BTreeMap::from([(
            "gradle/lockfile-features.gradle".to_owned(),
            "not-a-sha256".to_owned(),
        )]);
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        assert!(manifest.validate().is_err());
    }
}
