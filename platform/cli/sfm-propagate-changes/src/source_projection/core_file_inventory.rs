//! Same-path project files and their projection guards, discovered once per inventory.

use super::context::ProjectionContext;
use super::core_inputs::MAX_CORE_FILE_BYTES;
use super::directive_scanner::ProjectFileCondition;
use super::directive_scanner::is_project_file_condition;
use super::directive_scanner::project_file_condition;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs::File;
use std::io::BufRead as _;
use std::io::BufReader;
use std::io::Read as _;
use std::path::Path;
use std::str::from_utf8;

#[derive(Clone, Debug, Default, Eq, Facet, PartialEq)]
pub struct CoreFileInventory {
    pub(crate) paths: BTreeSet<String>,
    file_conditions: BTreeMap<String, Vec<ProjectFileCondition>>,
    text_templates: BTreeSet<String>,
}

impl CoreFileInventory {
    #[cfg(test)]
    pub(crate) fn from_paths(paths: impl IntoIterator<Item = String>) -> Self {
        Self {
            paths: paths.into_iter().collect(),
            ..Self::default()
        }
    }

    /// Discover only the project outputs needed for a scoped recipe or source preview.
    ///
    /// # Errors
    ///
    /// Rejects missing files, unsafe paths and malformed membership directives.
    pub(crate) fn discover_paths(
        core: &Path,
        paths: impl IntoIterator<Item = String>,
    ) -> Result<Self> {
        let root = super::core_inputs::checked_core_root(core)?;
        let mut inventory = Self::default();
        for relative in paths {
            super::core_inputs::validate_output_path(&relative)?;
            ensure!(
                is_discoverable(&relative),
                "private variant is not a project path: {relative}"
            );
            let path = super::candidate_lock::checked_file(&root, &relative)?;
            let file = super::core_inputs::open_core_file(&path, &relative)?;
            inventory.discover_file(relative, file)?;
        }
        Ok(inventory)
    }

    pub(super) fn identity(&self) -> Result<String> {
        Ok(super::provenance::sha256(
            facet_json::to_string(self)?.as_bytes(),
        ))
    }

    pub(super) fn discover_file(&mut self, path: String, file: File) -> Result<()> {
        let mut reader = BufReader::new(file.take(MAX_CORE_FILE_BYTES + 1));
        let mut conditions = Vec::new();
        if Path::new(&path)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("java"))
        {
            // Java bodies already enter the renderer. Only leading file
            // conditions contribute new information to discovery.
            let mut header_bytes = 0;
            loop {
                let prefix = reader.fill_buf()?;
                let prefix = if header_bytes == 0 {
                    prefix.strip_prefix(b"\xef\xbb\xbf").unwrap_or(prefix)
                } else {
                    prefix
                };
                if !prefix.starts_with(b"{%") {
                    break;
                }
                let mut line = Vec::new();
                reader.read_until(b'\n', &mut line)?;
                header_bytes += line.len() as u64;
                ensure!(header_bytes <= MAX_CORE_FILE_BYTES, "oversized file header");
                let Ok(text) = from_utf8(&line) else { break };
                let text = text.trim_start_matches('\u{feff}');
                if !is_project_file_condition(text) {
                    break;
                }
                conditions.push(project_file_condition(text, conditions.len() + 1)?);
            }
        } else if !reader.fill_buf()?.contains(&0) {
            let mut body = Vec::new();
            reader.read_to_end(&mut body)?;
            ensure!(
                body.len() as u64 <= MAX_CORE_FILE_BYTES,
                "oversized project file"
            );
            if !body.contains(&0)
                && let Ok(text) = from_utf8(&body)
            {
                let text = text.strip_prefix('\u{feff}').unwrap_or(text);
                for (i, line) in text
                    .lines()
                    .take_while(|line| is_project_file_condition(line))
                    .enumerate()
                {
                    conditions.push(project_file_condition(line, i + 1)?);
                }
                if text.lines().any(|line| {
                    let line = line.trim_start();
                    line.starts_with("{%") || line.starts_with("\\{%")
                }) {
                    self.text_templates.insert(path.clone());
                }
            }
        }
        if !conditions.is_empty() {
            self.file_conditions.insert(path.clone(), conditions);
        }
        self.paths.insert(path);
        Ok(())
    }

    pub(super) fn includes(&self, input: &str, context: &ProjectionContext) -> Result<bool> {
        self.file_conditions
            .get(input)
            .map_or(Ok(true), |conditions| {
                file_is_selected(conditions, context)
                    .wrap_err_with(|| format!("invalid membership in `{input}`"))
            })
    }

    pub(super) fn is_template(&self, input: &str) -> bool {
        self.text_templates.contains(input) || self.file_conditions.contains_key(input)
    }

    pub(super) fn has_file_condition(&self, input: &str) -> bool {
        self.file_conditions.contains_key(input)
    }
}

/// Legacy variant stores are outside the mirrored project tree.
pub(super) fn is_discoverable(path: &str) -> bool {
    !matches!(path.split('/').next(), Some("build" | "assets"))
}

/// The directive scanner has validated each expression. liquid-lib evaluates
/// each `and` group before `or`. Check all names even in an inactive group.
pub(super) fn file_is_selected(
    conditions: &[ProjectFileCondition],
    context: &ProjectionContext,
) -> Result<bool> {
    let mut included = true;
    for condition in conditions {
        let mut any_group = false;
        let mut group = true;
        for token in condition.expression.split_whitespace() {
            match token {
                "and" => {}
                "or" => {
                    any_group |= group;
                    group = true;
                }
                name => group &= context.condition(name)?,
            }
        }
        included &= (any_group || group) != condition.unless;
    }
    Ok(included)
}
