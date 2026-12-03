use std::path::PathBuf;

pub(super) struct AppliedFile {
    pub(super) destination: PathBuf,
    pub(super) backup: Option<PathBuf>,
    pub(super) installed_hash: Option<String>,
}
