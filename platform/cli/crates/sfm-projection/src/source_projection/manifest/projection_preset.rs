use super::FrozenSourceBinding;
use super::ReleaseBaselineBinding;
use facet::Facet;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct ProjectionPreset {
    /// A published ID is never edited in place; a changed definition needs a new ID.
    pub id: String,
    /// Optional release version rendered into each selected project's Gradle
    /// properties. Legacy presets omit it and retain their existing identity.
    #[facet(default)]
    pub release_mod_version: Option<String>,
    pub targets: Vec<String>,
    /// Disabled features are absent from this set.
    pub enabled_features: Vec<String>,
    /// Additional features enabled only for the named selected target.
    /// Empty legacy mappings retain their existing preset identity.
    #[facet(default)]
    pub target_features: BTreeMap<String, Vec<String>>,
    /// An empty list selects ordinary development sources. Pinned release or
    /// committed-development presets bind each target to an exact-path import.
    #[facet(default)]
    pub release_baselines: Vec<ReleaseBaselineBinding>,
    /// Exact authored Git commit used by an immutable, tag-independent release
    /// snapshot. Legacy presets omit both frozen fields.
    #[facet(default)]
    pub frozen_source_commit: Option<String>,
    /// One hash-bound, complete output inventory per selected target.
    #[facet(default)]
    pub frozen_sources: Vec<FrozenSourceBinding>,
    /// Pinned project-root fixtures for the canonical 1.19.2 development
    /// source. Release and imported-development presets use other inputs.
    #[facet(default)]
    pub canonical_project_fixture_provenance_sha256: Option<String>,
    /// Manifest-definition fingerprint, `blake3:<hex>`. Source/output hashes
    /// belong to the separate provenance manifest.
    pub identity: String,
}

impl ProjectionPreset {
    /// The exact feature set selected for one target, including global flags.
    #[must_use]
    pub fn effective_features(&self, target_id: &str) -> BTreeSet<&str> {
        self.enabled_features
            .iter()
            .chain(self.target_features.get(target_id).into_iter().flatten())
            .map(String::as_str)
            .collect()
    }

    /// Whether a feature is enabled for this target.
    #[must_use]
    pub fn feature_enabled_for(&self, target_id: &str, feature_id: &str) -> bool {
        self.enabled_features.iter().any(|id| id == feature_id)
            || self
                .target_features
                .get(target_id)
                .is_some_and(|features| features.iter().any(|id| id == feature_id))
    }

    /// Return the pinned release import for one target, or `None` for a
    /// development preset.
    #[must_use]
    pub fn release_baseline_for(&self, target_id: &str) -> Option<&ReleaseBaselineBinding> {
        self.release_baselines
            .iter()
            .find(|baseline| baseline.target_id == target_id)
    }

    #[must_use]
    pub fn frozen_source_for(&self, target_id: &str) -> Option<&FrozenSourceBinding> {
        self.frozen_sources
            .iter()
            .find(|binding| binding.target_id == target_id)
    }
}

#[cfg(test)]
mod tests {
    use super::super::PathEffect;
    use super::super::PathEffectKind;
    use super::super::ProjectionFeature;
    use super::super::ProjectionTarget;
    use super::super::SourceProjectionManifest;
    use super::super::test_fixtures::release_binding;
    use super::super::test_fixtures::sample;

    #[test]
    fn release_mod_version_is_optional_identity_bound_and_matches_preset_id() {
        let checked_in = SourceProjectionManifest::from_json(include_str!(
            "../../../../../tests/fixtures/source_projection/legacy-source-projection.json"
        ))
        .unwrap();
        let published = checked_in.preset("released-4.34.0").unwrap();
        assert_eq!(published.release_mod_version, None);
        assert_eq!(
            checked_in.compute_preset_identity(published).unwrap(),
            "blake3:c72d2eb42418abd568df22ed60a4c233cbd8a3a6c06eaf2448c94a25f84e02b6"
        );

        let mut manifest = sample();
        manifest.presets[0].id = "released-9.99.99-fixture".to_owned();
        manifest.presets[0].release_mod_version = Some("9.99.99-fixture".to_owned());
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        manifest.validate().unwrap();

        let mut changed = manifest.clone();
        changed.presets[0].release_mod_version = Some("9.99.98-fixture".to_owned());
        assert_ne!(
            manifest.presets[0].identity,
            changed
                .compute_preset_identity(&changed.presets[0])
                .unwrap()
        );
        changed.presets[0].identity = changed
            .compute_preset_identity(&changed.presets[0])
            .unwrap();
        assert!(
            changed
                .validate()
                .unwrap_err()
                .to_string()
                .contains("matching released-<version>")
        );
    }

    #[test]
    fn target_features_are_scoped_validated_and_bind_feature_definitions() {
        let mut manifest = sample();
        manifest.targets.push(ProjectionTarget {
            id: "26.1.2".into(),
            template_key: "mc_26_1_2".into(),
            minecraft_version: "26.1.2".into(),
            loader: "neoforge".into(),
            java_major: 25,
            project_dir: "platform/minecraft/mc-version/26.1.2".into(),
        });
        manifest.presets[0].targets.push("26.1.2".into());
        manifest.presets[0].enabled_features.clear();
        manifest.presets[0]
            .target_features
            .insert("1.19.2".into(), vec!["touch_display".into()]);
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        manifest.validate().unwrap();
        assert!(manifest.presets[0].feature_enabled_for("1.19.2", "touch_display"));
        assert!(!manifest.presets[0].feature_enabled_for("26.1.2", "touch_display"));
        let pinned = manifest.presets[0].identity.clone();

        let mut changed = manifest.clone();
        changed.features[0].source_effects[0].output_path =
            "src/main/java/ca/teamdman/sfm/Other.java".into();
        assert_ne!(
            changed
                .compute_preset_identity(&changed.presets[0])
                .unwrap(),
            pinned
        );
        assert!(changed.validate().is_err());

        let mut changed = manifest.clone();
        changed.presets[0].target_features.remove("1.19.2");
        assert_ne!(
            changed
                .compute_preset_identity(&changed.presets[0])
                .unwrap(),
            pinned
        );

        assert_invalid_target_feature_combinations(&manifest);
    }

    fn assert_invalid_target_feature_combinations(manifest: &SourceProjectionManifest) {
        for (target, feature, message) in [
            ("missing", "touch_display", "unselected"),
            ("26.1.2", "touch_display", "unsupported"),
            ("1.19.2", "missing", "unknown ID"),
        ] {
            let mut invalid = manifest.clone();
            invalid.presets[0]
                .target_features
                .insert(target.into(), vec![feature.into()]);
            assert!(
                invalid
                    .validate()
                    .unwrap_err()
                    .to_string()
                    .contains(message)
            );
        }

        let mut invalid = manifest.clone();
        invalid.presets[0]
            .enabled_features
            .push("touch_display".into());
        assert!(
            invalid
                .validate()
                .unwrap_err()
                .to_string()
                .contains("both globally")
        );

        let mut invalid = manifest.clone();
        let mut second = invalid.features[0].clone();
        second.id = "other".into();
        invalid.features.push(second);
        invalid.presets[0]
            .target_features
            .get_mut("1.19.2")
            .unwrap()
            .push("other".into());
        assert!(
            invalid
                .validate()
                .unwrap_err()
                .to_string()
                .contains("conflicting")
        );

        let mut invalid = manifest.clone();
        invalid.features.push(ProjectionFeature {
            id: "dependent".into(),
            supported_targets: vec!["26.1.2".into()],
            requires: vec!["touch_display".into()],
            source_effects: vec![],
            resource_effects: vec![],
            dependency_effects: vec![],
        });
        invalid.presets[0]
            .target_features
            .insert("26.1.2".into(), vec!["dependent".into()]);
        assert!(
            invalid
                .validate()
                .unwrap_err()
                .to_string()
                .contains("without required")
        );
    }

    #[test]
    fn canonical_fixture_hash_is_bound_and_rejected_on_release_presets() {
        let mut manifest = sample();
        let old_identity = manifest.presets[0].identity.clone();
        manifest.presets[0].canonical_project_fixture_provenance_sha256 = Some("c".repeat(64));
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        assert_ne!(manifest.presets[0].identity, old_identity);
        manifest.validate().unwrap();
        let json = manifest.to_json().unwrap();
        assert_eq!(
            SourceProjectionManifest::from_json(&json).unwrap(),
            manifest
        );

        manifest.presets[0].canonical_project_fixture_provenance_sha256 = Some("short".into());
        assert!(manifest.validate().is_err());

        manifest.presets[0].canonical_project_fixture_provenance_sha256 = Some("c".repeat(64));
        manifest.presets[0]
            .release_baselines
            .push(release_binding("1.19.2"));
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("canonical project fixtures require")
        );
    }

    #[test]
    fn detects_mutated_published_preset() {
        let mut manifest = sample();
        manifest.features[0].resource_effects.push(PathEffect {
            output_path: "src/main/resources/assets/sfm/textures/block/touch_display.png".into(),
            kind: PathEffectKind::Include,
            input_path: Some(
                "platform/minecraft/src/main/resources/assets/sfm/textures/block/touch_display.png"
                    .into(),
            ),
        });
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("identity mismatch")
        );
    }

    #[test]
    fn preset_identity_is_independent_of_declaration_order() {
        let mut manifest = sample();
        manifest.features.push(ProjectionFeature {
            id: "packet".into(),
            supported_targets: vec!["1.19.2".into()],
            requires: vec![],
            source_effects: vec![],
            resource_effects: vec![],
            dependency_effects: vec![],
        });
        manifest.presets[0].enabled_features.push("packet".into());
        let expected = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        manifest.features.reverse();
        manifest.presets[0].enabled_features.reverse();
        assert_eq!(
            expected,
            manifest
                .compute_preset_identity(&manifest.presets[0])
                .unwrap()
        );
    }

    #[test]
    fn preset_identity_distinguishes_feature_set_boundaries() {
        let mut manifest = sample();
        manifest.features[0].supported_targets = vec!["a".into()];
        manifest.features[0].requires = vec!["b".into()];
        let first = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        manifest.features[0].supported_targets = vec!["a".into(), "b".into()];
        manifest.features[0].requires.clear();
        let second = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        assert_ne!(first, second);
    }
}
