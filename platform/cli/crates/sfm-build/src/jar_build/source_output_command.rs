use super::InvocationContext;
use super::SourceOutputOptions;
use crate::cancellation::CancellationToken;
use std::io::Write;

#[derive(Debug)]
pub struct SourceOutputCommand {
    options: SourceOutputOptions,
    invocation: InvocationContext,
    cancellation_token: CancellationToken,
}

impl SourceOutputCommand {
    #[must_use]
    pub fn new(
        options: SourceOutputOptions,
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
    /// Returns an error if transformed sources cannot be materialized or their paths cannot be written.
    pub fn invoke(self, output: &mut (impl Write + Send)) -> eyre::Result<()> {
        super::engine::invoke_source_outputs(
            &self.options,
            &self.invocation,
            &self.cancellation_token,
            output,
        )
    }
}
