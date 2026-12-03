use super::super::DependencyJavaSymbolIndexStreamHeader;
use super::super::DependencySymbolIndexCounts;
use super::super::DependencySymbolIndexIdentity;
use std::fs::File;
use std::io::BufWriter;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;

pub struct DependencyIndexBuildArtifacts {
    pub(super) _temporary: tempfile::TempDir,
    pub(super) records_path: PathBuf,
    pub(super) counts: DependencySymbolIndexCounts,
}

impl DependencyIndexBuildArtifacts {
    /// # Errors
    /// Returns an error if the index identity cannot be encoded for an empty build.
    pub fn empty(identity: &DependencySymbolIndexIdentity) -> eyre::Result<Self> {
        let temporary = tempfile::tempdir()?;
        let records_path = temporary.path().join("records.ndjson");
        let mut writer = BufWriter::new(File::create(&records_path)?);
        facet_json::to_writer_std(
            &mut writer,
            &DependencyJavaSymbolIndexStreamHeader::new(identity.clone()),
        )?;
        writer.write_all(b"\n")?;
        writer.flush()?;
        Ok(Self {
            _temporary: temporary,
            records_path,
            counts: DependencySymbolIndexCounts {
                source_files: 0,
                definitions: 0,
                usages: 0,
                diagnostics: 0,
            },
        })
    }

    #[must_use]
    pub fn records_path(&self) -> &Path {
        &self.records_path
    }

    #[must_use]
    pub const fn counts(&self) -> &DependencySymbolIndexCounts {
        &self.counts
    }
}
