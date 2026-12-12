//! Same-path project files and their projection guards, discovered once per inventory.

use super::core_inputs::MAX_CORE_FILE_BYTES;
use super::directive_scanner::ProjectFileDirective;
use super::directive_scanner::is_file_header;
use super::directive_scanner::is_project_file_directive;
use super::directive_scanner::project_file_directive;
use crate::sfm_template::Bindings;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::io::BufRead as _;
use std::io::BufReader;
use std::io::Read;
use std::path::Path;
use std::str::from_utf8;

#[derive(Clone, Debug, Default, Eq, Facet, PartialEq)]
pub struct CoreFileInventory {
    pub paths: BTreeSet<String>,
    file_directives: BTreeMap<String, Vec<ProjectFileDirective>>,
    path_owners: BTreeMap<String, String>,
    text_templates: BTreeSet<String>,
}

impl CoreFileInventory {
    #[cfg(test)]
    pub fn from_paths(paths: impl IntoIterator<Item = String>) -> Self {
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
    pub fn discover_paths(core: &Path, paths: impl IntoIterator<Item = String>) -> Result<Self> {
        let root = super::core_inputs::checked_core_root(core)?;
        let mut inventory = Self::default();
        for relative in paths {
            super::core_inputs::validate_output_path(&relative)?;
            let path = super::checked_path::checked_file(&root, &relative)?;
            let file = super::core_inputs::open_core_file(&path, &relative)?;
            inventory.discover_file(relative, file)?;
        }
        Ok(inventory)
    }

    ///
    /// # Errors
    /// Fails if the inventory cannot be serialized.
    pub fn identity(&self) -> Result<String> {
        Ok(super::provenance::sha256(
            facet_json::to_string(self)?.as_bytes(),
        ))
    }

    ///
    /// # Errors
    /// Fails when the supplied source cannot be read or scanned.
    pub fn discover_file(&mut self, path: String, file: impl Read) -> Result<()> {
        let (directives, is_text_template) = Self::scan_file_metadata(&path, file)?;
        self.record_discovered_file(path, directives, is_text_template)
    }

    pub(super) fn scan_file_metadata(
        path: &str,
        file: impl Read,
    ) -> Result<(Vec<ProjectFileDirective>, bool)> {
        let mut reader = BufReader::new(file.take(MAX_CORE_FILE_BYTES + 1));
        let mut directives = Vec::new();
        let mut is_text_template = false;
        if Path::new(path)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("java"))
        {
            // Java bodies already enter the renderer. Only leading file
            // directives contribute new information to discovery.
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
                if !is_project_file_directive(text) {
                    break;
                }
                directives.push(project_file_directive(text, directives.len() + 1)?);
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
                    .take_while(|line| is_file_header(line))
                    .enumerate()
                    .filter(|(_, line)| is_project_file_directive(line))
                {
                    directives.push(project_file_directive(line, i + 1)?);
                }
                if super::directive_scanner::contains_directive(text) {
                    is_text_template = true;
                }
            }
        }
        Ok((directives, is_text_template))
    }

    pub(super) fn record_discovered_file(
        &mut self,
        path: String,
        directives: Vec<ProjectFileDirective>,
        is_text_template: bool,
    ) -> Result<()> {
        if is_text_template {
            self.text_templates.insert(path.clone());
        }
        for output in directives
            .iter()
            .filter_map(|directive| directive.output.as_ref())
        {
            if let Some(previous) = self.path_owners.insert(output.clone(), path.clone()) {
                ensure!(
                    previous == path,
                    "project files `{previous}` and `{path}` both claim output `{output}`"
                );
            }
        }
        if !directives.is_empty() {
            self.file_directives.insert(path.clone(), directives);
        }
        self.paths.insert(path);
        Ok(())
    }

    pub(super) fn file_header(&self, path: &str) -> &[ProjectFileDirective] {
        self.file_directives.get(path).map_or(&[], Vec::as_slice)
    }

    pub(super) fn file_decision(
        &self,
        input: &str,
        bindings: &Bindings,
    ) -> Result<FileDecision<'_>> {
        evaluate_file_directives(
            self.file_directives.get(input).map_or(&[], Vec::as_slice),
            bindings,
        )
        .wrap_err_with(|| format!("invalid file directives in `{input}`"))
    }

    pub fn path_rule_owner(&self, output: &str) -> Option<&str> {
        self.path_owners.get(output).map(String::as_str)
    }

    pub(super) fn path_rule_outputs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.path_owners
            .iter()
            .map(|(output, input)| (output.as_str(), input.as_str()))
    }

    pub(super) fn is_template(&self, input: &str) -> bool {
        self.text_templates.contains(input) || self.file_directives.contains_key(input)
    }
}

pub(super) struct FileDecision<'a> {
    pub(super) included: bool,
    pub(super) output: Option<&'a str>,
}

/// Check every registered name, including inactive groups and omitted files.
pub(super) fn evaluate_file_directives<'a>(
    directives: &'a [ProjectFileDirective],
    bindings: &Bindings,
) -> Result<FileDecision<'a>> {
    let mut included = true;
    let mut output = None;
    for directive in directives {
        let matched = directive.expression.evaluate(bindings)? != directive.unless;
        if let Some(destination) = directive.output.as_deref() {
            if matched {
                ensure!(
                    output.replace(destination).is_none(),
                    "more than one project file path directive matches this projection"
                );
            }
        } else {
            included &= matched;
        }
    }
    Ok(FileDecision { included, output })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persisted_file_guards_preserve_inventory_bytes_and_selection() -> Result<()> {
        let mut inventory = CoreFileInventory::default();
        inventory.discover_file(
            "file.txt".to_owned(),
            &b"{% project_file_if features.a  or !features.b %}\n{% project_file_path_unless features.b 'old.txt' %}\nbody"[..],
        )?;
        let historical = concat!(
            r#"{"paths":["file.txt"],"file_directives":{"file.txt":["#,
            r#"{"expression":"features.a  or !features.b","unless":false,"output":null},"#,
            r#"{"expression":"features.b","unless":true,"output":"old.txt"}]},"#,
            r#""path_owners":{"old.txt":"file.txt"},"text_templates":["file.txt"]}"#,
        );
        assert_eq!(facet_json::to_string(&inventory)?, historical);
        let restored: CoreFileInventory = facet_json::from_str(historical)?;
        assert_eq!(restored, inventory);
        for (a, b, included, output) in [
            (true, true, true, None),
            (false, true, false, None),
            (false, false, true, Some("old.txt")),
        ] {
            let flags = BTreeMap::from([("features", BTreeMap::from([("a", a), ("b", b)]))]);
            let decision = restored.file_decision("file.txt", &Bindings::reflect(&flags)?)?;
            assert_eq!((decision.included, decision.output), (included, output));
        }
        let broken = historical.replace("features.a  or !features.b", "features.a and");
        facet_json::from_str::<CoreFileInventory>(&broken).unwrap_err();
        Ok(())
    }
}
