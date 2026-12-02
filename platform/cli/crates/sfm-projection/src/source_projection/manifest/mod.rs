//! Typed declarations for source-projection targets, features and presets.
//!
//! The manifest describes *possible* file and dependency effects. A later
//! projection step checks the actual source files and records their hashes in
//! a per-output provenance manifest. Neither an effect declaration nor a
//! preset identity by itself proves that a generated JAR matches a release.

mod baseline_kind;
mod canonical_source_selection;
mod dependency_effect;
mod frozen_source_binding;
mod path_effect;
mod path_effect_kind;
mod post_baseline_resource;
mod preset_hash;
mod projection_feature;
mod projection_preset;
mod projection_target;
mod release_baseline_binding;
mod release_project_fixtures;
mod released_preset_id;
mod schema;
mod source_projection_manifest;
#[cfg(test)]
mod test_fixtures;
mod validate_development_binding;
mod validate_manifest_path;
mod validate_manifest_values;
mod version_source_selection;

pub use baseline_kind::BaselineKind;
pub use canonical_source_selection::CanonicalSourceSelection;
pub use dependency_effect::DependencyEffect;
pub use frozen_source_binding::FrozenSourceBinding;
pub use path_effect::PathEffect;
pub use path_effect_kind::PathEffectKind;
pub use post_baseline_resource::PostBaselineResource;
pub use projection_feature::ProjectionFeature;
pub use projection_preset::ProjectionPreset;
pub use projection_target::ProjectionTarget;
pub use release_baseline_binding::ReleaseBaselineBinding;
pub use release_project_fixtures::ReleaseProjectFixtures;
pub use released_preset_id::released_preset_id;
pub use schema::SCHEMA_VERSION;
pub use source_projection_manifest::SourceProjectionManifest;
pub use version_source_selection::VersionSourceSelection;
