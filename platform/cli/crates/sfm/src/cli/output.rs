mod cli_output_value;
mod facet_cli_output;
mod output_format;
mod silent_cli_output;
mod structured_json_cli_output;

use cli_output_value::CliOutputValue;
use core::fmt::Debug;
use core::fmt::Formatter;
use core::fmt::Result as FmtResult;
use eyre::Context as _;
use facet::Facet;
use facet_cli_output::FacetCliOutput;
pub use output_format::OutputFormat;
use silent_cli_output::SilentCliOutput;
use std::io::IsTerminal as _;
use std::io::Write;
use std::io::stdout as io_stdout;
use structured_json_cli_output::StructuredJsonCliOutput;

/// A command result whose presentation is selected once at the CLI boundary.
pub struct CliOutput {
    value: Option<Box<dyn CliOutputValue>>,
    exit_code: u8,
}

impl Debug for CliOutput {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct("CliOutput")
            .field("has_value", &self.value.is_some())
            .field("exit_code", &self.exit_code)
            .finish()
    }
}

impl CliOutput {
    /// A streaming command already wrote its complete protocol output.
    #[must_use]
    pub fn silent(exit_code: u8) -> Self {
        Self {
            value: Some(Box::new(SilentCliOutput)),
            exit_code,
        }
    }

    /// Build one output whose JSON surface is an already-versioned object.
    ///
    /// # Errors
    ///
    /// Returns an error when `json` is not one complete JSON object.
    pub fn structured_json(json: String, text: String, exit_code: u8) -> eyre::Result<Self> {
        let trimmed = json.trim();
        eyre::ensure!(
            trimmed.starts_with('{') && trimmed.ends_with('}'),
            "structured command JSON must be an object"
        );
        let _: facet_json::RawJson<'_> = facet_json::from_str_borrowed(trimmed)
            .wrap_err("structured command JSON is malformed")?;
        Ok(Self {
            value: Some(Box::new(StructuredJsonCliOutput { json, text })),
            exit_code,
        })
    }

    /// Return a result for a legacy command that already owns its output.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            value: None,
            exit_code: 0,
        }
    }

    /// Return a typed value to be rendered at the top-level CLI boundary.
    #[must_use]
    pub fn facet<T>(value: T) -> Self
    where
        T: Facet<'static> + 'static,
    {
        Self::facet_with_status(value, 0)
    }

    /// Return a typed value with a report-specific CSV projection.
    #[must_use]
    pub fn facet_with_csv<T>(value: T, csv_renderer: fn(&T) -> eyre::Result<String>) -> Self
    where
        T: Facet<'static> + 'static,
    {
        Self::facet_with_csv_and_status(value, csv_renderer, 0)
    }

    #[must_use]
    pub fn facet_with_status<T>(value: T, exit_code: u8) -> Self
    where
        T: Facet<'static> + 'static,
    {
        Self {
            value: Some(Box::new(FacetCliOutput {
                value,
                csv_renderer: None,
            })),
            exit_code,
        }
    }

    #[must_use]
    pub fn facet_with_csv_and_status<T>(
        value: T,
        csv_renderer: fn(&T) -> eyre::Result<String>,
        exit_code: u8,
    ) -> Self
    where
        T: Facet<'static> + 'static,
    {
        Self {
            value: Some(Box::new(FacetCliOutput {
                value,
                csv_renderer: Some(csv_renderer),
            })),
            exit_code,
        }
    }

    #[must_use]
    pub const fn exit_code(&self) -> u8 {
        self.exit_code
    }

    /// Render this output without writing it. This is the scenario/test capture seam.
    ///
    /// # Errors
    ///
    /// Returns an error when the selected serializer cannot represent the value.
    pub fn render(
        &self,
        requested_format: Option<OutputFormat>,
        stdout_is_terminal: bool,
    ) -> eyre::Result<Option<String>> {
        let Some(output) = &self.value else {
            return Ok(None);
        };
        let format = requested_format.unwrap_or(if stdout_is_terminal {
            OutputFormat::Text
        } else {
            OutputFormat::Json
        });
        output.render(format, stdout_is_terminal).map(Some)
    }

    /// Render this output and write it to stdout exactly once.
    ///
    /// # Errors
    ///
    /// Returns an error when rendering or writing stdout fails.
    pub fn emit(self, requested_format: Option<OutputFormat>) -> eyre::Result<()> {
        let stdout_is_terminal = io_stdout().is_terminal();
        let mut stdout = io_stdout().lock();
        self.emit_to(&mut stdout, requested_format, stdout_is_terminal)
    }

    /// Render this output into an explicit writer.
    ///
    /// # Errors
    ///
    /// Returns an error when rendering or writing fails.
    pub fn emit_to(
        &self,
        writer: &mut impl Write,
        requested_format: Option<OutputFormat>,
        stdout_is_terminal: bool,
    ) -> eyre::Result<()> {
        let Some(rendered) = self.render(requested_format, stdout_is_terminal)? else {
            return Ok(());
        };
        if rendered.is_empty() {
            return Ok(());
        }
        writer
            .write_all(rendered.as_bytes())
            .wrap_err("failed to write command output")?;
        if !rendered.ends_with('\n') {
            writer
                .write_all(b"\n")
                .wrap_err("failed to terminate command output")?;
        }
        writer.flush().wrap_err("failed to flush command output")
    }
}

impl Default for CliOutput {
    fn default() -> Self {
        Self::none()
    }
}

#[cfg(test)]
mod tests {
    use super::CliOutput;
    use super::OutputFormat;
    use facet::Facet;

    #[derive(Facet)]
    struct ExampleOutput {
        name: String,
        count: u32,
    }

    fn example() -> CliOutput {
        CliOutput::facet(ExampleOutput {
            name: "example".to_owned(),
            count: 2,
        })
    }

    #[test]
    fn cli_output_defaults_to_text_for_terminals_and_json_for_redirects() {
        let terminal = example().render(None, true).expect("terminal rendering");
        let redirected = example().render(None, false).expect("redirected rendering");

        assert!(terminal.expect("typed output").contains("example"));
        assert!(redirected.expect("typed output").starts_with('{'));
    }

    #[test]
    fn cli_output_supports_all_explicit_formats() {
        for format in [OutputFormat::Text, OutputFormat::Json, OutputFormat::Csv] {
            let rendered = example()
                .render(Some(format), false)
                .expect("explicit rendering")
                .expect("typed output");
            assert!(rendered.contains("example"));
        }
    }

    #[test]
    fn cli_output_none_writes_no_bytes() {
        let mut bytes = Vec::new();
        CliOutput::none()
            .emit_to(&mut bytes, Some(OutputFormat::Json), false)
            .expect("no output should succeed");
        assert_eq!(bytes.len(), 0);
    }

    #[test]
    fn cli_output_preserves_typed_nonzero_status() {
        let output = CliOutput::facet_with_status(
            ExampleOutput {
                name: "missing".to_owned(),
                count: 0,
            },
            2,
        );
        assert_eq!(output.exit_code(), 2);
        assert!(
            output
                .render(Some(OutputFormat::Json), false)
                .expect("render")
                .expect("typed")
                .contains("missing")
        );
    }

    #[test]
    fn mutation_csv_exposes_unsupported_outcome_and_public_status() {
        use sfm_java_analysis::java_analysis::SymbolMutationUnsupportedOutput;
        let report = SymbolMutationUnsupportedOutput::new("rename", "example.A", "RenamedA");
        let csv = CliOutput::facet_with_status(report, 4)
            .render(Some(OutputFormat::Csv), false)
            .expect("mutation CSV rendering")
            .expect("typed mutation output");
        assert!(csv.contains("unsupported,4"));
    }

    #[test]
    fn structured_packet_output_has_stable_text_and_direct_json_surfaces() {
        let json = r#"{"schema":"sfm.packet.list/1","entries":[]}"#;
        let text = "packet-action: list\nschema: sfm.packet.list/1";
        let output = CliOutput::structured_json(json.to_owned(), text.to_owned(), 0)
            .expect("valid structured JSON");
        assert_eq!(
            output
                .render(Some(OutputFormat::Json), false)
                .expect("JSON")
                .as_deref(),
            Some(json)
        );
        assert_eq!(
            output
                .render(Some(OutputFormat::Text), false)
                .expect("text")
                .as_deref(),
            Some(text)
        );
        drop(output.render(Some(OutputFormat::Csv), false).unwrap_err());
    }

    #[test]
    fn structured_packet_output_rejects_invalid_json() {
        let error = CliOutput::structured_json("not-json".to_owned(), "text".to_owned(), 0)
            .expect_err("structured output requires an object");
        assert_eq!(
            error.to_string(),
            "structured command JSON must be an object"
        );
    }

    #[test]
    fn streaming_output_has_no_pretty_or_csv_footer() {
        for format in [OutputFormat::Text, OutputFormat::Json, OutputFormat::Csv] {
            let report = CliOutput::silent(1);
            assert_eq!(
                report
                    .render(Some(format), true)
                    .expect("silent output")
                    .as_deref(),
                Some("")
            );
            let mut bytes = Vec::new();
            report
                .emit_to(&mut bytes, Some(format), true)
                .expect("silent output");
            assert_eq!(bytes.len(), 0);
        }
        assert_eq!(CliOutput::silent(1).exit_code(), 1);
    }
}
