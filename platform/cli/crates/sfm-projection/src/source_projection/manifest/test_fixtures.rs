use super::BaselineKind;
use super::PathEffect;
use super::PathEffectKind;
use super::ProjectionFeature;
use super::ProjectionPreset;
use super::ProjectionTarget;
use super::ReleaseBaselineBinding;
use super::SCHEMA_VERSION;
use super::SourceProjectionManifest;
use std::collections::BTreeMap;

pub(super) fn sample() -> SourceProjectionManifest {
    let mut manifest = SourceProjectionManifest {
        schema_version: SCHEMA_VERSION,
        targets: vec![ProjectionTarget {
            id: "1.19.2".into(),
            template_key: "mc_1_19_2".into(),
            minecraft_version: "1.19.2".into(),
            loader: "forge".into(),
            java_major: 17,
            project_dir: "platform/minecraft/mc-version/1.19.2".into(),
        }],
        features: vec![ProjectionFeature {
            id: "touch_display".into(),
            supported_targets: vec!["1.19.2".into()],
            requires: vec![],
            source_effects: vec![PathEffect {
                output_path: "src/main/java/ca/teamdman/sfm/TouchDisplay.java".into(),
                kind: PathEffectKind::Include,
                input_path: Some(
                    "platform/minecraft/src/main/java/ca/teamdman/sfm/TouchDisplay.java".into(),
                ),
            }],
            resource_effects: vec![],
            dependency_effects: vec![],
        }],
        presets: vec![ProjectionPreset {
            id: "current-development".into(),
            release_mod_version: None,
            targets: vec!["1.19.2".into()],
            enabled_features: vec!["touch_display".into()],
            target_features: BTreeMap::new(),
            release_baselines: vec![],
            frozen_source_commit: None,
            frozen_sources: vec![],
            canonical_project_fixture_provenance_sha256: None,
            identity: String::new(),
        }],
    };
    manifest.presets[0].identity = manifest
        .compute_preset_identity(&manifest.presets[0])
        .unwrap();
    manifest
}

pub(super) fn release_binding(target_id: &str) -> ReleaseBaselineBinding {
    ReleaseBaselineBinding {
        target_id: target_id.into(),
        tag_commit: "a".repeat(40),
        import_manifest: format!(
            "platform/minecraft/release-baselines/released-4.34.0/{target_id}/import.json"
        ),
        import_manifest_sha256: "b".repeat(64),
        kind: BaselineKind::ReleaseTag,
        follow_primary_unchanged: false,
        canonical_commit: None,
        gradle_provenance_sha256: None,
        project_fixture_provenance_sha256: None,
        release_project_fixtures: None,
        post_baseline_test_sources: BTreeMap::new(),
        post_baseline_gradle_sources: BTreeMap::new(),
        post_baseline_canonical_sources: BTreeMap::new(),
        post_baseline_version_sources: BTreeMap::new(),
        post_baseline_resources: BTreeMap::new(),
    }
}
