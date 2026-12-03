use super::named_jar_output::require_named_jar_output_path;
use super::specialsource_launch::create_specialsource_diagnostic_directory;
use crate::file_identity;
use crate::source_projection;
use std::fs::File;
use std::path::Path;
use std::path::PathBuf;

pub(in crate::jar_build::engine) struct NamedPackageDiagnosticFile {
    pub(in crate::jar_build::engine) root: PathBuf,
    pub(in crate::jar_build::engine) path: PathBuf,
    pub(in crate::jar_build::engine) held: File,
    pub(in crate::jar_build::engine) identity: file_identity::FileIdentity,
}

impl NamedPackageDiagnosticFile {
    pub(in crate::jar_build::engine) fn create(
        root: &Path,
        directory: &Path,
        role: &str,
    ) -> eyre::Result<Self> {
        let (prefix, suffix) = match role {
            "argfile" => ("tool-specialsource-package-", ".java.args"),
            "console_log" => ("console-package-", ".log"),
            _ => {
                eyre::bail!("unreviewed named Jar diagnostic role");
            }
        };
        create_specialsource_diagnostic_directory(root, directory)?;
        let canonical_directory = source_projection::checked_path::checked_directory(directory)?;
        let owner = tempfile::Builder::new()
            .prefix(prefix)
            .suffix(suffix)
            .tempfile_in(&canonical_directory)?;
        let (held, canonical_path) = owner.keep()?;
        let basename = canonical_path
            .file_name()
            .ok_or_else(|| eyre::eyre!("created diagnostic lacks basename"))?;
        let path = directory.join(basename);
        require_named_jar_output_path(root, &path)?;
        let identity = file_identity::file_identity(&held)?;
        eyre::ensure!(
            file_identity::file_identity(&File::open(&canonical_path)?)? == identity
                && file_identity::file_identity(&File::open(&path)?)? == identity,
            "created named Jar diagnostic lost canonical/normal owner identity"
        );
        Ok(Self {
            root: root.to_path_buf(),
            path,
            held,
            identity,
        })
    }
    pub(in crate::jar_build::engine) fn recheck(&self) -> eyre::Result<()> {
        require_named_jar_output_path(&self.root, &self.path)?;
        let current = File::open(&self.path)?;
        eyre::ensure!(
            file_identity::file_identity(&current)? == self.identity
                && file_identity::file_identity(&self.held)? == self.identity,
            "named Jar created diagnostic path identity changed"
        );
        Ok(())
    }
}
