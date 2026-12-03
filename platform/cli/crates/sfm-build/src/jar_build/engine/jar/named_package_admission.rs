use super::named_package_held_file::NamedPackageHeldFile;
use crate::jar_build::engine::engine_mappings_compare_artifacts::GuardedArtifactReadLock;

pub(in crate::jar_build::engine) struct NamedPackageAdmission {
    pub(in crate::jar_build::engine) files: Vec<(String, NamedPackageHeldFile)>,
    pub(in crate::jar_build::engine) held_locks: Vec<GuardedArtifactReadLock>,
}

impl NamedPackageAdmission {
    pub(in crate::jar_build::engine) fn recheck(&self) -> eyre::Result<()> {
        for (_, file) in &self.files {
            file.recheck()?;
        }
        Ok(())
    }
}
