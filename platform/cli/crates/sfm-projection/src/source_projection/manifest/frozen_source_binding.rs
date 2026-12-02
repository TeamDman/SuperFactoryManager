use super::ProjectionPreset;
use super::validate_manifest_path::validate_path;
use super::validate_manifest_values::validate_lower_hex;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct FrozenSourceBinding {
    pub target_id: String,
    pub inventory_path: String,
    pub inventory_sha256: String,
}

pub(super) fn validate_frozen_sources(preset: &ProjectionPreset) -> Result<()> {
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

#[cfg(test)]
mod tests {
    use super::super::FrozenSourceBinding;
    use super::super::SourceProjectionManifest;
    use super::super::test_fixtures::sample;

    #[test]
    fn frozen_release_requires_exact_target_inventory_and_keeps_legacy_identity() {
        let checked_in = SourceProjectionManifest::from_json(include_str!(
            "../../../../../tests/fixtures/source_projection/legacy-source-projection.json"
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
}
