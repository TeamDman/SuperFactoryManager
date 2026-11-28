use super::ContainerBuildArgs;
use super::launch_runtime::ContainerLaunchRuntimeArgs;
use super::pack_runtime::ContainerPackRuntimeArgs;
use facet::Facet;

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum ContainerCommand {
    /// Prepare a verified allowlisted context, then optionally build an offline Linux image.
    Build(ContainerBuildArgs),
    /// Package the prepared Java session for an offline Linux image.
    PackRuntime(ContainerPackRuntimeArgs),
    /// Start the prebuilt Minecraft client in a disposable Linux container.
    LaunchRuntime(ContainerLaunchRuntimeArgs),
    /// Run compiled Linux `JUnit` in a bounded disposable worker and export counts/logs before cleanup.
    Test(super::container_test_args::ContainerTestArgs),
    /// Control one owned disposable prebuilt client/world through the local engine API.
    Session(super::session_args::SessionArgs),
    /// Run an offline support-agent operation in its catalog image.
    SupportAgent(super::support_agent::SupportAgent),
    /// Publish a typed operation to a running managed game.
    SessionController(super::session_controller::SessionController),
    /// Execute the admitted JUnit workload inside the test image.
    JunitJob(super::junit_job::JunitJob),
    /// Record the memory capacity of the Linux container host.
    MemoryProbe(super::memory_probe::MemoryProbe),
    /// Record the identity of the image's installed SFM control executable.
    PinControlCli(super::pin_control_cli::PinControlCli),
}
