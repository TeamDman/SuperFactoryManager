use crate::cli::InvocationHomes;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_container::container_build::prebuilt_runtime::LaunchRequest;
use sfm_container::container_build::prebuilt_runtime::launch;
use sfm_core::cancellation::CancellationToken;
use std::path::Path;
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub struct ContainerLaunchRuntimeArgs {
    /// Projection recorded by the prebuilt image.
    #[facet(args::positional)]
    pub projection: String,
    /// Exact sfm `GameTest` to select.
    #[facet(args::positional)]
    pub game_test: String,
    #[facet(default = 4096, args::named)]
    pub java_max_heap_mib: u64,
    #[facet(default = 0, args::named)]
    pub session_seconds: u64,
    #[facet(default = 720, args::named)]
    pub startup_seconds: u64,
    /// Root of the disposable game inputs and outputs. Defaults to /work.
    #[facet(default, args::named)]
    pub work_dir: Option<PathBuf>,
}

impl ContainerLaunchRuntimeArgs {
    pub(in crate::cli::container) fn invoke(
        self,
        invocation: &Path,
        homes: &InvocationHomes,
        cancel: &CancellationToken,
    ) -> eyre::Result<CliOutput> {
        let request = LaunchRequest {
            work: self
                .work_dir
                .map_or_else(|| PathBuf::from("/work"), |p| invocation.join(p)),
            projection: self.projection,
            game_test: self.game_test,
            heap_mib: self.java_max_heap_mib,
            session_seconds: self.session_seconds,
            startup_seconds: self.startup_seconds,
            jvm_options_supplied: ["JAVA_TOOL_OPTIONS", "JDK_JAVA_OPTIONS", "_JAVA_OPTIONS"]
                .iter()
                .any(|name| homes.host().value(name).is_some_and(|v| !v.is_empty())),
        };
        let receipt = launch(&request, cancel)?;
        let code = u8::from(!receipt.success);
        Ok(CliOutput::facet_with_status(receipt, code))
    }
}
