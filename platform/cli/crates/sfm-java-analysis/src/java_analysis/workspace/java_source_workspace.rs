use super::super::JavaAnalysisContextOutput;
use super::super::JavaAnalysisDiagnosticOutput;
use super::super::JdkSourceDomainState;
use super::java_source_file::JavaSourceFile;
use super::java_source_root_authority::JavaSourceRootAuthority;
use super::source_paths::normalize_requested_source_path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JavaSourceWorkspace {
    pub context: JavaAnalysisContextOutput,
    /// Ordered identically to `context.source_roots`.
    pub root_authorities: Vec<JavaSourceRootAuthority>,
    pub files: Vec<JavaSourceFile>,
    pub diagnostics: Vec<JavaAnalysisDiagnosticOutput>,
    /// Stable lockfile identities only. These are evidence for branch-mode
    /// resolution, not an instruction to acquire or build missing artifacts.
    pub classpath_entries: Vec<String>,
    pub(crate) jdk_sources: JdkSourceDomainState,
}

impl JavaSourceWorkspace {
    #[must_use]
    pub fn is_visible(&self, from: &str, target: &str) -> bool {
        self.context
            .source_sets
            .iter()
            .find(|source_set| source_set.id == from)
            .is_some_and(|source_set| {
                source_set
                    .visible_source_sets
                    .iter()
                    .any(|visible| visible == target)
            })
    }

    /// Resolve a source without joining caller text onto a filesystem root.
    /// Exact report paths win; otherwise a unique root-relative path is
    /// accepted.
    ///
    /// # Errors
    ///
    /// Returns an error when the path is empty, escapes a root, is absent, or
    /// is ambiguous across selected roots.
    pub fn source_file(&self, source_path: &str) -> eyre::Result<&JavaSourceFile> {
        let source_path = normalize_requested_source_path(source_path)?;
        let exact = self
            .files
            .iter()
            .filter(|file| file.report_path == source_path)
            .collect::<Vec<_>>();
        match exact.as_slice() {
            [file] => return Ok(file),
            [] => {}
            _ => {
                eyre::bail!("Java source path `{source_path}` matched multiple report paths");
            }
        }

        let relative = self
            .files
            .iter()
            .filter(|file| file.root_relative_path == source_path)
            .collect::<Vec<_>>();
        match relative.as_slice() {
            [file] => Ok(file),
            [] => {
                eyre::bail!("Java source path `{source_path}` is not in the selected workspace");
            }
            files => {
                let matches = files
                    .iter()
                    .map(|file| {
                        format!(
                            "{} ({}, {})",
                            file.report_path, file.root_id, file.source_set
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                eyre::bail!(
                    "Java source path `{source_path}` is ambiguous across roots: {matches}. Pass an exact report path or a single --source-root"
                );
            }
        }
    }

    /// Resolve the public location-query grammar strictly as a source-root
    /// relative path. An optional root ID disambiguates identical relative
    /// paths without overloading the argument with report-path semantics.
    ///
    /// # Errors
    ///
    /// Returns an error when the path is malformed, absent, or ambiguous.
    pub fn source_file_at(
        &self,
        root_id: Option<&str>,
        root_relative_path: &str,
    ) -> eyre::Result<&JavaSourceFile> {
        let relative = normalize_requested_source_path(root_relative_path)?;
        let matches = self
            .files
            .iter()
            .filter(|file| {
                file.root_relative_path == relative
                    && root_id.is_none_or(|requested| file.root_id == requested)
            })
            .collect::<Vec<_>>();
        match matches.as_slice() {
            [file] => Ok(file),
            [] => {
                if let Some(root_id) = root_id {
                    eyre::bail!(
                        "Java source `{root_id}:{relative}` is not in the selected workspace"
                    );
                }
                eyre::bail!("Java source path `{relative}` is not in the selected workspace");
            }
            files => {
                let roots = files
                    .iter()
                    .map(|file| file.root_id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                eyre::bail!(
                    "Java source path `{relative}` is ambiguous across roots [{roots}]; pass --source-root-id"
                );
            }
        }
    }

    /// Replace one exact workspace document with immutable caller-supplied
    /// text for this analysis snapshot.
    ///
    /// # Errors
    ///
    /// Returns an error when the root-relative identity is absent or not
    /// unique.
    pub fn with_source_overlay(
        mut self,
        root_id: &str,
        root_relative_path: &str,
        source: String,
    ) -> eyre::Result<Self> {
        let relative = normalize_requested_source_path(root_relative_path)?;
        let matches = self
            .files
            .iter()
            .enumerate()
            .filter(|(_, file)| file.root_id == root_id && file.root_relative_path == relative)
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        let [index] = matches.as_slice() else {
            eyre::bail!(
                "Java source `{root_id}:{relative}` matched {} workspace files",
                matches.len()
            );
        };
        self.files[*index].source_override = Some(source);
        Ok(self)
    }
}
