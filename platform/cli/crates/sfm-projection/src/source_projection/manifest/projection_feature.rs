use super::DependencyEffect;
use super::PathEffect;
use super::preset_hash::hash_part;
use super::preset_hash::hash_sorted_strings;
use blake3::Hasher;
use facet::Facet;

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

pub(super) fn hash_feature_definition(hasher: &mut Hasher, feature: &ProjectionFeature) {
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

#[cfg(test)]
mod tests {
    use super::super::PathEffectKind;
    use super::super::ProjectionFeature;
    use super::super::test_fixtures::sample;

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
}
