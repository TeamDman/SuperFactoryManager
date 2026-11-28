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

    /// Returns the rendered body text when this template has only header/reference
    /// directives and no body conditionals, cases, JSON patches, or interpolations.
    /// Such templates produce identical bytes across every projection that includes them.
    pub(super) fn static_body_text(&self) -> Option<String> {
        if self.base64_output {
            return None;
        }
        let mut text = String::new();
        let mut trim_newline = false;
        let mut crlf = false;
        for (_, instruction) in &self.instructions {
            match instruction {
                Instruction::Text(chunk) => {
                    if chunk.contains(INTERPOLATION_PREFIX) {
                        return None;
                    }
                    text.push_str(chunk);
                }
                Instruction::Reference(_) => {}
                Instruction::NoFinalNewline => trim_newline = true,
                Instruction::Crlf => crlf = true,
                Instruction::If(_)
                | Instruction::Elsif(_)
                | Instruction::Case(_)
                | Instruction::When(_)
                | Instruction::Else
                | Instruction::End
                | Instruction::JsonPatch => return None,
            }
        }
        if trim_newline && text.ends_with('\n') {
            text.pop();
            if text.ends_with('\r') {
                text.pop();
            }
        }
        if crlf {
            text = text.replace("\r\n", "\n").replace('\n', "\r\n");
        }
        Some(text)
    }

    /// Computes a compact memoization key capturing every condition and case
    /// selector referenced by this template's body. Returns `None` if the body
    /// uses interpolations, JSON patches, base64 output, or any unbound variable
    /// (falling back to full rendering and exact line-numbered error reporting).
    pub(super) fn body_memoization_key(&self, bindings: &Bindings) -> Option<Vec<u8>> {
        if self.base64_output {
            return None;
        }
        let mut case_selectors = Vec::new();
        for (_, instruction) in &self.instructions {
            match instruction {
                Instruction::JsonPatch => return None,
                Instruction::Text(chunk) if chunk.contains(INTERPOLATION_PREFIX) => return None,
                Instruction::Case(selector) => {
                    if !case_selectors.contains(&selector.as_str()) {
                        case_selectors.push(selector.as_str());
                    }
                }
                _ => {}
            }
        }
        let mut key = Vec::with_capacity(self.referenced_conditions.len() + case_selectors.len() * 16);
        for condition in self.referenced_conditions.keys() {
            let value = bindings.boolean(condition).ok()?;
            key.push(u8::from(value));
        }
        for selector in case_selectors {
            let value = bindings.string(selector).ok()?;
            key.extend_from_slice(&(value.len() as u32).to_le_bytes());
            key.extend_from_slice(value.as_bytes());
        }
        Some(key)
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

#[cfg(test)]
mod tests {
    use super::super::PreparedSource;
    use crate::sfm_template::Bindings;
    use facet::Facet;
    use std::collections::BTreeMap;

    #[derive(Facet)]
    struct TestBindings {
        features: BTreeMap<String, bool>,
        targets: BTreeMap<String, bool>,
        minecraft_version: String,
        mod_version: String,
    }

    fn make_bindings(booleans: &[(&str, bool)], mc: &str, mod_ver: &str) -> Bindings {
        let mut features = BTreeMap::new();
        let mut targets = BTreeMap::new();
        for (key, value) in booleans {
            if let Some(name) = key.strip_prefix("features.") {
                features.insert((*name).to_owned(), *value);
            } else if let Some(name) = key.strip_prefix("targets.") {
                targets.insert((*name).to_owned(), *value);
            }
        }
        Bindings::reflect(&TestBindings {
            features,
            targets,
            minecraft_version: mc.to_owned(),
            mod_version: mod_ver.to_owned(),
        })
        .unwrap()
    }

    #[test]
    fn static_body_text_matches_render_for_header_only_and_formatting_directives() {
        let source = "{% project_file_if targets.forge %}\n{% line_endings crlf %}\n{% no_final_newline %}\npublic class Demo {}\n";
        let prepared = PreparedSource::parse(source).unwrap();
        let bindings = make_bindings(&[("targets.forge", true)], "1.19.2", "4.35.0");
        assert_eq!(
            prepared.static_body().as_deref(),
            Some(prepared.render(&bindings).unwrap().as_str())
        );
    }

    #[test]
    fn static_body_text_returns_none_for_conditionals_cases_interpolations_and_json_patch() {
        let cases = [
            "{% if targets.forge %}\nA\n{% endif %}\n",
            "{% case minecraft_version %}\n{% when \"1.19.2\" %}\nA\n{% endcase %}\n",
            "version = @@sfm.mod_version@@\n",
            "{% json_patch %}\n{}\n",
        ];
        for source in cases {
            let prepared = PreparedSource::parse(source).unwrap();
            assert!(
                prepared.static_body().is_none(),
                "expected static_body() == None for {source:?}"
            );
        }
    }

    #[test]
    fn body_memoization_key_distinguishes_all_referenced_conditions_and_cases_and_bypasses_dynamic_templates() {
        let source = "{% if targets.forge %}\nF\n{% elsif features.extra %}\nE\n{% endif %}\n{% case minecraft_version %}\n{% when \"1.19.2\" %}\n192\n{% else %}\nother\n{% endcase %}\n";
        let prepared = PreparedSource::parse(source).unwrap();
        let mut seen = BTreeMap::new();
        for forge in [false, true] {
            for extra in [false, true] {
                for mc in ["1.19.2", "1.20.1", "1.21.1"] {
                    let bindings = make_bindings(
                        &[("targets.forge", forge), ("features.extra", extra)],
                        mc,
                        "4.35.0",
                    );
                    let key = prepared.body_memoization_key(&bindings).unwrap();
                    let rendered = prepared.render(&bindings).unwrap();
                    if let Some(prev) = seen.insert(key, rendered.clone()) {
                        assert_eq!(prev, rendered);
                    }
                }
            }
        }
        // Unbound condition falls back to None so full render reports line-numbered error.
        let missing = make_bindings(&[("targets.forge", true)], "1.19.2", "4.35.0");
        assert!(prepared.body_memoization_key(&missing).is_none());
        assert!(prepared.render(&missing).is_err());

        // Interpolation bypasses memoization.
        let interp = PreparedSource::parse("v=@@sfm.mod_version@@\n").unwrap();
        let b = make_bindings(&[], "1.19.2", "4.35.0");
        assert!(interp.body_memoization_key(&b).is_none());
    }
}
