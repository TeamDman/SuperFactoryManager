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

pub const CONTROL: &str = "src/main/java/ca/teamdman/sfm/client/control";

#[tracing::instrument(level = "info", skip_all, name = "check_action_services")]
///
/// # Errors
/// Fails if a selected projection is missing required action services or the check is cancelled.
pub fn check(catalog: &CoreCatalog, token: &CancellationToken) -> Result<Vec<String>> {
    let feature = catalog
        .feature_registry
        .0
        .get("dev_core")
        .wrap_err("dev_core missing")?;
    ensure!(
        SUPPORTED_TARGETS
            .iter()
            .all(|(target, _)| feature.supported_targets.iter().any(|t| t == target)),
        "dev_core must cover every target"
    );
    let keys: Vec<String> = catalog
        .catalog
        .matching_glob_names("sfm-dev/*")?
        .into_iter()
        .filter(|key| {
            catalog.catalog.0[key]
                .features
                .iter()
                .any(|f| f == "dev_119")
        })
        .collect();
    ensure!(
        !keys.is_empty(),
        "expected at least one development projection with dev_119 action services"
    );
    keys.par_iter().try_for_each(|key| -> Result<()> {
        token.bail_if_cancelled()?;
        let definition = &catalog.catalog.0[key];
        ensure!(
            definition.environment == ProjectionEnvironment::Dev
                && definition.features.iter().any(|f| f == "dev_119"),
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
        Ok(())
    })?;
    Ok(keys)
}
