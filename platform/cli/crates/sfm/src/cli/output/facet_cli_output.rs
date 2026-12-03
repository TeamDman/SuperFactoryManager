use super::OutputFormat;
use super::cli_output_value::CliOutputValue;
use eyre::Context as _;
use facet::Facet;
use facet_pretty::ColorMode;
use facet_pretty::PrettyPrinter;

pub(super) struct FacetCliOutput<T> {
    pub(super) value: T,
    pub(super) csv_renderer: Option<fn(&T) -> eyre::Result<String>>,
}

impl<T> CliOutputValue for FacetCliOutput<T>
where
    T: Facet<'static> + 'static,
{
    fn render(&self, format: OutputFormat, stdout_is_terminal: bool) -> eyre::Result<String> {
        match format {
            OutputFormat::Text => Ok(PrettyPrinter::new()
                .with_colors(if stdout_is_terminal {
                    ColorMode::Always
                } else {
                    ColorMode::Never
                })
                .format(&self.value)),
            OutputFormat::Json => facet_json::to_string_pretty(&self.value)
                .wrap_err("failed to serialize command output as JSON"),
            OutputFormat::Csv => self.csv_renderer.map_or_else(
                || {
                    facet_csv::to_string(&self.value)
                        .wrap_err("failed to serialize command output as CSV")
                },
                |render| render(&self.value),
            ),
        }
    }
}
