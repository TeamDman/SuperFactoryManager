use super::BaselineKind;
use super::ReleaseBaselineBinding;
use super::preset_hash::hash_part;
use super::validate_manifest_path::has_exact_extension;
use super::validate_manifest_path::validate_path;
use super::validate_manifest_values::validate_lower_hex;
use super::validate_manifest_values::validate_template_key;
use blake3::Hasher;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct CanonicalSourceSelection {
    /// SHA-256 of the authored primary Java file, without the `sha256:` prefix.
    pub source_sha256: String,
    /// SHA-256 of the rendered Java file, including its generated banner.
    pub output_sha256: String,
    /// SHA-256 of the verified imported Java output before an intentional
    /// development-only change. Absent for byte-preserving ownership changes.
    #[facet(default)]
    pub imported_output_sha256: Option<String>,
    /// Enabled build-time feature authorizing the output difference above.
    #[facet(default)]
    pub required_feature: Option<String>,
}

pub(super) fn hash_post_baseline_canonical_sources(
    hasher: &mut Hasher,
    baseline: &ReleaseBaselineBinding,
) {
    if baseline.post_baseline_canonical_sources.is_empty() {
        return;
    }
    if baseline.kind == BaselineKind::DevelopmentHead {
        hash_part(hasher, "post_baseline_canonical_sources");
        hash_part(
            hasher,
            &baseline.post_baseline_canonical_sources.len().to_string(),
        );
        for (path, selected) in &baseline.post_baseline_canonical_sources {
            hash_part(hasher, path);
            hash_part(hasher, &selected.source_sha256);
            hash_part(hasher, &selected.output_sha256);
            if let Some(imported) = &selected.imported_output_sha256 {
                hash_part(hasher, "imported_output_sha256");
                hash_part(hasher, imported);
            }
            if let Some(feature) = &selected.required_feature {
                hash_part(hasher, "required_feature");
                hash_part(hasher, feature);
            }
        }
    } else {
        // Empty release selections retain every published identity.
        hash_part(hasher, "release_post_baseline_canonical_sources");
        hash_part(
            hasher,
            &baseline.post_baseline_canonical_sources.len().to_string(),
        );
        for (path, selected) in &baseline.post_baseline_canonical_sources {
            hash_part(hasher, path);
            hash_part(hasher, &selected.source_sha256);
            hash_part(hasher, &selected.output_sha256);
            hash_part(
                hasher,
                selected
                    .imported_output_sha256
                    .as_deref()
                    .unwrap_or_default(),
            );
            hash_part(
                hasher,
                selected.required_feature.as_deref().unwrap_or_default(),
            );
        }
    }
}

pub(super) fn validate_post_baseline_canonical_sources(
    baseline: &ReleaseBaselineBinding,
) -> Result<()> {
    let mut paths = BTreeSet::new();
    for (path, selected) in &baseline.post_baseline_canonical_sources {
        validate_path(path, "post-baseline canonical source")?;
        if !path.starts_with("src/main/java/") || !has_exact_extension(path, "java") {
            bail!("post-baseline canonical source `{path}` must be a src/main/java/... .java path");
        }
        if !paths.insert(path.to_ascii_lowercase()) {
            bail!("case-colliding post-baseline canonical source `{path}`");
        }
        validate_lower_hex(&selected.source_sha256, 64, "canonical source SHA-256")?;
        validate_lower_hex(&selected.output_sha256, 64, "canonical output SHA-256")?;
        match (&selected.imported_output_sha256, &selected.required_feature) {
            (Some(imported), Some(feature)) => {
                validate_lower_hex(imported, 64, "imported canonical output SHA-256")?;
                validate_template_key(feature, "required feature")?;
                ensure!(
                    imported != &selected.output_sha256,
                    "changed canonical output must differ from imported output"
                );
            }
            (None, None) => {}
            _ => {
                bail!(
                    "changed canonical selection requires both imported output SHA-256 and required feature"
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::BaselineKind;
    use super::super::CanonicalSourceSelection;
    use super::super::PathEffect;
    use super::super::PathEffectKind;
    use super::super::ProjectionFeature;
    use super::super::ProjectionTarget;
    use super::super::SourceProjectionManifest;
    use super::super::canonical_source_selection::validate_post_baseline_canonical_sources;
    use super::super::test_fixtures::release_binding;
    use super::super::test_fixtures::sample;
    use std::collections::BTreeMap;

    #[test]
    fn ungated_release_canonical_selection_is_rejected_and_development_is_identity_bound() {
        let path = "src/main/java/example/VersionAdapter.java";
        let mut manifest = sample();
        let mut binding = release_binding("1.19.2");
        binding.post_baseline_canonical_sources.insert(
            path.to_owned(),
            CanonicalSourceSelection {
                source_sha256: "a".repeat(64),
                output_sha256: "b".repeat(64),
                imported_output_sha256: None,
                required_feature: None,
            },
        );
        manifest.presets[0].release_baselines.push(binding);
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("release-tag canonical changes require reviewed imported output")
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
            .post_baseline_canonical_sources
            .get_mut(path)
            .unwrap()
            .output_sha256 = "f".repeat(64);
        assert_ne!(
            manifest
                .compute_preset_identity(&manifest.presets[0])
                .unwrap(),
            pinned_identity
        );
        assert!(manifest.validate().is_err());
    }

    #[test]
    fn gated_release_canonical_selection_is_identity_bound_and_cannot_change_published_preset() {
        let path = "src/main/java/example/RegexCache.java";
        let mut manifest = sample();
        manifest.features[0].id = "regex_overlap_fix".to_owned();
        manifest.features[0].source_effects[0] = PathEffect {
            output_path: path.to_owned(),
            kind: PathEffectKind::Template,
            input_path: None,
        };
        manifest.presets[0].id = "future-regex-candidate".to_owned();
        manifest.presets[0].enabled_features = vec!["regex_overlap_fix".to_owned()];
        let mut binding = release_binding("1.19.2");
        binding.post_baseline_canonical_sources.insert(
            path.to_owned(),
            CanonicalSourceSelection {
                source_sha256: "a".repeat(64),
                output_sha256: "b".repeat(64),
                imported_output_sha256: Some("c".repeat(64)),
                required_feature: Some("regex_overlap_fix".to_owned()),
            },
        );
        manifest.presets[0].release_baselines.push(binding);
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        manifest.validate().unwrap();
        let pinned_identity = manifest.presets[0].identity.clone();

        for field in ["source", "output", "imported", "feature", "path"] {
            let mut changed = manifest.clone();
            let selected =
                &mut changed.presets[0].release_baselines[0].post_baseline_canonical_sources;
            match field {
                "source" => selected.get_mut(path).unwrap().source_sha256 = "d".repeat(64),
                "output" => selected.get_mut(path).unwrap().output_sha256 = "d".repeat(64),
                "imported" => {
                    selected.get_mut(path).unwrap().imported_output_sha256 = Some("d".repeat(64));
                }
                "feature" => {
                    selected.get_mut(path).unwrap().required_feature = Some("other".to_owned());
                }
                "path" => {
                    let value = selected.remove(path).unwrap();
                    selected.insert("src/main/java/example/Other.java".to_owned(), value);
                }
                _ => unreachable!(),
            }
            assert_ne!(
                changed
                    .compute_preset_identity(&changed.presets[0])
                    .unwrap(),
                pinned_identity,
                "{field} was not identity-bound"
            );
            assert!(changed.validate().is_err(), "{field} drift was accepted");
        }

        manifest.presets[0].enabled_features.clear();
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        assert!(manifest.validate().is_err());

        manifest.presets[0].enabled_features = vec!["regex_overlap_fix".to_owned()];
        manifest.presets[0].id = "released-4.34.0".to_owned();
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        assert!(manifest.validate().is_err());
    }

    #[test]
    fn changed_canonical_selection_requires_a_matching_enabled_feature() {
        let path = "src/main/java/example/RegexCache.java";
        let mut manifest = sample();
        manifest.features[0] = ProjectionFeature {
            id: "regex_overlap_fix".to_owned(),
            supported_targets: vec!["1.19.2".to_owned()],
            requires: vec![],
            source_effects: vec![PathEffect {
                output_path: path.to_owned(),
                kind: PathEffectKind::Template,
                input_path: None,
            }],
            resource_effects: vec![],
            dependency_effects: vec![],
        };
        manifest.presets[0].enabled_features = vec!["regex_overlap_fix".to_owned()];
        let mut binding = release_binding("1.19.2");
        binding.kind = BaselineKind::DevelopmentHead;
        binding.import_manifest =
            "platform/minecraft/development-baselines/1.19.2/import.json".to_owned();
        binding.canonical_commit = Some("c".repeat(40));
        binding.gradle_provenance_sha256 = Some("d".repeat(64));
        binding.project_fixture_provenance_sha256 = Some("e".repeat(64));
        binding.post_baseline_canonical_sources.insert(
            path.to_owned(),
            CanonicalSourceSelection {
                source_sha256: "a".repeat(64),
                output_sha256: "b".repeat(64),
                imported_output_sha256: Some("c".repeat(64)),
                required_feature: Some("regex_overlap_fix".to_owned()),
            },
        );
        manifest.presets[0].release_baselines.push(binding);
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        manifest.validate().unwrap();
        assert_eq!(
            SourceProjectionManifest::from_json(&manifest.to_json().unwrap()).unwrap(),
            manifest
        );

        let selected = manifest.presets[0].release_baselines[0]
            .post_baseline_canonical_sources
            .get_mut(path)
            .unwrap();
        selected.imported_output_sha256 = None;
        assert!(manifest.validate().is_err());
        manifest.presets[0].release_baselines[0]
            .post_baseline_canonical_sources
            .get_mut(path)
            .unwrap()
            .imported_output_sha256 = Some("c".repeat(64));

        manifest.presets[0].enabled_features.clear();
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("without enabled feature")
        );
        manifest.presets[0].enabled_features = vec!["regex_overlap_fix".to_owned()];

        manifest.features[0].source_effects[0].output_path =
            "src/main/java/example/Unrelated.java".to_owned();
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("does not template")
        );
        manifest.features[0].source_effects[0].output_path = path.to_owned();

        manifest.targets.push(ProjectionTarget {
            id: "26.1.2".to_owned(),
            template_key: "mc_26_1_2".to_owned(),
            minecraft_version: "26.1.2".to_owned(),
            loader: "neoforge".to_owned(),
            java_major: 25,
            project_dir: "platform/minecraft/mc-version/26.1.2".to_owned(),
        });
        manifest.features[0].supported_targets = vec!["26.1.2".to_owned()];
        let error = manifest.validate().unwrap_err().to_string();
        assert!(error.contains("for target `1.19.2`"), "{error}");
        manifest.features[0].supported_targets = vec!["1.19.2".to_owned()];

        manifest.presets[0].release_baselines[0].kind = BaselineKind::ReleaseTag;
        manifest.presets[0].release_baselines[0].import_manifest =
            "platform/minecraft/release-baselines/released-4.34.0/1.19.2/import.json".to_owned();
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("release import cannot declare development-head identities")
        );
    }

    #[test]
    fn canonical_main_source_selection_rejects_wrong_paths_and_digests() {
        let mut binding = release_binding("1.19.2");
        for path in [
            "src/test/java/example/VersionAdapter.java",
            "src/main/java/../VersionAdapter.java",
            "src/main/java/example/VersionAdapter.JAVA",
        ] {
            binding.post_baseline_canonical_sources = BTreeMap::from([(
                path.to_owned(),
                CanonicalSourceSelection {
                    source_sha256: "a".repeat(64),
                    output_sha256: "b".repeat(64),
                    imported_output_sha256: None,
                    required_feature: None,
                },
            )]);
            assert!(validate_post_baseline_canonical_sources(&binding).is_err());
        }
        binding.post_baseline_canonical_sources = BTreeMap::from([
            (
                "src/main/java/example/VersionAdapter.java".to_owned(),
                CanonicalSourceSelection {
                    source_sha256: "a".repeat(64),
                    output_sha256: "b".repeat(64),
                    imported_output_sha256: None,
                    required_feature: None,
                },
            ),
            (
                "src/main/java/example/versionadapter.java".to_owned(),
                CanonicalSourceSelection {
                    source_sha256: "a".repeat(64),
                    output_sha256: "b".repeat(64),
                    imported_output_sha256: None,
                    required_feature: None,
                },
            ),
        ]);
        assert!(validate_post_baseline_canonical_sources(&binding).is_err());
        binding
            .post_baseline_canonical_sources
            .remove("src/main/java/example/versionadapter.java");
        binding
            .post_baseline_canonical_sources
            .get_mut("src/main/java/example/VersionAdapter.java")
            .unwrap()
            .source_sha256 = "bad".to_owned();
        assert!(validate_post_baseline_canonical_sources(&binding).is_err());
    }
}
