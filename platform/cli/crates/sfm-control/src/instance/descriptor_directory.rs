use crate::discovery::instance_descriptor_dir;
use std::path::PathBuf;

pub(crate) fn descriptor_directory(path: Option<PathBuf>) -> eyre::Result<PathBuf> {
    path.map_or_else(instance_descriptor_dir, Ok)
}
