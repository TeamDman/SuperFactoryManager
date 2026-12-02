use super::BaselineKind;
use super::CanonicalSourceSelection;
use super::PostBaselineResource;
use super::ProjectionPreset;
use super::ReleaseProjectFixtures;
use super::VersionSourceSelection;
use super::canonical_source_selection::hash_post_baseline_canonical_sources;
use super::post_baseline_resource::validate_post_baseline_resources;
use super::preset_hash::hash_part;
use super::release_project_fixtures::validate_release_project_fixtures;
use super::validate_development_binding::validate_development_binding;
use super::validate_manifest_path::validate_path;
use super::validate_manifest_values::validate_lower_hex;
use super::version_source_selection::hash_post_baseline_version_sources;
use super::version_source_selection::validate_post_baseline_version_sources;
use blake3::Hasher;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

/// Immutable pointer to the exact path mask and divergent/tag-only overlay
/// imported from one release tag. The referenced manifest carries the
/// path-to-blob evidence; it is checked by SHA-256 before projection.
#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct ReleaseBaselineBinding {
    pub target_id: String,
    /// Exact target commit. For release tags this is the resolved tag commit;
    /// for a development import it is the pinned version-branch HEAD.
    pub tag_commit: String,
    /// Repository-relative pinned import manifest.
    pub import_manifest: String,
    pub import_manifest_sha256: String,
    /// Existing release bindings omit this field and retain their old identity.
    #[facet(default)]
    pub kind: BaselineKind,
    /// In development imports only, let historically equal source paths use
    /// the current primary tree after verifying the pinned comparison. Existing
    /// imports and all release-tag presets retain pinned ownership by default.
    #[facet(default)]
    pub follow_primary_unchanged: bool,
    /// The committed primary-source snapshot compared with a development HEAD.
    #[facet(default)]
    pub canonical_commit: Option<String>,
    /// Hash of the separately pinned Gradle-input provenance document.
    #[facet(default)]
    pub gradle_provenance_sha256: Option<String>,
    /// Hash of the exact project-root examples and test fixtures import.
    /// Release-tag presets do not import these development-only test inputs.
    #[facet(default)]
    pub project_fixture_provenance_sha256: Option<String>,
    /// Candidate-only project-root examples from the exact release-tag tree.
    /// The published 4.34.0 preset remains fixture-free.
    #[facet(default)]
    pub release_project_fixtures: Option<ReleaseProjectFixtures>,
    /// Exact canonical test-source bytes allowed to replace pinned development
    /// outputs after the baseline has been verified. Keys are `src/test/java/...`
    /// project paths; values are bare SHA-256 digests of authored input bytes.
    #[facet(default)]
    pub post_baseline_test_sources: BTreeMap<String, String>,
    /// Exact development-only Gradle inputs allowed to replace verified
    /// imports. Keys are `gradle/... .gradle` project paths; values are bare
    /// SHA-256 digests of files in `development-overlays/<target_id>/`.
    #[facet(default)]
    pub post_baseline_gradle_sources: BTreeMap<String, String>,
    /// Reviewed main Java files selected from the primary source tree after
    /// verifying the pinned development head or release tag. Release-tag
    /// selections require an enabled feature and both output hashes.
    #[facet(default)]
    pub post_baseline_canonical_sources: BTreeMap<String, CanonicalSourceSelection>,
    /// Reviewed Java selected from an authored, target-specific source tree
    /// after verifying a pinned import. Empty legacy mappings retain their
    /// published preset identities.
    #[facet(default)]
    pub post_baseline_version_sources: BTreeMap<String, VersionSourceSelection>,
    /// Release-only resources absent from the pinned tag source tree but
    /// present in the published JAR. Paths are generated `src/main/resources/`
    /// outputs; each declared input is copied only after a SHA-256 check.
    #[facet(default)]
    pub post_baseline_resources: BTreeMap<String, PostBaselineResource>,
}

pub(super) fn hash_release_baselines(hasher: &mut Hasher, preset: &ProjectionPreset) {
    if !preset.release_baselines.is_empty() {
        let mut baselines = preset.release_baselines.iter().collect::<Vec<_>>();
        baselines.sort_by_key(|baseline| &baseline.target_id);
        hash_part(hasher, "release_baselines");
        hash_part(hasher, &baselines.len().to_string());
        for baseline in baselines {
            hash_part(hasher, &baseline.target_id);
            hash_part(hasher, &baseline.tag_commit);
            hash_part(hasher, &baseline.import_manifest);
            hash_part(hasher, &baseline.import_manifest_sha256);
            if !baseline.post_baseline_resources.is_empty() {
                hash_part(hasher, "post_baseline_resources");
                hash_part(hasher, &baseline.post_baseline_resources.len().to_string());
                for (output_path, resource) in &baseline.post_baseline_resources {
                    hash_part(hasher, output_path);
                    hash_part(hasher, &resource.source_path);
                    hash_part(hasher, &resource.sha256);
                }
            }
            if baseline.kind == BaselineKind::DevelopmentHead {
                hash_part(hasher, "development_head");
                if baseline.follow_primary_unchanged {
                    hash_part(hasher, "follow_primary_unchanged");
                }
                hash_part(
                    hasher,
                    baseline.canonical_commit.as_deref().unwrap_or_default(),
                );
                hash_part(
                    hasher,
                    baseline
                        .gradle_provenance_sha256
                        .as_deref()
                        .unwrap_or_default(),
                );
                hash_part(
                    hasher,
                    baseline
                        .project_fixture_provenance_sha256
                        .as_deref()
                        .unwrap_or_default(),
                );
                if !baseline.post_baseline_test_sources.is_empty() {
                    hash_part(hasher, "post_baseline_test_sources");
                    hash_part(
                        hasher,
                        &baseline.post_baseline_test_sources.len().to_string(),
                    );
                    for (path, digest) in &baseline.post_baseline_test_sources {
                        hash_part(hasher, path);
                        hash_part(hasher, digest);
                    }
                }
                if !baseline.post_baseline_gradle_sources.is_empty() {
                    hash_part(hasher, "post_baseline_gradle_sources");
                    hash_part(
                        hasher,
                        &baseline.post_baseline_gradle_sources.len().to_string(),
                    );
                    for (path, digest) in &baseline.post_baseline_gradle_sources {
                        hash_part(hasher, path);
                        hash_part(hasher, digest);
                    }
                }
            }
            if let Some(fixtures) = &baseline.release_project_fixtures {
                hash_part(hasher, "release_project_fixtures");
                hash_part(hasher, &fixtures.examples_tree_oid);
                hash_part(hasher, &fixtures.file_count.to_string());
            }
            hash_post_baseline_canonical_sources(hasher, baseline);
            hash_post_baseline_version_sources(hasher, baseline);
        }
    }
}

pub(super) fn validate_release_baselines(preset: &ProjectionPreset) -> Result<()> {
    if preset.release_baselines.is_empty() {
        return Ok(());
    }
    let mut seen_targets = BTreeSet::new();
    let mut seen_manifests = BTreeSet::new();
    for baseline in &preset.release_baselines {
        if !preset.targets.contains(&baseline.target_id) {
            bail!(
                "preset `{}` binds release baseline for unselected target `{}`",
                preset.id,
                baseline.target_id
            );
        }
        if !seen_targets.insert(baseline.target_id.as_str()) {
            bail!(
                "preset `{}` repeats release baseline target `{}`",
                preset.id,
                baseline.target_id
            );
        }
        validate_lower_hex(&baseline.tag_commit, 40, "release tag commit")?;
        validate_path(&baseline.import_manifest, "pinned import manifest")?;
        match baseline.kind {
            BaselineKind::ReleaseTag => {
                if !baseline
                    .import_manifest
                    .starts_with("platform/minecraft/release-baselines/")
                {
                    bail!(
                        "release import manifest `{}` must be under platform/minecraft/release-baselines/",
                        baseline.import_manifest
                    );
                }
                if baseline.canonical_commit.is_some()
                    || baseline.gradle_provenance_sha256.is_some()
                    || baseline.project_fixture_provenance_sha256.is_some()
                    || !baseline.post_baseline_test_sources.is_empty()
                    || !baseline.post_baseline_gradle_sources.is_empty()
                    || baseline.follow_primary_unchanged
                {
                    bail!("release import cannot declare development-head identities");
                }
                ensure!(
                    baseline
                        .post_baseline_canonical_sources
                        .values()
                        .all(|selected| {
                            selected.imported_output_sha256.is_some()
                                && selected.required_feature.is_some()
                        }),
                    "release-tag canonical changes require reviewed imported output and feature gate"
                );
                ensure!(
                    preset.id != "released-4.34.0"
                        || (baseline.post_baseline_canonical_sources.is_empty()
                            && baseline.post_baseline_version_sources.is_empty()
                            && baseline.release_project_fixtures.is_none()),
                    "published released-4.34.0 cannot gain source overrides or project fixtures"
                );
                validate_release_project_fixtures(baseline.release_project_fixtures.as_ref())?;
                validate_post_baseline_resources(baseline)?;
            }
            BaselineKind::DevelopmentHead => {
                ensure!(
                    baseline.post_baseline_resources.is_empty()
                        && baseline.release_project_fixtures.is_none(),
                    "development import cannot declare release-only inputs"
                );
                validate_development_binding(baseline)?;
            }
        }
        if !seen_manifests.insert(baseline.import_manifest.to_ascii_lowercase()) {
            bail!(
                "preset `{}` repeats release import manifest `{}`",
                preset.id,
                baseline.import_manifest
            );
        }
        validate_lower_hex(
            &baseline.import_manifest_sha256,
            64,
            "release import manifest SHA-256",
        )?;
        validate_post_baseline_version_sources(baseline)?;
    }
    if seen_targets.len() != preset.targets.len() {
        bail!(
            "preset `{}` must bind a release baseline for every selected target",
            preset.id
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::ProjectionTarget;
    use super::super::SourceProjectionManifest;
    use super::super::test_fixtures::release_binding;
    use super::super::test_fixtures::sample;

    #[test]
    fn release_binding_roundtrips_and_is_in_preset_identity() {
        let mut manifest = sample();
        let development_identity = manifest.presets[0].identity.clone();
        manifest.presets[0]
            .release_baselines
            .push(release_binding("1.19.2"));
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        assert_ne!(development_identity, manifest.presets[0].identity);
        assert_eq!(
            manifest.presets[0]
                .release_baseline_for("1.19.2")
                .unwrap()
                .tag_commit,
            "a".repeat(40)
        );
        let json = manifest.to_json().unwrap();
        assert_eq!(
            SourceProjectionManifest::from_json(&json).unwrap(),
            manifest
        );

        manifest.presets[0].release_baselines[0].import_manifest_sha256 = "c".repeat(64);
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("identity mismatch")
        );
    }

    #[test]
    fn release_binding_requires_each_selected_target_and_valid_digests() {
        let mut manifest = sample();
        manifest.presets[0]
            .release_baselines
            .push(release_binding("1.19.2"));
        manifest.targets.push(ProjectionTarget {
            id: "26.1.2".into(),
            template_key: "mc_26_1_2".into(),
            minecraft_version: "26.1.2".into(),
            loader: "neoforge".into(),
            java_major: 25,
            project_dir: "platform/minecraft/mc-version/26.1.2".into(),
        });
        manifest.presets[0].targets.push("26.1.2".into());
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("every selected target")
        );

        let mut manifest = sample();
        let mut binding = release_binding("1.19.2");
        binding.import_manifest_sha256 = "not-a-hash".into();
        manifest.presets[0].release_baselines.push(binding);
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("SHA-256")
        );
    }
}
