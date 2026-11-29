//! Typed declarations for source-projection targets, features and presets.
//!
//! The manifest describes *possible* file and dependency effects. A later
//! projection step checks the actual source files and records their hashes in
//! a per-output provenance manifest. Neither an effect declaration nor a
//! preset identity by itself proves that a generated JAR matches a release.

use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct SourceProjectionManifest {
    pub schema_version: u32,
    pub targets: Vec<ProjectionTarget>,
    pub features: Vec<ProjectionFeature>,
    pub presets: Vec<ProjectionPreset>,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct ProjectionTarget {
    /// Stable matrix ID, such as `1.21.0`; it need not equal the Gradle value.
    pub id: String,
    /// Template `targets` map key, such as `mc_1_21_0`. It is intentionally
    /// distinct from the dotted matrix ID, which cannot appear in a directive.
    pub template_key: String,
    /// Exact Gradle Minecraft version, such as `1.21` for the `1.21.0` target.
    pub minecraft_version: String,
    pub loader: String,
    pub java_major: u16,
    /// Repository-relative output project path for the checked-in preset.
    pub project_dir: String,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct ProjectionFeature {
    pub id: String,
    pub supported_targets: Vec<String>,
    pub requires: Vec<String>,
    /// Java or other authored source files whose contents this flag may affect.
    pub source_effects: Vec<PathEffect>,
    /// Assets and other non-source files controlled by this flag.
    pub resource_effects: Vec<PathEffect>,
    /// Dependency components included when the feature is enabled.
    pub dependency_effects: Vec<DependencyEffect>,
}

#[derive(Clone, Copy, Debug, Eq, Facet, PartialEq)]
#[repr(u8)]
pub enum PathEffectKind {
    /// An existing canonical file contains a whole-line conditional directive.
    Template,
    /// Copy a conditional file that is absent when this feature is disabled.
    Include,
    /// Select a separate implementation for an existing output path.
    Replace,
    /// Omit an otherwise-present output path.
    Exclude,
}

impl PathEffectKind {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Template => "template",
            Self::Include => "include",
            Self::Replace => "replace",
            Self::Exclude => "exclude",
        }
    }
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct PathEffect {
    /// Repository-relative *generated* path. No globs are allowed.
    pub output_path: String,
    pub kind: PathEffectKind,
    /// Required for Include/Replace, absent for Template/Exclude.
    pub input_path: Option<String>,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct DependencyEffect {
    pub dependency_id: String,
    pub component_id: String,
}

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

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct FrozenSourceBinding {
    pub target_id: String,
    pub inventory_path: String,
    pub inventory_sha256: String,
}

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

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct ReleaseProjectFixtures {
    /// Exact Git tree object at `examples/` in `tag_commit`.
    pub examples_tree_oid: String,
    pub file_count: usize,
}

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

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct PostBaselineResource {
    /// Repository-relative fixture under `platform/minecraft/projection-resources/`.
    pub source_path: String,
    /// Bare lowercase SHA-256 of both fixture and projected output bytes.
    pub sha256: String,
}

#[derive(Clone, Copy, Debug, Default, Eq, Facet, PartialEq)]
#[facet(rename_all = "snake_case")]
#[repr(u8)]
pub enum BaselineKind {
    #[default]
    ReleaseTag,
    DevelopmentHead,
}

impl SourceProjectionManifest {
    /// Parse and validate a repository-owned projection manifest.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid JSON or any invalid target, feature or
    /// preset declaration.
    pub fn from_json(input: &str) -> eyre::Result<Self> {
        let manifest: Self =
            facet_json::from_str(input).wrap_err("could not parse source-projection manifest")?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Serialize a validated manifest with a terminal newline.
    ///
    /// # Errors
    ///
    /// Returns an error if validation or JSON serialization fails.
    pub fn to_json(&self) -> eyre::Result<String> {
        self.validate()?;
        let mut json = facet_json::to_string_pretty(self)
            .wrap_err("could not serialize source-projection manifest")?;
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
    pub fn validate(&self) -> eyre::Result<()> {
        if self.schema_version != SCHEMA_VERSION {
            eyre::bail!(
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
                eyre::bail!("duplicate preset ID `{}`", preset.id);
            }
            if preset.targets.is_empty() {
                eyre::bail!("preset `{}` selects no targets", preset.id);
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
                    eyre::bail!(
                        "canonical project fixtures require a standalone 1.19.2 development preset"
                    );
                }
                validate_lower_hex(digest, 64, "canonical project fixture provenance SHA-256")?;
            }

            self.validate_preset_feature_effects(preset)?;

            let expected = self.compute_preset_identity(preset)?;
            if preset.identity != expected {
                eyre::bail!(
                    "preset `{}` identity mismatch: declared `{}`, expected `{expected}`; publish changed definitions under a new preset ID",
                    preset.id,
                    preset.identity
                );
            }
        }
        Ok(())
    }

    fn validate_preset_source_features(&self, preset: &ProjectionPreset) -> eyre::Result<()> {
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

    fn validate_preset_feature_effects(&self, preset: &ProjectionPreset) -> eyre::Result<()> {
        for target in &preset.targets {
            let active = preset.effective_features(target);
            let mut path_owners: BTreeMap<String, (&str, PathEffectKind)> = BTreeMap::new();
            for feature_id in &active {
                let feature = self.feature(feature_id)?;
                if !feature.supported_targets.contains(target) {
                    eyre::bail!(
                        "preset `{}` enables feature `{feature_id}` on unsupported target `{target}`",
                        preset.id
                    );
                }
                for required in &feature.requires {
                    if !active.contains(required.as_str()) {
                        eyre::bail!(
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
                            eyre::bail!(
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

    fn validate_targets(&self) -> eyre::Result<BTreeSet<&str>> {
        let mut target_ids = BTreeSet::new();
        let mut target_template_keys = BTreeSet::new();
        let mut project_dirs = BTreeSet::new();
        for target in &self.targets {
            validate_id(&target.id, "target")?;
            validate_template_key(&target.template_key, "target template key")?;
            validate_id(&target.minecraft_version, "Minecraft version")?;
            validate_id(&target.loader, "loader")?;
            if target.java_major == 0 {
                eyre::bail!("target `{}` has Java major 0", target.id);
            }
            validate_path(&target.project_dir, "target project directory")?;
            if !target
                .project_dir
                .starts_with("platform/minecraft/mc-version/")
            {
                eyre::bail!(
                    "target `{}` project directory must be under platform/minecraft/mc-version/",
                    target.id
                );
            }
            if !target_ids.insert(target.id.as_str()) {
                eyre::bail!("duplicate target ID `{}`", target.id);
            }
            if !target_template_keys.insert(target.template_key.as_str()) {
                eyre::bail!("duplicate target template key `{}`", target.template_key);
            }
            if !project_dirs.insert(target.project_dir.to_ascii_lowercase()) {
                eyre::bail!(
                    "duplicate target project directory `{}`",
                    target.project_dir
                );
            }
        }
        Ok(target_ids)
    }

    fn validate_features(&self, target_ids: &BTreeSet<&str>) -> eyre::Result<BTreeSet<&str>> {
        let mut feature_ids = BTreeSet::new();
        for feature in &self.features {
            validate_template_key(&feature.id, "feature")?;
            if !feature_ids.insert(feature.id.as_str()) {
                eyre::bail!("duplicate feature ID `{}`", feature.id);
            }
        }
        for feature in &self.features {
            if feature.supported_targets.is_empty() {
                eyre::bail!("feature `{}` supports no targets", feature.id);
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
                eyre::bail!("feature `{}` requires itself", feature.id);
            }

            let mut output_paths = BTreeSet::new();
            for effect in feature
                .source_effects
                .iter()
                .chain(&feature.resource_effects)
            {
                validate_effect(effect, &feature.id)?;
                if !output_paths.insert(effect.output_path.to_ascii_lowercase()) {
                    eyre::bail!(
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
                    eyre::bail!(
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
    pub fn target(&self, id: &str) -> eyre::Result<&ProjectionTarget> {
        self.targets
            .iter()
            .find(|target| target.id == id)
            .ok_or_else(|| eyre::eyre!("unknown source-projection target `{id}`"))
    }

    /// Return the feature with this stable flag ID.
    ///
    /// # Errors
    ///
    /// Returns an error if the feature ID is unknown.
    pub fn feature(&self, id: &str) -> eyre::Result<&ProjectionFeature> {
        self.features
            .iter()
            .find(|feature| feature.id == id)
            .ok_or_else(|| eyre::eyre!("unknown source-projection feature `{id}`"))
    }

    /// Return the preset with this stable identity ID.
    ///
    /// # Errors
    ///
    /// Returns an error if the preset ID is unknown.
    pub fn preset(&self, id: &str) -> eyre::Result<&ProjectionPreset> {
        self.presets
            .iter()
            .find(|preset| preset.id == id)
            .ok_or_else(|| eyre::eyre!("unknown source-projection preset `{id}`"))
    }

    /// Hash the *definition* of a preset, including selected target and feature
    /// effects. The projection manifest separately hashes actual file contents.
    ///
    /// # Errors
    ///
    /// Returns an error if the preset names a target or feature missing from
    /// this manifest.
    pub fn compute_preset_identity(&self, preset: &ProjectionPreset) -> eyre::Result<String> {
        let mut hasher = blake3::Hasher::new();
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

fn hash_feature_definition(hasher: &mut blake3::Hasher, feature: &ProjectionFeature) {
    hash_part(hasher, "feature");
    hash_part(hasher, &feature.id);
    hash_sorted_strings(hasher, "supported_targets", &feature.supported_targets);
    hash_sorted_strings(hasher, "requires", &feature.requires);
    let mut effects = feature
        .source_effects
        .iter()
        .map(|effect| ("source", effect))
        .chain(
            feature
                .resource_effects
                .iter()
                .map(|effect| ("resource", effect)),
        )
        .collect::<Vec<_>>();
    effects.sort_by(|(left_category, left), (right_category, right)| {
        (
            *left_category,
            &left.output_path,
            left.kind.as_str(),
            &left.input_path,
        )
            .cmp(&(
                *right_category,
                &right.output_path,
                right.kind.as_str(),
                &right.input_path,
            ))
    });
    hash_part(hasher, "path_effects");
    hash_part(hasher, &effects.len().to_string());
    for (category, effect) in effects {
        hash_part(hasher, category);
        hash_part(hasher, &effect.output_path);
        hash_part(hasher, effect.kind.as_str());
        hash_part(hasher, effect.input_path.as_deref().unwrap_or(""));
    }
    let mut dependencies = feature.dependency_effects.iter().collect::<Vec<_>>();
    dependencies.sort_by_key(|effect| (&effect.dependency_id, &effect.component_id));
    hash_part(hasher, "dependency_effects");
    hash_part(hasher, &dependencies.len().to_string());
    for dependency in dependencies {
        hash_part(hasher, "dependency");
        hash_part(hasher, &dependency.dependency_id);
        hash_part(hasher, &dependency.component_id);
    }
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

fn hash_release_baselines(hasher: &mut blake3::Hasher, preset: &ProjectionPreset) {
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

fn hash_post_baseline_canonical_sources(
    hasher: &mut blake3::Hasher,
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

fn hash_post_baseline_version_sources(
    hasher: &mut blake3::Hasher,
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

fn validate_frozen_sources(preset: &ProjectionPreset) -> eyre::Result<()> {
    let Some(commit) = &preset.frozen_source_commit else {
        ensure!(
            preset.frozen_sources.is_empty(),
            "frozen source bindings require an authored source commit"
        );
        return Ok(());
    };
    validate_lower_hex(commit, 40, "frozen source commit")?;
    ensure!(
        preset.release_mod_version.is_some()
            && preset.id != "released-4.34.0"
            && preset.release_baselines.is_empty()
            && preset.canonical_project_fixture_provenance_sha256.is_none(),
        "frozen sources require a new released-X preset without legacy imports or canonical fixtures"
    );
    let mut targets = BTreeSet::new();
    for binding in &preset.frozen_sources {
        ensure!(
            preset.targets.contains(&binding.target_id)
                && targets.insert(binding.target_id.as_str()),
            "frozen source target '{}' is missing, repeated or unselected",
            binding.target_id
        );
        let expected = format!(
            "platform/minecraft/frozen-releases/{}/{}/inventory.json",
            preset.id, binding.target_id
        );
        validate_path(&binding.inventory_path, "frozen source inventory")?;
        ensure!(
            binding.inventory_path == expected,
            "frozen source inventory for '{}' must use '{expected}'",
            binding.target_id
        );
        validate_lower_hex(
            &binding.inventory_sha256,
            64,
            "frozen source inventory SHA-256",
        )?;
    }
    ensure!(
        targets.len() == preset.targets.len(),
        "frozen release preset must bind every selected target"
    );
    Ok(())
}

fn validate_release_baselines(preset: &ProjectionPreset) -> eyre::Result<()> {
    if preset.release_baselines.is_empty() {
        return Ok(());
    }
    let mut seen_targets = BTreeSet::new();
    let mut seen_manifests = BTreeSet::new();
    for baseline in &preset.release_baselines {
        if !preset.targets.contains(&baseline.target_id) {
            eyre::bail!(
                "preset `{}` binds release baseline for unselected target `{}`",
                preset.id,
                baseline.target_id
            );
        }
        if !seen_targets.insert(baseline.target_id.as_str()) {
            eyre::bail!(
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
                    eyre::bail!(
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
                    eyre::bail!("release import cannot declare development-head identities");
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
            eyre::bail!(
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
        eyre::bail!(
            "preset `{}` must bind a release baseline for every selected target",
            preset.id
        );
    }
    Ok(())
}

fn validate_release_project_fixtures(
    fixtures: Option<&ReleaseProjectFixtures>,
) -> eyre::Result<()> {
    if let Some(fixtures) = fixtures {
        validate_lower_hex(&fixtures.examples_tree_oid, 40, "release examples tree OID")?;
        ensure!(
            (1..=1024).contains(&fixtures.file_count),
            "release examples file count must be between 1 and 1024"
        );
    }
    Ok(())
}

fn validate_post_baseline_resources(baseline: &ReleaseBaselineBinding) -> eyre::Result<()> {
    let mut casefolded = BTreeSet::new();
    for (output_path, resource) in &baseline.post_baseline_resources {
        validate_path(output_path, "post-baseline resource output")?;
        ensure!(
            output_path.starts_with("src/main/resources/"),
            "post-baseline resource output `{output_path}` must be under src/main/resources/"
        );
        ensure!(
            casefolded.insert(output_path.to_ascii_lowercase()),
            "case-colliding post-baseline resource output `{output_path}`"
        );
        validate_path(&resource.source_path, "post-baseline resource input")?;
        ensure!(
            resource
                .source_path
                .starts_with("platform/minecraft/projection-resources/"),
            "post-baseline resource input `{}` must be under platform/minecraft/projection-resources/",
            resource.source_path
        );
        validate_lower_hex(&resource.sha256, 64, "post-baseline resource SHA-256")?;
    }
    Ok(())
}

fn validate_development_binding(baseline: &ReleaseBaselineBinding) -> eyre::Result<()> {
    if baseline.import_manifest
        != format!(
            "platform/minecraft/development-baselines/{}/import.json",
            baseline.target_id
        )
    {
        eyre::bail!(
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
            eyre::bail!(
                "post-baseline test source `{path}` must be a src/test/java/... .java path"
            );
        }
        if !test_paths.insert(path.to_ascii_lowercase()) {
            eyre::bail!("case-colliding post-baseline test source `{path}`");
        }
        validate_lower_hex(digest, 64, "post-baseline test source SHA-256")?;
    }
    let mut gradle_paths = BTreeSet::new();
    for (path, digest) in &baseline.post_baseline_gradle_sources {
        validate_path(path, "post-baseline Gradle source")?;
        if !path.starts_with("gradle/") || !has_exact_extension(path, "gradle") {
            eyre::bail!("post-baseline Gradle source `{path}` must be a gradle/... .gradle path");
        }
        if !gradle_paths.insert(path.to_ascii_lowercase()) {
            eyre::bail!("case-colliding post-baseline Gradle source `{path}`");
        }
        validate_lower_hex(digest, 64, "post-baseline Gradle source SHA-256")?;
    }
    validate_post_baseline_canonical_sources(baseline)?;
    Ok(())
}

fn validate_post_baseline_canonical_sources(baseline: &ReleaseBaselineBinding) -> eyre::Result<()> {
    let mut paths = BTreeSet::new();
    for (path, selected) in &baseline.post_baseline_canonical_sources {
        validate_path(path, "post-baseline canonical source")?;
        if !path.starts_with("src/main/java/") || !has_exact_extension(path, "java") {
            eyre::bail!(
                "post-baseline canonical source `{path}` must be a src/main/java/... .java path"
            );
        }
        if !paths.insert(path.to_ascii_lowercase()) {
            eyre::bail!("case-colliding post-baseline canonical source `{path}`");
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
                eyre::bail!(
                    "changed canonical selection requires both imported output SHA-256 and required feature"
                );
            }
        }
    }
    Ok(())
}

fn validate_post_baseline_version_sources(baseline: &ReleaseBaselineBinding) -> eyre::Result<()> {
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
                eyre::bail!("new version output `{path}` requires a feature gate");
            }
        }
    }
    Ok(())
}

fn has_exact_extension(path: &str, expected: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        == Some(expected)
}

fn validate_lower_hex(value: &str, expected_len: usize, description: &str) -> eyre::Result<()> {
    if value.len() != expected_len
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
    {
        eyre::bail!("{description} must be {expected_len} lowercase hexadecimal characters");
    }
    Ok(())
}

fn hash_part(hasher: &mut blake3::Hasher, part: &str) {
    hasher.update(&(part.len() as u64).to_le_bytes());
    hasher.update(part.as_bytes());
}

fn hash_sorted_strings(hasher: &mut blake3::Hasher, domain: &str, parts: &[String]) {
    let mut sorted = parts.iter().collect::<Vec<_>>();
    sorted.sort();
    hash_part(hasher, domain);
    hash_part(hasher, &sorted.len().to_string());
    for part in sorted {
        hash_part(hasher, part);
    }
}

fn unique_known_ids(ids: &[String], known: &BTreeSet<&str>, description: &str) -> eyre::Result<()> {
    let mut seen = BTreeSet::new();
    for id in ids {
        if !known.contains(id.as_str()) {
            eyre::bail!("{description} refers to unknown ID `{id}`");
        }
        if !seen.insert(id.as_str()) {
            eyre::bail!("{description} repeats ID `{id}`");
        }
    }
    Ok(())
}

/// Return the only valid preset ID for a caller-supplied release version.
/// The same syntax applies to committed presets and frozen-inventory previews.
///
/// # Errors
///
/// Rejects unsafe/nonportable IDs or a development version suffix.
pub fn released_preset_id(version: &str) -> eyre::Result<String> {
    validate_id(version, "release mod version")?;
    ensure!(
        !version.contains("-dev."),
        "release mod version cannot contain a development suffix"
    );
    let preset_id = format!("released-{version}");
    validate_id(&preset_id, "preset")?;
    Ok(preset_id)
}

fn validate_id(id: &str, description: &str) -> eyre::Result<()> {
    if id.is_empty()
        || !id.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"._-".contains(&byte)
        })
        || !id.as_bytes()[0].is_ascii_alphanumeric()
    {
        eyre::bail!(
            "{description} ID `{id}` must use lowercase ASCII letters, digits, dot, underscore or hyphen and start with a letter or digit"
        );
    }
    Ok(())
}

fn validate_template_key(key: &str, description: &str) -> eyre::Result<()> {
    if key.is_empty()
        || !key.as_bytes()[0].is_ascii_lowercase()
        || !key
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    {
        eyre::bail!(
            "{description} `{key}` must use lowercase snake_case and start with a letter so it can be used in an SFM template directive"
        );
    }
    Ok(())
}

fn validate_path(path: &str, description: &str) -> eyre::Result<()> {
    if path.is_empty()
        || path
            .chars()
            .any(|character| character.is_control() || "\\<>:\"|?*".contains(character))
        || path.split('/').any(|part| {
            part.is_empty()
                || part == "."
                || part == ".."
                || part.ends_with('.')
                || part.ends_with(' ')
                || is_windows_device_name(part)
        })
    {
        eyre::bail!("{description} `{path}` must be a portable, exact repository-relative path");
    }
    Ok(())
}

fn is_windows_device_name(segment: &str) -> bool {
    let stem = segment.split('.').next().unwrap_or_default();
    let upper = stem.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && matches!(upper.as_bytes()[3], b'1'..=b'9'))
}

fn validate_effect(effect: &PathEffect, feature_id: &str) -> eyre::Result<()> {
    validate_path(&effect.output_path, "output path")?;
    match (effect.kind, effect.input_path.as_deref()) {
        (PathEffectKind::Template | PathEffectKind::Exclude, None) => {}
        (PathEffectKind::Include | PathEffectKind::Replace, Some(source)) => {
            validate_path(source, "input path")?;
        }
        _ => {
            eyre::bail!(
                "feature `{feature_id}` effect `{}` has an invalid input path for {}",
                effect.output_path,
                effect.kind.as_str()
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> SourceProjectionManifest {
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

    fn release_binding(target_id: &str) -> ReleaseBaselineBinding {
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
            "../../../../tests/fixtures/source_projection/legacy-source-projection.json"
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

    #[test]
    fn released_preset_id_uses_the_same_portable_version_syntax_as_the_manifest() {
        assert_eq!(
            released_preset_id("9.99.99-fixture").unwrap(),
            "released-9.99.99-fixture"
        );
        for invalid in ["", "foo/bar", "Foo", "9.99.99-dev.1"] {
            assert!(released_preset_id(invalid).is_err(), "{invalid:?}");
        }
    }

    #[test]
    fn release_mod_version_is_optional_identity_bound_and_matches_preset_id() {
        let checked_in = SourceProjectionManifest::from_json(include_str!(
            "../../../../tests/fixtures/source_projection/legacy-source-projection.json"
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
    fn frozen_release_requires_exact_target_inventory_and_keeps_legacy_identity() {
        let checked_in = SourceProjectionManifest::from_json(include_str!(
            "../../../../tests/fixtures/source_projection/legacy-source-projection.json"
        ))
        .unwrap();
        let legacy = checked_in.preset("released-4.34.0").unwrap();
        assert_eq!(
            checked_in.compute_preset_identity(legacy).unwrap(),
            "blake3:c72d2eb42418abd568df22ed60a4c233cbd8a3a6c06eaf2448c94a25f84e02b6"
        );

        let mut manifest = sample();
        manifest.presets[0].id = "released-9.99.99-fixture".to_owned();
        manifest.presets[0].release_mod_version = Some("9.99.99-fixture".to_owned());
        manifest.presets[0].frozen_source_commit = Some("a".repeat(40));
        manifest.presets[0]
            .frozen_sources
            .push(FrozenSourceBinding {
            target_id: "1.19.2".to_owned(),
            inventory_path:
                "platform/minecraft/frozen-releases/released-9.99.99-fixture/1.19.2/inventory.json"
                    .to_owned(),
            inventory_sha256: "b".repeat(64),
        });
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        manifest.validate().unwrap();

        let mut missing = manifest.clone();
        missing.presets[0].frozen_sources.clear();
        missing.presets[0].identity = missing
            .compute_preset_identity(&missing.presets[0])
            .unwrap();
        assert!(missing.validate().is_err());

        let mut legacy_mutation = manifest.clone();
        legacy_mutation.presets[0].id = "released-4.34.0".to_owned();
        legacy_mutation.presets[0].release_mod_version = Some("4.34.0".to_owned());
        legacy_mutation.presets[0].identity = legacy_mutation
            .compute_preset_identity(&legacy_mutation.presets[0])
            .unwrap();
        assert!(legacy_mutation.validate().is_err());

        let mut wrong_commit = manifest.clone();
        wrong_commit.presets[0].frozen_source_commit = Some("not-a-commit".to_owned());
        wrong_commit.presets[0].identity = wrong_commit
            .compute_preset_identity(&wrong_commit.presets[0])
            .unwrap();
        assert!(wrong_commit.validate().is_err());
    }

    #[test]
    fn accepts_well_formed_manifest() {
        sample().validate().unwrap();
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

        let mut invalid = manifest.clone();
        invalid.presets[0]
            .target_features
            .insert("missing".into(), vec!["touch_display".into()]);
        assert!(
            invalid
                .validate()
                .unwrap_err()
                .to_string()
                .contains("unselected")
        );

        let mut invalid = manifest.clone();
        invalid.presets[0]
            .target_features
            .insert("26.1.2".into(), vec!["touch_display".into()]);
        assert!(
            invalid
                .validate()
                .unwrap_err()
                .to_string()
                .contains("unsupported")
        );

        let mut invalid = manifest.clone();
        invalid.presets[0]
            .target_features
            .insert("1.19.2".into(), vec!["missing".into()]);
        assert!(
            invalid
                .validate()
                .unwrap_err()
                .to_string()
                .contains("unknown ID")
        );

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
    fn rejects_missing_required_feature() {
        let mut manifest = sample();
        manifest.features.push(ProjectionFeature {
            id: "packet".into(),
            supported_targets: vec!["1.19.2".into()],
            requires: vec![],
            source_effects: vec![],
            resource_effects: vec![],
            dependency_effects: vec![],
        });
        manifest.features[0].requires.push("packet".into());
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("without required")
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

    #[test]
    fn directive_keys_are_unambiguous_snake_case() {
        let mut manifest = sample();
        manifest.features[0].id = "touch-display".into();
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("snake_case")
        );

        let mut manifest = sample();
        manifest.targets[0].template_key = "1.19.2".into();
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("snake_case")
        );
    }

    #[test]
    fn two_features_may_gate_one_template() {
        let mut manifest = sample();
        manifest.features[0].source_effects[0].kind = PathEffectKind::Template;
        manifest.features[0].source_effects[0].input_path = None;
        let mut other = manifest.features[0].clone();
        other.id = "other".into();
        manifest.features.push(other);
        manifest.presets[0].enabled_features.push("other".into());
        manifest.presets[0].identity = manifest
            .compute_preset_identity(&manifest.presets[0])
            .unwrap();
        manifest.validate().unwrap();
    }

    #[test]
    fn rejects_conflicting_feature_file_effects() {
        let mut manifest = sample();
        let mut other = manifest.features[0].clone();
        other.id = "other".into();
        manifest.features.push(other);
        manifest.presets[0].enabled_features.push("other".into());
        assert!(
            manifest
                .validate()
                .unwrap_err()
                .to_string()
                .contains("conflicting effects")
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
