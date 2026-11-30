use crate::cancellation::CancellationToken;
use crate::cli::output::CliOutput;
use crate::cli::test::java_fixture::headless_contract;
use crate::cli::test::java_fixture::run_fixture;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::paths::AppHome;
use crate::source_projection::action_services;
use crate::source_projection::core_catalog::CoreCatalog;
use facet::Facet;
use figue as args;
use std::path::Path;
use std::path::PathBuf;

#[derive(Facet, Debug)]
pub struct ActionServicesArgs {
    /// Checkout containing the synchronized extended projections.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
    /// Full JDK with Java 17 compilation support.
    #[facet(args::named)]
    pub java_home: PathBuf,
}

#[derive(Facet)]
struct ActionServicesReport {
    projections: Vec<String>,
    java_contract: String,
}

impl ActionServicesArgs {
    pub(in crate::cli::test) fn invoke(
        self,
        invocation_dir: &Path,
        app_home: &AppHome,
        token: &CancellationToken,
        host: &MinecraftToolchainEnvironment,
    ) -> eyre::Result<CliOutput> {
        let catalog = CoreCatalog::load_for_invocation_with_app_home(
            self.repo_root.as_deref(),
            invocation_dir,
            app_home,
        )?;
        let projections = action_services::check(&catalog, token)?;
        let project = catalog
            .repo_root
            .join(catalog.catalog.project_dir("sfm-dev/mc-1.19.2")?);
        let control = project.join(action_services::CONTROL);
        let sources = [
            "SFMActionServiceSettings",
            "SFMActionArbiter",
            "SFMClientThreadGate",
            "SFMActionWorkTracker",
        ]
        .map(|name| control.join(format!("{name}.java")));
        let java_contract = run_fixture(
            token,
            headless_contract(
                &invocation_dir.join(self.java_home),
                host,
                sources,
                "ca.teamdman.sfm.client.control.SFMActionServicesContractTest",
                include_bytes!(
                    "../../../../tests/fixtures/action-services/SFMActionServicesContractTest.java"
                ),
            ),
        )?;
        Ok(CliOutput::facet(ActionServicesReport {
            projections,
            java_contract,
        }))
    }
}
