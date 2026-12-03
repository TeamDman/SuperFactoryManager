use super::OutputFormat;
use super::cli_output_value::CliOutputValue;

pub(super) struct SilentCliOutput;

impl CliOutputValue for SilentCliOutput {
    fn render(&self, _format: OutputFormat, _stdout_is_terminal: bool) -> eyre::Result<String> {
        Ok(String::new())
    }
}
