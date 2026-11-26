use crate::cancellation::CancellationToken;
use crate::cli::output::CliOutput;
use crate::cli::test::java_fixture::headless_contract;
use crate::cli::test::java_fixture::run_fixture;
use crate::source_projection::sfm_repo_path::SfmRepoPath;
use facet::Facet;
use figue as args;
use std::path::Path;
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub struct Issue610ControlsArgs {
    /// Checkout containing the synchronized portable projection.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
    /// Full JDK with Java 17 compilation support.
    #[facet(args::named)]
    pub java_home: PathBuf,
}

impl Issue610ControlsArgs {
    pub(in crate::cli::test) fn invoke(
        self,
        invocation_dir: &Path,
        token: &CancellationToken,
    ) -> eyre::Result<CliOutput> {
        let root = SfmRepoPath::discover(self.repo_root.as_deref(), invocation_dir)?;
        let home = invocation_dir.join(self.java_home);
        let scheduler = root
            .join("platform/minecraft/projections/sfm-4.35.0-issue610-portable/mc-1.19.2")
            .join(super::super::issue610_projections::SCHEDULER);
        let result = run_fixture(
            token,
            headless_contract(
                &home,
                [scheduler],
                "ControlProbe",
                include_bytes!("../../../../tests/fixtures/issue610/ControlProbe.java"),
            ),
        )?;
        Ok(CliOutput::facet(result))
    }
}
