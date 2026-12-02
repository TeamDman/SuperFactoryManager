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
pub struct VersionSourceSelection {
    /// Exact authored path under `platform/minecraft/version-sources/<target>/`.
    /// The checked-in `mc-version` project is generated output, never input.
    pub source_path: String,
    pub source_sha256: String,
    /// SHA-256 of Java after template rendering and the generated banner.
    pub output_sha256: String,
    /// Required when replacing an imported `Changed` or `ReleaseOnly` path.
    /// An absent hash selects a new output path instead.
    #[facet(default)]
    pub imported_output_sha256: Option<String>,
    /// Required for a new path or a changed rendered output. A byte-preserving
    /// replacement can omit it while retaining the imported-output guard.
    #[facet(default)]
    pub required_feature: Option<String>,
}

pub(super) fn hash_post_baseline_version_sources(
    hasher: &mut Hasher,
    baseline: &ReleaseBaselineBinding,
) {
    if baseline.post_baseline_version_sources.is_empty() {
        return;
    }
    hash_part(hasher, "post_baseline_version_sources");
    hash_part(
        hasher,
        &baseline.post_baseline_version_sources.len().to_string(),
    );
    for (path, selected) in &baseline.post_baseline_version_sources {
        hash_part(hasher, path);
        hash_part(hasher, &selected.source_path);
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

pub(super) fn validate_post_baseline_version_sources(
    baseline: &ReleaseBaselineBinding,
) -> Result<()> {
    let mut paths = BTreeSet::new();
    let canonical_paths: BTreeSet<_> = baseline
        .post_baseline_canonical_sources
        .keys()
        .map(|path| path.to_ascii_lowercase())
        .collect();
    for (path, selected) in &baseline.post_baseline_version_sources {
        validate_path(path, "post-baseline version source output")?;
        ensure!(
            path.starts_with("src/main/java/") && has_exact_extension(path, "java"),
            "post-baseline version source output `{path}` must be a src/main/java/... .java path"
        );
        let folded = path.to_ascii_lowercase();
        ensure!(
            paths.insert(folded.clone()),
            "case-colliding post-baseline version source output `{path}`"
        );
        ensure!(
            !canonical_paths.contains(&folded),
            "post-baseline version source `{path}` conflicts with a canonical selection"
        );
        validate_path(&selected.source_path, "post-baseline version source input")?;
        ensure!(
            selected.source_path
                == format!(
                    "platform/minecraft/version-sources/{}/{path}",
                    baseline.target_id
                ),
            "post-baseline version source `{path}` must use the exact authored target path"
        );
        validate_lower_hex(&selected.source_sha256, 64, "version source SHA-256")?;
        validate_lower_hex(&selected.output_sha256, 64, "version output SHA-256")?;
        match (&selected.imported_output_sha256, &selected.required_feature) {
            (Some(imported), Some(feature)) => {
                validate_lower_hex(imported, 64, "imported version output SHA-256")?;
                validate_template_key(feature, "required feature")?;
                ensure!(
                    imported != &selected.output_sha256,
                    "feature-gated version output `{path}` must differ from imported output"
                );
            }
            (Some(imported), None) => {
                validate_lower_hex(imported, 64, "imported version output SHA-256")?;
                ensure!(
                    imported == &selected.output_sha256,
                    "changed version output `{path}` requires a feature gate"
                );
            }
            (None, Some(feature)) => {
                validate_template_key(feature, "required feature")?;
            }
            (None, None) => {
                bail!("new version output `{path}` requires a feature gate");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::CanonicalSourceSelection;
    use super::super::PathEffect;
    use super::super::PathEffectKind;
    use super::super::ProjectionTarget;
    use super::super::SourceProjectionManifest;
    use super::super::VersionSourceSelection;
    use super::super::test_fixtures::release_binding;
    use super::super::test_fixtures::sample;
    use super::super::version_source_selection::validate_post_baseline_version_sources;

    fn version_source_manifest(imported: bool) -> SourceProjectionManifest {
        let mut manifest = sample();
        let path = "src/main/java/example/VersionAdapter.java";
        let source_path = format!("platform/minecraft/version-sources/1.19.2/{path}");
        manifest.presets[0].id = "future-version-source".to_owned();
        manifest.features[0].source_effects[0] = PathEffect {
            output_path: path.to_owned(),
            kind: if imported {
                PathEffectKind::Replace
            } else {
                PathEffectKind::Include
            },
            input_path: Some(source_path.clone()),
        };
        let mut binding = release_binding("1.19.2");
        binding.post_baseline_version_sources.insert(
            path.to_owned(),
            VersionSourceSelection {
                source_path,
                source_sha256: "a".repeat(64),
                output_sha256: "b".repeat(64),
                imported_output_sha256: imported.then(|| "c".repeat(64)),
                required_feature: Some("touch_display".to_owned()),
            },
        );
        manifest.presets[0].release_baselines.push(binding);
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        manifest
    }

    #[test]
    fn version_source_selection_is_target_scoped_feature_gated_and_identity_bound() {
        for imported in [false, true] {
            let manifest = version_source_manifest(imported);
            manifest.validate().unwrap();
            assert_eq!(
                SourceProjectionManifest::from_json(&manifest.to_json().unwrap()).unwrap(),
                manifest
            );
            let identity = manifest.presets[0].identity.clone();
            let path = "src/main/java/example/VersionAdapter.java";
            for field in [
                "source_path",
                "source",
                "output",
                "imported",
                "feature",
                "path",
            ] {
                let mut changed = manifest.clone();
                let selections =
                    &mut changed.presets[0].release_baselines[0].post_baseline_version_sources;
                match field {
                    "source_path" => selections.get_mut(path).unwrap().source_path.push('x'),
                    "source" => selections.get_mut(path).unwrap().source_sha256 = "d".repeat(64),
                    "output" => selections.get_mut(path).unwrap().output_sha256 = "d".repeat(64),
                    "imported" => {
                        selections.get_mut(path).unwrap().imported_output_sha256 =
                            Some("d".repeat(64));
                    }
                    "feature" => {
                        selections.get_mut(path).unwrap().required_feature = Some("other".into());
                    }
                    "path" => {
                        let selection = selections.remove(path).unwrap();
                        selections.insert("src/main/java/example/Other.java".into(), selection);
                    }
                    _ => unreachable!(),
                }
                assert_ne!(
                    changed
                        .compute_preset_identity(&changed.presets[0])
                        .unwrap(),
                    identity,
                    "{field} is absent from the preset identity"
                );
                assert!(changed.validate().is_err(), "{field} drift was accepted");
            }
        }
    }

    #[test]
    fn version_source_rejects_disabled_feature_unsafe_input_and_conflicting_selection() {
        let path = "src/main/java/example/VersionAdapter.java";
        let mut manifest = version_source_manifest(true);
        manifest.presets[0].enabled_features.clear();
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("without enabled feature")
        );

        let mut manifest = version_source_manifest(true);
        manifest.presets[0].release_baselines[0]
            .post_baseline_version_sources
            .get_mut(path)
            .unwrap()
            .source_path =
            "platform/minecraft/mc-version/1.19.2/src/main/java/example/VersionAdapter.java"
                .to_owned();
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("exact authored target path")
        );
        manifest.presets[0].release_baselines[0]
            .post_baseline_version_sources
            .get_mut(path)
            .unwrap()
            .source_path = "platform/minecraft/version-sources/1.19.2/src/../escape.java".into();
        assert!(manifest.validate().is_err());

        let mut manifest = version_source_manifest(true);
        manifest.presets[0].release_baselines[0]
            .post_baseline_canonical_sources
            .insert(
                path.to_owned(),
                CanonicalSourceSelection {
                    source_sha256: "a".repeat(64),
                    output_sha256: "b".repeat(64),
                    imported_output_sha256: Some("c".repeat(64)),
                    required_feature: Some("touch_display".to_owned()),
                },
            );
        assert!(
            validate_post_baseline_version_sources(&manifest.presets[0].release_baselines[0])
                .unwrap_err()
                .to_string()
                .contains("conflicts with a canonical selection")
        );

        let mut manifest = version_source_manifest(false);
        manifest.presets[0].release_baselines[0]
            .post_baseline_version_sources
            .get_mut(path)
            .unwrap()
            .required_feature = None;
        assert!(manifest.validate().is_err());
        let mut manifest = version_source_manifest(true);
        manifest.targets.push(ProjectionTarget {
            id: "26.1.2".into(),
            template_key: "mc_26_1_2".into(),
            minecraft_version: "26.1.2".into(),
            loader: "neoforge".into(),
            java_major: 25,
            project_dir: "platform/minecraft/mc-version/26.1.2".into(),
        });
        manifest.features[0]
            .supported_targets
            .push("26.1.2".to_owned());
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("target-specific")
        );
    }

    #[test]
    fn published_release_preset_cannot_gain_version_sources() {
        let checked_in = SourceProjectionManifest::from_json(include_str!(
            "../../../../../tests/fixtures/source_projection/legacy-source-projection.json"
        ))
        .unwrap();
        let published = checked_in.preset("released-4.34.0").unwrap();
        assert_eq!(
            checked_in.compute_preset_identity(published).unwrap(),
            "blake3:c72d2eb42418abd568df22ed60a4c233cbd8a3a6c06eaf2448c94a25f84e02b6"
        );

        let mut manifest = version_source_manifest(true);
        manifest.presets[0].id = "released-4.34.0".to_owned();
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        assert!(manifest.validate().is_err());
    }
}
