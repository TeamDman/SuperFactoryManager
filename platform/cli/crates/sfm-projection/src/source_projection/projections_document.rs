use super::oracle_compare::ComparisonPolicy;
use super::projection_definitions::ProjectionDefinitions;
use super::sfm_projection_feature_registry::SfmProjectionFeatureRegistry;
use super::strict_json::parse_json;
use super::strict_json::parse_json_with_member_span;
use crate::mod_version::ModVersion;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use facet_value::Value;
use std::collections::BTreeSet;
use std::ops::Range;

/// The map of projection definitions, also used for unversioned historical catalogs.
#[derive(Facet)]
#[facet(transparent)]
pub struct ProjectionsDocument(pub(super) ProjectionDefinitions);

fn has_current_version(value: &Value) -> Result<bool> {
    let object = value
        .as_object()
        .ok_or_else(|| eyre::eyre!("invalid projections.json header: expected an object"))?;
    let Some(version) = object.get("schema_version") else {
        return Ok(false);
    };
    let version = version
        .as_number()
        .filter(|number| number.is_integer())
        .and_then(facet_value::VNumber::to_u64)
        .and_then(|number| u32::try_from(number).ok())
        .ok_or_else(|| {
            eyre::eyre!("projections.json schema_version must be an unsigned integer")
        })?;
    ensure!(
        version == 1,
        "Unsupported projections.json schema version {version}"
    );
    Ok(true)
}

///
/// # Errors
/// Fails if the selected projection identity cannot be constructed.
pub fn pinned_catalog_context_identity(
    input: &str,
    key: &str,
    legacy_features: impl FnOnce() -> Result<String>,
    historical_mod_version: impl FnOnce() -> Result<ModVersion>,
) -> Result<String> {
    let value = parse_json(input).wrap_err("invalid projections.json header")?;
    if has_current_version(&value)? {
        return ProjectionCatalogV1::decode(value)?
            .projections
            .context_identity(key);
    }
    let features = SfmProjectionFeatureRegistry::from_json(&legacy_features()?)?;
    ProjectionDefinitions::pinned_context_identity(input, &features, key, historical_mod_version)
}

#[derive(Facet)]
#[facet(deny_unknown_fields)]
pub struct ProjectionCatalogV1 {
    pub schema_version: u32,
    pub features: SfmProjectionFeatureRegistry,
    pub projections: ProjectionDefinitions,
    #[facet(default)]
    pub comparison_policy: ComparisonPolicy,
}

impl ProjectionCatalogV1 {
    ///
    /// # Errors
    /// Fails if the catalog document is malformed.
    pub fn parse(input: &str) -> Result<(Self, Range<usize>)> {
        let (value, features) = parse_json_with_member_span(input, Some("features"))
            .wrap_err("invalid projections.json header")?;
        ensure!(
            has_current_version(&value)?,
            "projections.json requires schema_version"
        );
        let features = features.ok_or_else(|| eyre::eyre!("projections.json requires features"))?;
        Ok((Self::decode(value)?, features))
    }

    fn decode(value: Value) -> Result<Self> {
        let document: Self =
            facet_value::from_value(value).wrap_err("invalid projections.json v1")?;
        document.features.validate()?;
        document.projections.validate(&document.features)?;
        for (key, entry) in &document.projections.0 {
            document
                .features
                .validate_entry(entry)
                .wrap_err_with(|| format!("projection `{key}`"))?;
            if let Some(oracle) = &entry.oracle {
                oracle.validate(key, entry)?;
            }
        }
        ensure!(
            document.comparison_policy.schema_version == 1,
            "Unsupported oracle comparison policy"
        );
        Ok(document)
    }
}

impl ProjectionsDocument {
    pub(super) fn from_json(input: &str) -> Result<Self> {
        reject_duplicate_definition_keys(input)?;
        facet_json::from_str(input).wrap_err("could not parse projections catalog")
    }
}

/// Reject duplicate keys at every object depth before Facet can replace values in a map.
pub(super) fn reject_duplicate_definition_keys(input: &str) -> eyre::Result<()> {
    let bytes = input.as_bytes();
    let mut position = 0;
    let mut keys = Vec::<BTreeSet<String>>::new();
    while position < bytes.len() {
        match bytes[position] {
            b'{' | b'[' => {
                keys.push(BTreeSet::new());
                position += 1;
            }
            b'}' | b']' => {
                keys.pop();
                position += 1;
            }
            b'"' => {
                let start = position;
                position += 1;
                let mut closed = false;
                while position < bytes.len() {
                    match bytes[position] {
                        b'\\' => position = (position + 2).min(bytes.len()),
                        b'"' => {
                            position += 1;
                            closed = true;
                            break;
                        }
                        _ => position += 1,
                    }
                }
                let mut next = position;
                while next < bytes.len() && bytes[next].is_ascii_whitespace() {
                    next += 1;
                }
                if closed
                    && bytes.get(next) == Some(&b':')
                    && let Some(keys) = keys.last_mut()
                {
                    let key: String = facet_json::from_str(&input[start..position])
                        .wrap_err("invalid projections catalog key")?;
                    ensure!(
                        keys.insert(key.clone()),
                        "duplicate projection key `{key}` in JSON"
                    );
                }
            }
            _ => position += 1,
        }
    }
    Ok(())
}
