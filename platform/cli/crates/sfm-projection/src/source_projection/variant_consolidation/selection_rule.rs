use super::example::Example;
use super::version_case::VersionCase;
use eyre::Result;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

/// A typed decision containing only feature booleans and Minecraft versions.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SelectionRule<T> {
    Value(T),
    Feature {
        feature: String,
        enabled: Box<Self>,
        disabled: Box<Self>,
    },
    MinecraftVersion {
        cases: Vec<VersionCase<T>>,
    },
}

pub(super) fn build_rule<T: Clone + Eq>(
    examples: &[Example<'_, T>],
    owners: &BTreeSet<String>,
) -> Result<SelectionRule<T>> {
    let first = examples
        .first()
        .ok_or_else(|| eyre::eyre!("cannot build a region rule without source witnesses"))?;
    if examples.iter().all(|example| example.value == first.value) {
        return Ok(SelectionRule::Value(first.value.clone()));
    }
    let mut versions = BTreeMap::<&str, Vec<Example<'_, T>>>::new();
    for example in examples {
        versions
            .entry(&example.variant.minecraft_version)
            .or_default()
            .push(example.clone());
    }
    let mut cases = Vec::<VersionCase<T>>::new();
    for (version, examples) in versions {
        let rule = build_feature_rule(&examples, owners)?;
        if let Some(existing) = cases.iter_mut().find(|case| *case.rule == rule) {
            existing.minecraft_versions.push(version.to_owned());
        } else {
            cases.push(VersionCase {
                minecraft_versions: vec![version.to_owned()],
                rule: Box::new(rule),
            });
        }
    }
    if cases.len() == 1 {
        Ok(*cases
            .pop()
            .ok_or_else(|| eyre::eyre!("single version rule disappeared before selection"))?
            .rule)
    } else {
        Ok(SelectionRule::MinecraftVersion { cases })
    }
}

fn build_feature_rule<T: Clone + Eq>(
    examples: &[Example<'_, T>],
    owners: &BTreeSet<String>,
) -> Result<SelectionRule<T>> {
    let first = examples
        .first()
        .ok_or_else(|| eyre::eyre!("cannot build a feature rule without source witnesses"))?;
    if examples.iter().all(|example| example.value == first.value) {
        return Ok(SelectionRule::Value(first.value.clone()));
    }
    let candidates = discriminating_features(examples, owners)?;
    let feature = candidates.first().ok_or_else(|| {
        eyre::eyre!(
            "same-version source differences for Minecraft {} have no reviewed discriminating feature",
            first.variant.minecraft_version
        )
    })?;
    let mut remaining = owners.clone();
    remaining.remove(feature);
    let (enabled, disabled): (Vec<_>, Vec<_>) = examples
        .iter()
        .cloned()
        .partition(|example| example.variant.features[feature]);
    Ok(SelectionRule::Feature {
        feature: feature.clone(),
        enabled: Box::new(build_feature_rule(&enabled, &remaining)?),
        disabled: Box::new(build_feature_rule(&disabled, &remaining)?),
    })
}

fn discriminating_features<T>(
    examples: &[Example<'_, T>],
    owners: &BTreeSet<String>,
) -> Result<Vec<String>> {
    let mut partitions = BTreeMap::<Vec<bool>, &str>::new();
    let mut candidates = Vec::new();
    for feature in owners {
        let partition: Vec<_> = examples
            .iter()
            .map(|example| example.variant.features[feature])
            .collect();
        if partition.iter().all(|value| *value == partition[0]) {
            continue;
        }
        let inverse: Vec<_> = partition.iter().map(|value| !value).collect();
        let signature = if partition < inverse {
            partition
        } else {
            inverse
        };
        if let Some(existing) = partitions.insert(signature, feature) {
            eyre::bail!(
                "ambiguous correlated feature owners '{existing}' and '{feature}'; narrow the reviewed region ownership"
            );
        }
        candidates.push(feature.clone());
    }
    Ok(candidates)
}

pub(super) fn evaluate_rule<'a, T>(
    rule: &'a SelectionRule<T>,
    minecraft_version: &str,
    features: &BTreeMap<String, bool>,
) -> Result<&'a T> {
    match rule {
        SelectionRule::Value(value) => Ok(value),
        SelectionRule::Feature {
            feature,
            enabled,
            disabled,
        } => {
            let enabled_value = features.get(feature).ok_or_else(|| {
                eyre::eyre!("unknown consolidated membership feature '{feature}'")
            })?;
            evaluate_rule(
                if *enabled_value { enabled } else { disabled },
                minecraft_version,
                features,
            )
        }
        SelectionRule::MinecraftVersion { cases } => {
            let case = cases
                .iter()
                .find(|case| {
                    case.minecraft_versions
                        .iter()
                        .any(|version| version == minecraft_version)
                })
                .ok_or_else(|| {
                    eyre::eyre!("no consolidated rule for Minecraft {minecraft_version}")
                })?;
            evaluate_rule(&case.rule, minecraft_version, features)
        }
    }
}
