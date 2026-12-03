use super::BuildRequest;
use super::InvocationContext;
use crate::cancellation::CancellationToken;

#[derive(Debug)]
pub struct BuildCommand {
    options: BuildRequest,
    invocation: InvocationContext,
    cancellation_token: CancellationToken,
}

impl BuildCommand {
    #[must_use]
    pub fn new(
        options: BuildRequest,
        invocation: InvocationContext,
        cancellation_token: CancellationToken,
    ) -> Self {
        Self {
            options,
            invocation,
            cancellation_token,
        }
    }

    /// # Errors
    ///
    /// Returns an error if the clean-slate build graph cannot be resolved or executed.
    pub fn invoke(self) -> eyre::Result<()> {
        super::engine::invoke_build(&self.options, &self.invocation, &self.cancellation_token)
    }
}
