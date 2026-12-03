use super::InvocationContext;
use super::ProjectBuildRequest;
use super::RunTestOptions;
use crate::cancellation::CancellationToken;

#[derive(Debug)]
pub struct RunTestCommand {
    options: ProjectBuildRequest,
    test_options: RunTestOptions,
    invocation: InvocationContext,
    cancellation_token: CancellationToken,
}

impl RunTestCommand {
    #[must_use]
    pub fn new(
        options: ProjectBuildRequest,
        test_options: RunTestOptions,
        invocation: InvocationContext,
        cancellation_token: CancellationToken,
    ) -> Self {
        Self {
            options,
            test_options,
            invocation,
            cancellation_token,
        }
    }

    /// # Errors
    ///
    /// Returns an error if the clean-slate build graph cannot be resolved or `JUnit` execution fails.
    pub fn invoke(self) -> eyre::Result<()> {
        super::engine::invoke_run_test(
            &self.options,
            &self.invocation,
            &self.test_options,
            &self.cancellation_token,
        )
    }
}
