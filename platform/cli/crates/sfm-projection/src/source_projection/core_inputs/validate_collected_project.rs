use super::core_selection::CoreSelection;
use super::validate_output_path::validate_path_collisions;
use crate::source_projection::context::ProjectionContext;
use crate::source_projection::core_network_layout::NETWORK_REGISTRATION_PATH;
use crate::source_projection::core_network_layout::validate_network_context;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use std::collections::BTreeMap;
use std::str::from_utf8;

pub(super) const REQUIRED_PROJECT_FILES: &[&str] = &[
    "build.gradle",
    "settings.gradle",
    "gradle.properties",
    "gradlew",
    "gradlew.bat",
    "sfm-toolchain.lock.json",
    "gradle/wrapper/gradle-wrapper.properties",
    "gradle/wrapper/gradle-wrapper.jar",
];

#[cfg_attr(
    feature = "tracy",
    tracing::instrument(
        target = "sfm_projection::source_projection::core_inputs",
        level = "info",
        skip_all,
        name = "oracle_validate_selection"
    )
)]
///
/// # Errors
/// Fails when the selection disagrees with the source inventory or context.
pub fn validate_collection_selection(
    selection: &CoreSelection,
    context: &ProjectionContext,
) -> Result<()> {
    ensure!(
        selection.minecraft_version == context.minecraft_version
            && selection.feature_flags == context.features
            && selection.target_flags == context.targets,
        "core selection context changed before collection"
    );
    if selection.inputs.contains_key(NETWORK_REGISTRATION_PATH) {
        validate_network_context(&selection.target_id, context)?;
    }
    validate_path_collisions(
        selection.inputs.keys().map(String::as_str),
        "selected core output",
    )?;
    validate_path_collisions(
        selection.inputs.values().map(|input| input.input.as_str()),
        "selected core input",
    )?;
    Ok(())
}

pub(in crate::source_projection) fn validate_collected_project(
    artifacts: &BTreeMap<String, impl AsRef<[u8]>>,
    selection: &CoreSelection,
    context: &ProjectionContext,
) -> Result<()> {
    for required in REQUIRED_PROJECT_FILES {
        ensure!(
            artifacts.contains_key(*required),
            "core projection is missing standalone Gradle input `{required}`"
        );
    }
    validate_target_project(artifacts, &selection.target_id, &context.minecraft_version)
}

fn validate_target_project(
    artifacts: &BTreeMap<String, impl AsRef<[u8]>>,
    target_id: &str,
    minecraft_version: &str,
) -> Result<()> {
    let properties = artifact_text(artifacts, "gradle.properties")?;
    let versions: Vec<_> = properties
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.starts_with('#') || line.starts_with('!') {
                return None;
            }
            let (key, value) = line.split_once('=')?;
            (key.trim() == "minecraft_version").then(|| value.trim())
        })
        .collect();
    ensure!(
        versions.len() == 1 && versions[0] == minecraft_version,
        "target '{target_id}' needs exactly one minecraft_version={minecraft_version} in gradle.properties"
    );

    let settings = artifact_text(artifacts, "settings.gradle")?;
    let actual_name = settings.lines().rev().find_map(|line| {
        let (key, value) = line.trim().split_once('=')?;
        (key.trim() == "rootProject.name").then(|| value.trim())
    });
    let expected_name = format!("sfm-{target_id}");
    let expected_double = format!("\"{expected_name}\"");
    let expected_single = format!("'{expected_name}'");
    ensure!(
        actual_name == Some(expected_double.as_str())
            || actual_name == Some(expected_single.as_str()),
        "target '{target_id}' needs a final literal rootProject.name = \"{expected_name}\" in its settings.gradle overlay"
    );

    let wrapper = artifact_text(artifacts, "gradle/wrapper/gradle-wrapper.properties")?;
    let distribution = wrapper.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "distributionUrl").then(|| value.trim())
    });
    ensure!(
        distribution.is_some_and(|value| {
            value.contains("gradle-")
                && value
                    .rsplit_once('.')
                    .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("zip"))
        }),
        "target '{target_id}' needs a Gradle wrapper distributionUrl ending in .zip"
    );
    Ok(())
}

fn artifact_text<'a>(
    artifacts: &'a BTreeMap<String, impl AsRef<[u8]>>,
    path: &str,
) -> Result<&'a str> {
    let artifact = artifacts
        .get(path)
        .ok_or_else(|| eyre::eyre!("missing Gradle input '{path}'"))?;
    from_utf8(artifact.as_ref()).wrap_err_with(|| format!("Gradle input '{path}' is not UTF-8"))
}
