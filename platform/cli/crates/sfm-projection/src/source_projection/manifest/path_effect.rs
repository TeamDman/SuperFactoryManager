use super::PathEffectKind;
use super::validate_manifest_path::validate_path;
use eyre::Result;
use eyre::bail;
use facet::Facet;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct PathEffect {
    /// Repository-relative *generated* path. No globs are allowed.
    pub output_path: String,
    pub kind: PathEffectKind,
    /// Required for Include/Replace, absent for Template/Exclude.
    pub input_path: Option<String>,
}

pub(super) fn validate_effect(effect: &PathEffect, feature_id: &str) -> Result<()> {
    validate_path(&effect.output_path, "output path")?;
    match (effect.kind, effect.input_path.as_deref()) {
        (PathEffectKind::Template | PathEffectKind::Exclude, None) => {}
        (PathEffectKind::Include | PathEffectKind::Replace, Some(source)) => {
            validate_path(source, "input path")?;
        }
        _ => {
            bail!(
                "feature `{feature_id}` effect `{}` has an invalid input path for {}",
                effect.output_path,
                effect.kind.as_str()
            );
        }
    }
    Ok(())
}
