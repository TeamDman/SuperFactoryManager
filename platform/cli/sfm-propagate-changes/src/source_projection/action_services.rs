use super::core_catalog::CoreCatalog;
use super::projection_definition::SUPPORTED_TARGETS;
use super::projection_environment::ProjectionEnvironment;
use crate::cancellation::CancellationToken;
use eyre::ContextCompat;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use rayon::prelude::*;
use std::fs;

pub(crate) const CONTROL: &str = "src/main/java/ca/teamdman/sfm/client/control";

#[tracing::instrument(level = "info", skip_all, name = "check_action_services")]
pub(crate) fn check(catalog: &CoreCatalog, token: &CancellationToken) -> Result<Vec<String>> {
    for name in ["client_control_cli", "client_control_file_actions"] {
        ensure!(
            catalog
                .feature_registry
                .0
                .get(name)
                .is_some_and(|feature| feature
                    .requires
                    .iter()
                    .any(|r| r == "client_action_services")),
            "{name} must require client_action_services"
        );
    }
    let feature = catalog
        .feature_registry
        .0
        .get("structured_action_results")
        .wrap_err("structured_action_results missing")?;
    ensure!(
        SUPPORTED_TARGETS
            .iter()
            .all(|(target, _)| feature.supported_targets.iter().any(|t| t == target)),
        "structured action results must cover every target"
    );
    let keys = catalog.catalog.matching_glob_names("sfm-*-extended/*")?;
    ensure!(
        keys.len() == 20,
        "expected twenty extended projections, found {}",
        keys.len()
    );
    keys.par_iter().try_for_each(|key| -> Result<()> {
        token.bail_if_cancelled()?;
        let definition = &catalog.catalog.0[key];
        ensure!(
            definition.environment == ProjectionEnvironment::Dev
                && [
                    "client_action_services",
                    "extended_release_regressions",
                    "issue_610_portable_fixture"
                ]
                .iter()
                .all(|name| definition.features.iter().any(|f| f == name)),
            "unexpected action-service context for {key}"
        );
        let project = catalog.repo_root.join(catalog.catalog.project_dir(key)?);
        for name in [
            "SFMClientActionRuntime",
            "SFMClientControlLifecycle",
            "SFMClientControlServer",
            "SFMClientControlFileBridge",
            "SFMClientCaptureService",
        ] {
            let source = fs::read_to_string(project.join(CONTROL).join(format!("{name}.java")))
                .wrap_err_with(|| format!("reading {name} in {key}"))?;
            ensure!(
                !source.contains("{%"),
                "unrendered directive in {key}/{name}"
            );
        }
        for name in [
            "ReleaseEnergyExtractionProgressGameTest",
            "Issue610PortableControlsGameTest",
        ] {
            let path = project.join(format!(
                "src/gametest/java/ca/teamdman/sfm/gametest/tests/regression/{name}.java"
            ));
            ensure!(path.is_file(), "{key} is missing {name}");
        }
        Ok(())
    })?;
    Ok(keys)
}
