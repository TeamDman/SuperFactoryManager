use super::InvocationContext;
use super::ProjectBuildRequest;
use super::RunRequest;
use crate::cancellation::CancellationToken;

#[derive(Debug)]
pub struct RunCommand {
    options: ProjectBuildRequest,
    request: RunRequest,
    invocation: InvocationContext,
    cancellation_token: CancellationToken,
}

impl RunCommand {
    #[must_use]
    pub fn new(
        options: ProjectBuildRequest,
        request: RunRequest,
        invocation: InvocationContext,
        cancellation_token: CancellationToken,
    ) -> Self {
        Self {
            options,
            request,
            invocation,
            cancellation_token,
        }
    }

    /// # Errors
    ///
    /// Returns an error if the clean-slate build graph cannot be resolved or launched.
    pub fn invoke(self) -> eyre::Result<()> {
        super::engine::invoke_run(
            &self.options,
            &self.invocation,
            &self.request,
            &self.cancellation_token,
        )
    }
}
