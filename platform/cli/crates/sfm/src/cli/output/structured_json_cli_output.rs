use super::OutputFormat;
use super::cli_output_value::CliOutputValue;

pub(super) struct StructuredJsonCliOutput {
    pub(super) json: String,
    pub(super) text: String,
}

impl CliOutputValue for StructuredJsonCliOutput {
    fn render(&self, format: OutputFormat, _stdout_is_terminal: bool) -> eyre::Result<String> {
        match format {
            OutputFormat::Text => Ok(self.text.clone()),
            OutputFormat::Json => Ok(self.json.clone()),
            OutputFormat::Csv => {
                eyre::bail!("CSV output is not supported for structured packet results");
            }
        }
    }
}
