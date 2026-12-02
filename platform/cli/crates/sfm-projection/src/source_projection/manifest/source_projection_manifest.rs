use super::PathEffectKind;
use super::ProjectionFeature;
use super::ProjectionPreset;
use super::ProjectionTarget;
use super::SCHEMA_VERSION;
use super::frozen_source_binding::validate_frozen_sources;
use super::path_effect::validate_effect;
use super::preset_hash::hash_part;
use super::projection_feature::hash_feature_definition;
use super::release_baseline_binding::hash_release_baselines;
use super::release_baseline_binding::validate_release_baselines;
use super::released_preset_id;
use super::validate_manifest_path::validate_path;
use super::validate_manifest_values::unique_known_ids;
use super::validate_manifest_values::validate_id;
use super::validate_manifest_values::validate_lower_hex;
use super::validate_manifest_values::validate_template_key;
use blake3::Hasher;
use eyre::Result;
use eyre::WrapErr as _;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet_json::from_str;
use facet_json::to_string_pretty;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct SourceProjectionManifest {
    pub schema_version: u32,
    pub targets: Vec<ProjectionTarget>,
    pub features: Vec<ProjectionFeature>,
    pub presets: Vec<ProjectionPreset>,
}

impl SourceProjectionManifest {
    /// Parse and validate a repository-owned projection manifest.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid JSON or any invalid target, feature or
    /// preset declaration.
    pub fn from_json(input: &str) -> Result<Self> {
        let manifest: Self =
            from_str(input).wrap_err("could not parse source-projection manifest")?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Serialize a validated manifest with a terminal newline.
    ///
    /// # Errors
    ///
    /// Returns an error if validation or JSON serialization fails.
    pub fn to_json(&self) -> Result<String> {
        self.validate()?;
        let mut json =
            to_string_pretty(self).wrap_err("could not serialize source-projection manifest")?;
        json.push('\n');
        Ok(json)
    }

    /// Check all manifest-local IDs, paths, prerequisites and preset identities.
    ///
    /// # Errors
    ///
    /// Returns an error for an unsupported schema or inconsistent declaration.
    /// Input-file existence and dependency-component existence are checked by
    /// the later projection step against its repository and lockfile inputs.
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != SCHEMA_VERSION {
            bail!(
                "source projection schema is {}, expected {SCHEMA_VERSION}",
                self.schema_version
            );
        }

        let target_ids = self.validate_targets()?;

        let feature_ids = self.validate_features(&target_ids)?;

        let mut preset_ids = BTreeSet::new();
        for preset in &self.presets {
            validate_id(&preset.id, "preset")?;
            if let Some(version) = &preset.release_mod_version {
                ensure!(
                    preset.id == released_preset_id(version)?,
                    "release mod version requires a matching released-<version> preset ID without a development suffix"
                );
            }
            if !preset_ids.insert(preset.id.as_str()) {
                bail!("duplicate preset ID `{}`", preset.id);
            }
            if preset.targets.is_empty() {
                bail!("preset `{}` selects no targets", preset.id);
            }
            unique_known_ids(
                &preset.targets,
                &target_ids,
                &format!("preset `{}` target", preset.id),
            )?;
            unique_known_ids(
                &preset.enabled_features,
                &feature_ids,
                &format!("preset `{}` feature", preset.id),
            )?;
            for (target_id, features) in &preset.target_features {
                ensure!(
                    preset.targets.contains(target_id),
                    "preset `{}` scopes features to unselected target `{target_id}`",
                    preset.id
                );
                ensure!(
                    !features.is_empty(),
                    "preset `{}` has an empty target feature set for `{target_id}`",
                    preset.id
                );
                unique_known_ids(
                    features,
                    &feature_ids,
                    &format!("preset `{}` target `{target_id}` feature", preset.id),
                )?;
                for feature in features {
                    ensure!(
                        !preset.enabled_features.contains(feature),
                        "preset `{}` enables feature `{feature}` both globally and for `{target_id}`",
                        preset.id
                    );
                }
            }
            validate_release_baselines(preset)?;
            validate_frozen_sources(preset)?;
            self.validate_preset_source_features(preset)?;
            if let Some(digest) = &preset.canonical_project_fixture_provenance_sha256 {
                if !preset.release_baselines.is_empty()
                    || !preset.frozen_sources.is_empty()
                    || preset.targets.len() != 1
                    || preset.targets[0] != "1.19.2"
                {
                    bail!(
                        "canonical project fixtures require a standalone 1.19.2 development preset"
                    );
                }
                validate_lower_hex(digest, 64, "canonical project fixture provenance SHA-256")?;
            }

            self.validate_preset_feature_effects(preset)?;

            let expected = self.compute_preset_identity(preset)?;
            if preset.identity != expected {
                bail!(
                    "preset `{}` identity mismatch: declared `{}`, expected `{expected}`; publish changed definitions under a new preset ID",
                    preset.id,
                    preset.identity
                );
            }
        }
        Ok(())
    }

    fn validate_preset_source_features(&self, preset: &ProjectionPreset) -> Result<()> {
        for baseline in &preset.release_baselines {
            for (path, selected) in &baseline.post_baseline_canonical_sources {
                if let Some(feature_id) = &selected.required_feature {
                    ensure!(
                        preset.feature_enabled_for(&baseline.target_id, feature_id),
                        "preset `{}` selects changed canonical source `{path}` without enabled feature `{feature_id}`",
                        preset.id
                    );
                    let feature = self.feature(feature_id)?;
                    ensure!(
                        feature.supported_targets.contains(&baseline.target_id)
                            && feature.source_effects.iter().any(|effect| {
                                effect.output_path == *path
                                    && effect.kind == PathEffectKind::Template
                            }),
                        "preset `{}` feature `{feature_id}` does not template `{path}` for target `{}`",
                        preset.id,
                        baseline.target_id
                    );
                }
            }
            for (path, selected) in &baseline.post_baseline_version_sources {
                if let Some(feature_id) = &selected.required_feature {
                    ensure!(
                        preset.feature_enabled_for(&baseline.target_id, feature_id),
                        "preset `{}` selects version source `{path}` without enabled feature `{feature_id}`",
                        preset.id
                    );
                    let feature = self.feature(feature_id)?;
                    let expected_kind = if selected.imported_output_sha256.is_some() {
                        PathEffectKind::Replace
                    } else {
                        PathEffectKind::Include
                    };
                    ensure!(
                        feature.supported_targets.len() == 1
                            && feature.supported_targets[0] == baseline.target_id
                            && feature.source_effects.iter().any(|effect| {
                                effect.output_path == *path
                                    && effect.kind == expected_kind
                                    && effect.input_path.as_deref()
                                        == Some(selected.source_path.as_str())
                            }),
                        "preset `{}` feature `{feature_id}` must be target-specific and select version source `{path}` for target `{}`",
                        preset.id,
                        baseline.target_id
                    );
                }
            }
        }
        Ok(())
    }

    fn validate_preset_feature_effects(&self, preset: &ProjectionPreset) -> Result<()> {
        for target in &preset.targets {
            let active = preset.effective_features(target);
            let mut path_owners: BTreeMap<String, (&str, PathEffectKind)> = BTreeMap::new();
            for feature_id in &active {
                let feature = self.feature(feature_id)?;
                if !feature.supported_targets.contains(target) {
                    bail!(
                        "preset `{}` enables feature `{feature_id}` on unsupported target `{target}`",
                        preset.id
                    );
                }
                for required in &feature.requires {
                    if !active.contains(required.as_str()) {
                        bail!(
                            "preset `{}` enables feature `{feature_id}` without required feature `{required}`",
                            preset.id
                        );
                    }
                }
                for effect in feature
                    .source_effects
                    .iter()
                    .chain(&feature.resource_effects)
                {
                    let path = effect.output_path.to_ascii_lowercase();
                    if let Some((owner, previous_kind)) = path_owners.get(&path) {
                        // Several flags may gate different regions of one template.
                        if *previous_kind != PathEffectKind::Template
                            || effect.kind != PathEffectKind::Template
                        {
                            bail!(
                                "preset `{}` has conflicting effects on `{}` from features `{owner}` and `{feature_id}`",
                                preset.id,
                                effect.output_path
                            );
                        }
                    } else {
                        path_owners.insert(path, (*feature_id, effect.kind));
                    }
                }
            }
        }
        Ok(())
    }

    fn validate_targets(&self) -> Result<BTreeSet<&str>> {
        let mut target_ids = BTreeSet::new();
        let mut target_template_keys = BTreeSet::new();
        let mut project_dirs = BTreeSet::new();
        for target in &self.targets {
            validate_id(&target.id, "target")?;
            validate_template_key(&target.template_key, "target template key")?;
            validate_id(&target.minecraft_version, "Minecraft version")?;
            validate_id(&target.loader, "loader")?;
            if target.java_major == 0 {
                bail!("target `{}` has Java major 0", target.id);
            }
            validate_path(&target.project_dir, "target project directory")?;
            if !target
                .project_dir
                .starts_with("platform/minecraft/mc-version/")
            {
                bail!(
                    "target `{}` project directory must be under platform/minecraft/mc-version/",
                    target.id
                );
            }
            if !target_ids.insert(target.id.as_str()) {
                bail!("duplicate target ID `{}`", target.id);
            }
            if !target_template_keys.insert(target.template_key.as_str()) {
                bail!("duplicate target template key `{}`", target.template_key);
            }
            if !project_dirs.insert(target.project_dir.to_ascii_lowercase()) {
                bail!(
                    "duplicate target project directory `{}`",
                    target.project_dir
                );
            }
        }
        Ok(target_ids)
    }

    fn validate_features(&self, target_ids: &BTreeSet<&str>) -> Result<BTreeSet<&str>> {
        let mut feature_ids = BTreeSet::new();
        for feature in &self.features {
            validate_template_key(&feature.id, "feature")?;
            if !feature_ids.insert(feature.id.as_str()) {
                bail!("duplicate feature ID `{}`", feature.id);
            }
        }
        for feature in &self.features {
            if feature.supported_targets.is_empty() {
                bail!("feature `{}` supports no targets", feature.id);
            }
            unique_known_ids(
                &feature.supported_targets,
                target_ids,
                &format!("feature `{}` supported target", feature.id),
            )?;
            unique_known_ids(
                &feature.requires,
                &feature_ids,
                &format!("feature `{}` requirement", feature.id),
            )?;
            if feature
                .requires
                .iter()
                .any(|required| required == &feature.id)
            {
                bail!("feature `{}` requires itself", feature.id);
            }

            let mut output_paths = BTreeSet::new();
            for effect in feature
                .source_effects
                .iter()
                .chain(&feature.resource_effects)
            {
                validate_effect(effect, &feature.id)?;
                if !output_paths.insert(effect.output_path.to_ascii_lowercase()) {
                    bail!(
                        "feature `{}` declares output path `{}` more than once",
                        feature.id,
                        effect.output_path
                    );
                }
            }
            let mut components = BTreeSet::new();
            for effect in &feature.dependency_effects {
                validate_id(&effect.dependency_id, "dependency")?;
                validate_id(&effect.component_id, "dependency component")?;
                if !components.insert((&effect.dependency_id, &effect.component_id)) {
                    bail!(
                        "feature `{}` declares dependency component `{}/{}` more than once",
                        feature.id,
                        effect.dependency_id,
                        effect.component_id
                    );
                }
            }
        }
        Ok(feature_ids)
    }

    /// Return the target with this stable matrix ID.
    ///
    /// # Errors
    ///
    /// Returns an error if the target ID is unknown.
    pub fn target(&self, id: &str) -> Result<&ProjectionTarget> {
        self.targets
            .iter()
            .find(|target| target.id == id)
            .ok_or_else(|| eyre!("unknown source-projection target `{id}`"))
    }

    /// Return the feature with this stable flag ID.
    ///
    /// # Errors
    ///
    /// Returns an error if the feature ID is unknown.
    pub fn feature(&self, id: &str) -> Result<&ProjectionFeature> {
        self.features
            .iter()
            .find(|feature| feature.id == id)
            .ok_or_else(|| eyre!("unknown source-projection feature `{id}`"))
    }

    /// Return the preset with this stable identity ID.
    ///
    /// # Errors
    ///
    /// Returns an error if the preset ID is unknown.
    pub fn preset(&self, id: &str) -> Result<&ProjectionPreset> {
        self.presets
            .iter()
            .find(|preset| preset.id == id)
            .ok_or_else(|| eyre!("unknown source-projection preset `{id}`"))
    }

    /// Hash the *definition* of a preset, including selected target and feature
    /// effects. The projection manifest separately hashes actual file contents.
    ///
    /// # Errors
    ///
    /// Returns an error if the preset names a target or feature missing from
    /// this manifest.
    pub fn compute_preset_identity(&self, preset: &ProjectionPreset) -> Result<String> {
        let mut hasher = Hasher::new();
        hash_part(&mut hasher, "sfm:source-projection-preset@1");
        hash_part(&mut hasher, &preset.id);
        if let Some(version) = &preset.release_mod_version {
            hash_part(&mut hasher, "release_mod_version");
            hash_part(&mut hasher, version);
        }
        let mut target_ids = preset.targets.iter().collect::<Vec<_>>();
        target_ids.sort();
        hash_part(&mut hasher, "targets");
        hash_part(&mut hasher, &target_ids.len().to_string());
        for id in target_ids {
            let target = self.target(id)?;
            hash_part(&mut hasher, "target");
            hash_part(&mut hasher, &target.id);
            hash_part(&mut hasher, &target.template_key);
            hash_part(&mut hasher, &target.minecraft_version);
            hash_part(&mut hasher, &target.loader);
            hash_part(&mut hasher, &target.java_major.to_string());
            hash_part(&mut hasher, &target.project_dir);
        }
        let mut feature_ids = preset.enabled_features.iter().collect::<Vec<_>>();
        feature_ids.sort();
        hash_part(&mut hasher, "features");
        hash_part(&mut hasher, &feature_ids.len().to_string());
        for id in feature_ids {
            hash_feature_definition(&mut hasher, self.feature(id)?);
        }
        if !preset.target_features.is_empty() {
            hash_part(&mut hasher, "target_features");
            hash_part(&mut hasher, &preset.target_features.len().to_string());
            let mut newly_selected = BTreeSet::new();
            for (target_id, ids) in &preset.target_features {
                hash_part(&mut hasher, target_id);
                let mut sorted = ids.iter().collect::<Vec<_>>();
                sorted.sort();
                hash_part(&mut hasher, &sorted.len().to_string());
                for id in sorted {
                    hash_part(&mut hasher, id);
                    if !preset.enabled_features.contains(id) {
                        newly_selected.insert(id.as_str());
                    }
                }
            }
            hash_part(&mut hasher, "target_feature_definitions");
            hash_part(&mut hasher, &newly_selected.len().to_string());
            for id in newly_selected {
                hash_feature_definition(&mut hasher, self.feature(id)?);
            }
        }
        if let Some(digest) = &preset.canonical_project_fixture_provenance_sha256 {
            hash_part(&mut hasher, "canonical_project_fixtures");
            hash_part(&mut hasher, digest);
        }
        hash_release_baselines(&mut hasher, preset);
        if let Some(commit) = &preset.frozen_source_commit {
            hash_part(&mut hasher, "frozen_source_commit");
            hash_part(&mut hasher, commit);
            let mut bindings = preset.frozen_sources.iter().collect::<Vec<_>>();
            bindings.sort_by_key(|binding| &binding.target_id);
            hash_part(&mut hasher, &bindings.len().to_string());
            for binding in bindings {
                hash_part(&mut hasher, &binding.target_id);
                hash_part(&mut hasher, &binding.inventory_path);
                hash_part(&mut hasher, &binding.inventory_sha256);
            }
        }
        Ok(format!("blake3:{}", hasher.finalize().to_hex()))
    }
}

#[cfg(test)]
mod tests {
    use super::super::ProjectionTarget;
    use super::super::SourceProjectionManifest;
    use super::super::test_fixtures::sample;

    #[test]
    fn accepts_well_formed_manifest() {
        sample().validate().unwrap();
    }

    #[test]
    fn facet_json_roundtrip_preserves_manifest() {
        let original = sample();
        let json = original.to_json().unwrap();
        assert!(json.ends_with('\n'));
        assert_eq!(
            SourceProjectionManifest::from_json(&json).unwrap(),
            original
        );
    }

    #[test]
    fn rejects_unknown_and_unsupported_ids() {
        let mut manifest = sample();
        manifest.presets[0].enabled_features.push("unknown".into());
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("unknown ID")
        );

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
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("unsupported target")
        );
    }

    #[test]
    fn rejects_duplicate_or_unsafe_paths() {
        let mut manifest = sample();
        manifest.features[0].source_effects[0].output_path = "src/../escape.java".into();
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("portable")
        );

        let mut manifest = sample();
        let mut duplicate = manifest.features[0].source_effects[0].clone();
        duplicate.output_path = duplicate.output_path.to_ascii_lowercase();
        manifest.features[0].resource_effects.push(duplicate);
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("more than once")
        );

        let mut manifest = sample();
        manifest.features[0].source_effects[0].output_path = "src/main/java/CON.java".into();
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("portable")
        );
    }
}
