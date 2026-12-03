use super::selection_rule::SelectionRule;
use eyre::Result;
use eyre::ensure;
use std::fmt::Write as _;

pub(super) fn emit_text_rule(rule: &SelectionRule<String>, output: &mut String) -> Result<()> {
    match rule {
        SelectionRule::Value(text) => output.push_str(&escape_opaque_text(text)?),
        SelectionRule::Feature {
            feature,
            enabled,
            disabled,
        } => {
            writeln!(output, "{{% if features.{feature} %}}")?;
            emit_text_rule(enabled, output)?;
            output.push_str("{% else %}\n");
            emit_text_rule(disabled, output)?;
            output.push_str("{% endif %}\n");
        }
        SelectionRule::MinecraftVersion { cases } => {
            output.push_str("{% case minecraft_version %}\n");
            for case in cases {
                let alternatives = case
                    .minecraft_versions
                    .iter()
                    .map(|version| format!("'{version}'"))
                    .collect::<Vec<_>>()
                    .join(", ");
                writeln!(output, "{{% when {alternatives} %}}")?;
                emit_text_rule(&case.rule, output)?;
            }
            output.push_str("{% endcase %}\n");
        }
    }
    Ok(())
}

pub(super) fn escape_opaque_text(text: &str) -> Result<String> {
    let mut output = String::new();
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        ensure!(
            !trimmed.starts_with("\\{%"),
            "literal escaped directive text requires explicit authoring review"
        );
        if trimmed.starts_with("{%") {
            let prefix = line.len() - trimmed.len();
            output.push_str(&line[..prefix]);
            output.push('\\');
            output.push_str(trimmed);
        } else {
            output.push_str(line);
        }
    }
    Ok(output)
}
