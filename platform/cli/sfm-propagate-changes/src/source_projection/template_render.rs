//! Execute the scanner's validated control flow for one projection.

use super::directive_scanner::Instruction;
use super::directive_scanner::ScannedTemplate;
use super::json_patch::render_json_patches;
use super::source_reference::SourceReference;
use crate::sfm_template::Bindings;
use crate::sfm_template::Condition;
use crate::sfm_template::INTERPOLATION_PREFIX;
use eyre::Result;
use eyre::WrapErr;
use eyre::eyre;

/// Each nested block remembers whether its enclosing branch was selected.
struct Branch<'a> {
    parent_active: bool,
    matched: bool,
    selector: Option<&'a str>,
}

impl Branch<'_> {
    fn select(&mut self, matches: bool) -> bool {
        let selected = self.parent_active && !self.matched && matches;
        self.matched |= matches;
        selected
    }
}

enum Output<'a> {
    Source(&'a mut String),
    References(&'a mut Vec<SourceReference>),
}

impl ScannedTemplate {
    pub(super) fn render(&self, bindings: &Bindings) -> Result<String> {
        let mut text = String::new();
        self.execute(bindings, Output::Source(&mut text))?;
        Ok(text)
    }

    pub(super) fn active_references(&self, bindings: &Bindings) -> Result<Vec<SourceReference>> {
        let mut references = Vec::new();
        self.execute(bindings, Output::References(&mut references))?;
        Ok(references)
    }

    fn execute(&self, bindings: &Bindings, mut output: Output<'_>) -> Result<()> {
        let mut blocks = Vec::new();
        let mut active = true;
        let mut trim_newline = false;
        let mut crlf = false;
        let mut patch_sections = Vec::new();
        for (line, instruction) in &self.instructions {
            match instruction {
                Instruction::If(condition) => {
                    let matched = evaluate(condition, bindings, *line)?;
                    blocks.push(Branch {
                        parent_active: active,
                        matched,
                        selector: None,
                    });
                    active &= matched;
                }
                Instruction::Case(selector) => {
                    let value = bindings.string(selector).wrap_err_with(|| format!(
                        "line {line}: projection case selector '{selector}' is absent or not a string"
                    ))?;
                    blocks.push(Branch {
                        parent_active: active,
                        matched: false,
                        selector: Some(value),
                    });
                    active = false;
                }
                Instruction::Elsif(condition) => {
                    let matched = evaluate(condition, bindings, *line)?;
                    active = current_branch(&mut blocks, *line)?.select(matched);
                }
                Instruction::When(values) => {
                    let block = current_branch(&mut blocks, *line)?;
                    let selector = block
                        .selector
                        .ok_or_else(|| eyre!("line {line}: when outside a case"))?;
                    active = block.select(values.iter().any(|value| value == selector));
                }
                Instruction::Else => active = current_branch(&mut blocks, *line)?.select(true),
                Instruction::End => {
                    active = blocks
                        .pop()
                        .ok_or_else(|| eyre!("line {line}: unmatched block end"))?
                        .parent_active;
                }
                Instruction::NoFinalNewline => trim_newline |= active,
                Instruction::Crlf => crlf |= active,
                Instruction::JsonPatch => {
                    if active && let Output::Source(text) = &output {
                        patch_sections.push((*line, text.len()));
                    }
                }
                Instruction::Reference(reference) => {
                    if active && let Output::References(references) = &mut output {
                        references.push(reference.clone());
                    }
                }
                Instruction::Text(chunk) => {
                    if let Output::Source(text) = &mut output {
                        if chunk.contains(INTERPOLATION_PREFIX) {
                            // Unknown metadata is an error even in an unselected source branch.
                            let value = bindings.interpolate(chunk)?;
                            if active {
                                text.push_str(&value);
                            }
                        } else if active {
                            text.push_str(chunk);
                        }
                    }
                }
            }
        }
        if let Output::Source(text) = output {
            if !patch_sections.is_empty() {
                *text = render_json_patches(text, &patch_sections)?;
            }
            if trim_newline && text.ends_with('\n') {
                text.pop();
                if text.ends_with('\r') {
                    text.pop();
                }
            }
            if crlf {
                *text = text.replace("\r\n", "\n").replace('\n', "\r\n");
            }
        }
        Ok(())
    }
}

fn evaluate(condition: &Condition, bindings: &Bindings, line: usize) -> Result<bool> {
    condition
        .evaluate(bindings)
        .map_err(|error| eyre!("line {line}: {error}"))
}

fn current_branch<'a, 'b>(blocks: &'a mut [Branch<'b>], line: usize) -> Result<&'a mut Branch<'b>> {
    blocks
        .last_mut()
        .ok_or_else(|| eyre!("line {line}: unmatched branch"))
}
