use super::ContainerCommand;
use super::memory_probe::MemoryProbe;
use super::pin_control_cli::PinControlCli;
use crate::cli::InvocationHomes;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_container::container_build::execute;
use sfm_container::container_build::execute_session;
use sfm_container::container_build::execute_test;
use sfm_core::cancellation::CancellationToken;
use std::path::Path;

#[derive(Debug, Facet)]
pub struct ContainerArgs {
    /// Local container commands.
    #[facet(args::subcommand)]
    pub command: ContainerCommand,
}

impl ContainerArgs {
    /// Execute the selected local container request.
    /// # Errors
    /// Rejects invalid inputs, unsafe paths, failed preparation or engine failures.
    pub fn invoke_in(
        self,
        cancellation: &CancellationToken,
        invocation: &Path,
        homes: &InvocationHomes,
    ) -> eyre::Result<CliOutput> {
        match self.command {
            ContainerCommand::SupportAgent(args) => args.invoke(cancellation, homes),
            ContainerCommand::SessionController(args) => {
                args.invoke()?;
                Ok(CliOutput::none())
            }
            ContainerCommand::JunitJob(args) => {
                args.invoke(cancellation, homes)?;
                Ok(CliOutput::none())
            }
            ContainerCommand::MemoryProbe(_) => {
                MemoryProbe::invoke()?;
                Ok(CliOutput::none())
            }
            ContainerCommand::PinControlCli(_) => {
                PinControlCli::invoke()?;
                Ok(CliOutput::none())
            }
            ContainerCommand::Session(args) => {
                let request = args.into_request(invocation)?;
                Ok(CliOutput::facet(execute_session(&request, cancellation)?))
            }
            ContainerCommand::Test(args) => {
                let report = execute_test(&args.into_request(invocation)?, cancellation)?;
                let status = u8::from(!report.accepted);
                Ok(CliOutput::facet_with_status(report, status))
            }
            ContainerCommand::PackRuntime(args) => args.invoke(invocation, homes, cancellation),
            ContainerCommand::LaunchRuntime(args) => args.invoke(invocation, homes, cancellation),
            ContainerCommand::Build(args) => {
                let report = execute(&args.into_request(invocation, homes)?, cancellation)?;
                let status = u8::from(!report.missing.is_empty()) * 2;
                Ok(CliOutput::facet_with_status(report, status))
            }
        }
    }
}
